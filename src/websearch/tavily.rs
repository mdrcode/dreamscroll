//! Tavily's Search API: one query per call, no objective.
//!
//! Tavily has no batched, multi-query call and no place for a goal statement, so a three-query
//! request is three logical cache rows and three HTTP calls. The rows are independent, which is what
//! makes a later query set able to reuse any one of them.
//!
//! API reference: <https://docs.tavily.com/documentation/api-reference/endpoint/search>.

use std::collections::HashSet;
use std::fmt;
use std::time::Duration;

use anyhow::Context;
use serde::{Deserialize, Serialize};

use super::http;
use super::searcher::{SearchRequest, SearchResult, WebSearcher};
use crate::fetch::{Answer, FetchError, Gateway, Outcome, Request, Transport};

/// The provider id: the `provider` on every cache row and what a discovery reports.
pub const ID: &str = "tavily";

const ENDPOINT: &str = "https://api.tavily.com/search";

/// Part of every cache shape. Bump when the request construction changes.
const VERSION: &str = "v1";

const USER_AGENT: &str = "dreamscroll-websearch/0.1 (https://dreamscroll.ai)";

/// A search answers in about a second. A call this slow is a stuck socket, not a slow search, and
/// the task's outer deadline is the place for a longer policy.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Tavily's documented ceiling per query. A larger request is refused by the API, so it is refused
/// here before a call is spent.
const MAX_RESULTS: usize = 20;

/// How much retrieval and snippet generation Tavily does.
///
/// `basic` is the measured choice: the eval pools were built with it. `advanced` gives longer,
/// multi-chunk snippets for two credits instead of one; it is an escalation, not a default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Depth {
    Fast,
    #[default]
    Basic,
    Advanced,
    UltraFast,
}

impl Depth {
    fn as_str(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Basic => "basic",
            Self::Advanced => "advanced",
            Self::UltraFast => "ultra-fast",
        }
    }
}

/// Tavily, behind the fetch layer.
pub struct Tavily {
    api_key: String,
    depth: Depth,
    http: reqwest::Client,
}

impl Tavily {
    pub fn new(api_key: impl Into<String>) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(TIMEOUT)
            .build()?;
        Ok(Self {
            api_key: api_key.into(),
            depth: Depth::default(),
            http,
        })
    }

    pub fn with_depth(mut self, depth: Depth) -> Self {
        self.depth = depth;
        self
    }

    /// The endpoint version and the depth change the results, so they belong in the cache key.
    fn shape(&self) -> String {
        format!("tavily/{VERSION}/search/depth={}", self.depth.as_str())
    }

    async fn call(&self, call: &Call) -> Result<Answer<Vec<SearchResult>>, FetchError> {
        let response = self
            .http
            .post(ENDPOINT)
            .bearer_auth(&self.api_key)
            .json(&Body::new(self, call))
            .send()
            .await
            .map_err(|error| FetchError::Failed(format!("tavily search: {error}")))?;
        let response = http::checked(response, "tavily search")?;
        let text = response.text().await.map_err(|error| {
            FetchError::Failed(format!(
                "tavily search returned an unreadable body: {error}"
            ))
        })?;
        decode(&text)
    }
}

/// The request Tavily's kind names. One variant today; an enum so a future endpoint cannot fall
/// through to this one by accident.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TavilyKind {
    Search,
}

impl fmt::Display for TavilyKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("search")
    }
}

/// One query, and the cache key it is filed under.
///
/// Serialised into `Request::query`. `max_results` and the exclusions travel here rather than in the
/// shape, so a row states the exact question — including its limit and its blocked sources — rather
/// than a fingerprint of the provider's settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Call {
    query: String,
    max_results: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    exclude_domains: Vec<String>,
}

impl Call {
    /// One call per distinct query, in the order asked. A repeated query is the same question and
    /// would be answered twice for no new candidates.
    fn new(request: &SearchRequest) -> anyhow::Result<Vec<Self>> {
        if request.queries.is_empty() {
            anyhow::bail!("a web search needs at least one query");
        }
        if request.queries.iter().any(|query| query.trim().is_empty()) {
            anyhow::bail!("every web search query must be non-empty");
        }
        anyhow::ensure!(
            request.max_results <= MAX_RESULTS,
            "tavily returns at most {MAX_RESULTS} results per query, asked for {}",
            request.max_results
        );

        let mut seen = HashSet::new();
        Ok(request
            .queries
            .iter()
            .filter(|query| seen.insert(query.as_str()))
            .map(|query| Self {
                query: query.clone(),
                max_results: request.max_results,
                exclude_domains: request.exclude_domains.clone(),
            })
            .collect())
    }
}

#[derive(Debug, Serialize)]
struct Body<'a> {
    query: &'a str,
    search_depth: &'static str,
    max_results: usize,
    exclude_domains: &'a [String],
}

impl<'a> Body<'a> {
    fn new(provider: &Tavily, call: &'a Call) -> Self {
        Self {
            query: &call.query,
            search_depth: provider.depth.as_str(),
            max_results: call.max_results,
            exclude_domains: &call.exclude_domains,
        }
    }
}

#[derive(Debug, Deserialize)]
struct Response {
    results: Vec<RawResult>,
}

#[derive(Debug, Deserialize)]
struct RawResult {
    url: String,
    #[serde(default)]
    title: Option<String>,
    /// Tavily's snippet for the page. A chunked answer joins them with `[...]`.
    #[serde(default)]
    content: Option<String>,
    /// Only present when the request opted into `include_published_date`; kept when it is there.
    #[serde(default)]
    published_date: Option<String>,
}

impl Response {
    fn into_answer(self) -> Answer<Vec<SearchResult>> {
        let results: Vec<SearchResult> = self.results.into_iter().map(SearchResult::from).collect();
        if results.is_empty() {
            return Answer::nothing(Outcome::Empty);
        }
        Answer {
            outcome: Outcome::Found,
            body: Some(results),
        }
    }
}

impl From<RawResult> for SearchResult {
    fn from(raw: RawResult) -> Self {
        Self {
            url: raw.url,
            title: raw.title.filter(|title| !title.trim().is_empty()),
            excerpt: raw.content.unwrap_or_default(),
            published: raw.published_date,
        }
    }
}

/// A body we cannot read is a failure, never an empty answer: `Empty` is cached for a month, so
/// reading a malformed or changed response as "no results" would assert the negative for every
/// retry after it.
fn decode(text: &str) -> Result<Answer<Vec<SearchResult>>, FetchError> {
    let response: Response = serde_json::from_str(text).map_err(|error| {
        FetchError::Failed(format!(
            "tavily search returned an unreadable body: {error}"
        ))
    })?;
    Ok(response.into_answer())
}

#[async_trait::async_trait]
impl Transport for Tavily {
    type Kind = TavilyKind;
    type Payload = Vec<SearchResult>;

    /// Tavily takes one query per call. The gateway chunks by this, so a three-query request is
    /// paced and charged as three calls.
    fn batch_size(&self, _kind: &Self::Kind) -> usize {
        1
    }

    async fn fetch(
        &self,
        requests: &[Request<Self::Kind>],
    ) -> Result<Vec<(String, Answer<Self::Payload>)>, FetchError> {
        let mut answers = Vec::with_capacity(requests.len());
        for request in requests {
            let call: Call = serde_json::from_str(&request.query).map_err(|error| {
                FetchError::Failed(format!("unreadable tavily request: {error}"))
            })?;
            answers.push((request.query.clone(), self.call(&call).await?));
        }
        Ok(answers)
    }
}

#[async_trait::async_trait]
impl WebSearcher for Tavily {
    fn provider(&self) -> &'static str {
        ID
    }

    async fn search(
        &self,
        gateway: &Gateway<'_>,
        request: &SearchRequest,
    ) -> anyhow::Result<Vec<SearchResult>> {
        let calls = Call::new(request)?;
        let shape = self.shape();
        let mut planned = Vec::with_capacity(calls.len());
        for call in calls {
            let query = serde_json::to_string(&call).context("serialising a Tavily search")?;
            planned.push(Request {
                provider: ID,
                kind: TavilyKind::Search,
                shape: shape.clone(),
                query,
            });
        }

        let mut answers = gateway.answers_for(self, &planned).await;
        let mut results = Vec::new();
        for request in &planned {
            let Some(answer) = answers.remove(request) else {
                return Err(match gateway.refusal_for(ID) {
                    Some(refusal) => anyhow::anyhow!("tavily search was refused: {refusal:?}"),
                    None => anyhow::anyhow!("tavily search produced no answer"),
                });
            };
            match answer.outcome {
                Outcome::Found | Outcome::Degraded => {
                    results.extend(answer.body.unwrap_or_default());
                }
                Outcome::Empty => {}
                Outcome::Failed => anyhow::bail!("tavily search failed"),
            }
        }
        Ok(results)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The serialised request is the cache key. It is asserted exactly because a field silently
    /// entering or leaving it would answer a different question from a row that looks the same.
    #[test]
    fn the_request_is_the_cache_key() {
        let request = SearchRequest::new(["Conshelf II"])
            .with_objective("ignored by Tavily")
            .excluding(["facebook.com"]);
        let calls = Call::new(&request).expect("a valid request");

        assert_eq!(
            serde_json::to_string(&calls[0]).expect("serialisable"),
            r#"{"query":"Conshelf II","max_results":20,"exclude_domains":["facebook.com"]}"#
        );
    }

    /// One row per distinct query, in the order asked: a repeated query is one question.
    #[test]
    fn a_query_set_becomes_one_call_per_distinct_query() {
        let calls = Call::new(&SearchRequest::new(["a", "b", "a"])).expect("a valid request");
        assert_eq!(
            calls
                .iter()
                .map(|call| call.query.as_str())
                .collect::<Vec<_>>(),
            vec!["a", "b"]
        );
    }

    /// An empty set, a blank query, or a limit the API cannot honour is refused before a call.
    #[test]
    fn invalid_requests_are_refused_before_a_call() {
        assert!(Call::new(&SearchRequest::new(Vec::<String>::new())).is_err());
        assert!(Call::new(&SearchRequest::new(["  "])).is_err());

        let mut too_many = SearchRequest::new(["ok"]);
        too_many.max_results = MAX_RESULTS + 1;
        assert!(Call::new(&too_many).is_err());
    }

    #[test]
    fn a_result_keeps_its_order_and_reads_the_snippet() {
        let answer = decode(
            r#"{
                "results": [
                    {"url": "https://a.example", "title": "A", "content": "first",
                     "published_date": "Tue, 11 Mar 2025 17:00:00 GMT"},
                    {"url": "https://b.example", "title": null, "content": null}
                ]
            }"#,
        )
        .expect("a readable body");

        assert_eq!(answer.outcome, Outcome::Found);
        let results = answer.body.expect("a payload");
        assert_eq!(results[0].url, "https://a.example");
        assert_eq!(results[0].excerpt, "first");
        assert_eq!(
            results[0].published.as_deref(),
            Some("Tue, 11 Mar 2025 17:00:00 GMT")
        );
        assert_eq!(results[1].title, None);
        assert_eq!(results[1].excerpt, "");
        assert_eq!(results[1].published, None);
    }

    /// A genuine empty answer is a cached negative; a body without the field is unreadable, not the
    /// same thing. Reading the second as the first would hide a changed response for a month.
    #[test]
    fn an_empty_answer_is_empty_but_a_body_without_results_is_an_error() {
        let empty = decode(r#"{"results": []}"#).expect("a readable empty body");
        assert_eq!(empty.outcome, Outcome::Empty);
        assert!(empty.body.is_none());

        assert!(decode(r#"{"query": "Conshelf II"}"#).is_err());
        assert!(decode("not json").is_err());
    }

    /// The question `search` asks is the row it reads, and the answers are merged in query order.
    #[tokio::test]
    async fn a_warm_cache_answers_every_query_and_a_cold_miss_is_an_error() {
        use crate::fetch::FetchCache;
        use crate::test_support::db_or_skip;

        db_or_skip!(db);

        let provider = Tavily::new("key").expect("client");
        let request = SearchRequest::new(["first", "second"]).excluding(["facebook.com"]);
        let cache = FetchCache::new(&db.conn);
        let gateway = Gateway::new(Some(&cache), None, false);

        assert!(
            provider.search(&gateway, &request).await.is_err(),
            "a miss with no allowance is not an empty answer"
        );

        let calls = Call::new(&request).expect("a valid request");
        for (call, url) in calls
            .iter()
            .zip(["https://first.example", "https://second.example"])
        {
            let query = serde_json::to_string(call).expect("serialisable");
            cache
                .put(
                    ID,
                    &TavilyKind::Search,
                    &provider.shape(),
                    &query,
                    &Answer {
                        outcome: Outcome::Found,
                        body: Some(vec![SearchResult {
                            url: url.to_string(),
                            title: None,
                            excerpt: String::new(),
                            published: None,
                        }]),
                    },
                )
                .await
                .expect("cache write");
        }

        let results = provider.search(&gateway, &request).await.expect("a hit");
        assert_eq!(
            results
                .iter()
                .map(|result| result.url.as_str())
                .collect::<Vec<_>>(),
            vec!["https://first.example", "https://second.example"]
        );
    }

    /// Depth changes what comes back, so it changes the question's shape.
    #[test]
    fn the_shape_names_the_depth() {
        let basic = Tavily::new("key").expect("client");
        let advanced = Tavily::new("key")
            .expect("client")
            .with_depth(Depth::Advanced);

        assert_eq!(basic.shape(), "tavily/v1/search/depth=basic");
        assert_ne!(basic.shape(), advanced.shape());
    }
}

//! Parallel's Search API: one call, several queries, one ranked pool.
//!
//! The API answers a query *set* as a single question: results are ranked across all the queries and
//! carry no per-query attribution. That is why the whole request is one logical cache entry — split
//! into three, each answer would be a pool produced by all three, and re-asking one query alone would
//! serve the others' results.
//!
//! API reference: <https://docs.parallel.ai/api-reference/search/web>. Modes and cost:
//! <https://docs.parallel.ai/search/modes>. Domain filters: <https://docs.parallel.ai/resources/source-policy>.

use std::fmt;
use std::time::Duration;

use anyhow::Context;
use serde::{Deserialize, Serialize};

use super::http;
use super::searcher::{SearchRequest, SearchResult, WebSearcher};
use crate::fetch::{Answer, FetchError, Gateway, Outcome, Request, Transport};

/// The provider id: the `provider` on every cache row and what a discovery reports.
pub const ID: &str = "parallel";

/// The endpoint. `v1` is GA; `/v1beta` is legacy and its body differs.
const ENDPOINT: &str = "https://api.parallel.ai/v1/search";

/// Part of every cache shape. Bump when the request construction changes.
const VERSION: &str = "v1";

const USER_AGENT: &str = "dreamscroll-websearch/0.1 (https://dreamscroll.ai)";

/// A search answers in ~1 s (`basic`) to ~3 s (`advanced`). A call this slow is a stuck socket, not
/// a slow search, and the task's outer deadline is the place for a longer policy.
const TIMEOUT: Duration = Duration::from_secs(30);

/// How much retrieval and compression the provider does.
///
/// `basic` is the measured choice: the eval pools were built with it, and it returns the extended
/// excerpts the ranker needs. `advanced` is the API default and costs the same per call but is
/// slower; it is an escalation, not a default.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    Turbo,
    Fast,
    #[default]
    Basic,
    Advanced,
}

impl Mode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Turbo => "turbo",
            Self::Fast => "fast",
            Self::Basic => "basic",
            Self::Advanced => "advanced",
        }
    }
}

/// Parallel, behind the fetch layer.
pub struct Parallel {
    api_key: String,
    mode: Mode,
    /// The model consuming the results, which the API uses to tailor its defaults. Optional because
    /// it is a quality hint, not a requirement.
    client_model: Option<String>,
    http: reqwest::Client,
}

impl Parallel {
    pub fn new(api_key: impl Into<String>) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(TIMEOUT)
            .build()?;
        Ok(Self {
            api_key: api_key.into(),
            mode: Mode::default(),
            client_model: None,
            http,
        })
    }

    pub fn with_mode(mut self, mode: Mode) -> Self {
        self.mode = mode;
        self
    }

    pub fn with_client_model(mut self, model: impl Into<String>) -> Self {
        self.client_model = Some(model.into());
        self
    }

    /// What makes two requests different questions, besides the request itself.
    ///
    /// The endpoint version and the mode change the results, so they belong in the cache key. The
    /// key is readable on purpose: a stale row should say which mode answered it.
    fn shape(&self) -> String {
        let mut shape = format!("parallel/{VERSION}/search/mode={}", self.mode.as_str());
        if let Some(model) = &self.client_model {
            shape.push_str("/client_model=");
            shape.push_str(model);
        }
        shape
    }

    async fn call(&self, call: &Call) -> Result<Answer<Vec<SearchResult>>, FetchError> {
        let response = self
            .http
            .post(ENDPOINT)
            .header("x-api-key", &self.api_key)
            .json(&Body::new(self, call))
            .send()
            .await
            .map_err(|error| FetchError::Failed(format!("parallel search: {error}")))?;
        let response = http::checked(response, "parallel search")?;
        let text = response.text().await.map_err(|error| {
            FetchError::Failed(format!(
                "parallel search returned an unreadable body: {error}"
            ))
        })?;
        decode(&text)
    }
}

/// The request Parallel's kind names. One variant today; an enum so a future endpoint cannot fall
/// through to this one by accident.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ParallelKind {
    Search,
}

impl fmt::Display for ParallelKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("search")
    }
}

/// The logical question, and the cache key it is filed under.
///
/// Serialised into `Request::query`: the gateway treats the string as opaque, and the transport reads
/// it back to build the body. Keeping the whole request here — rather than in the shape — means a
/// changed objective or query set is a different question, and an unreadable request cannot silently
/// be replayed against the old one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Call {
    search_queries: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    objective: Option<String>,
    max_results: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    exclude_domains: Vec<String>,
}

impl Call {
    fn new(request: &SearchRequest) -> anyhow::Result<Self> {
        if request.queries.is_empty() {
            anyhow::bail!("a web search needs at least one query");
        }
        if request.queries.iter().any(|query| query.trim().is_empty()) {
            anyhow::bail!("every web search query must be non-empty");
        }
        Ok(Self {
            search_queries: request.queries.clone(),
            objective: request.objective.clone(),
            max_results: request.max_results,
            exclude_domains: request.exclude_domains.clone(),
        })
    }
}

/// The HTTP body. `max_results` and the source policy nest under `advanced_settings` on `/v1`; sent
/// top-level, the API answers `422`.
#[derive(Debug, Serialize)]
struct Body<'a> {
    search_queries: &'a [String],
    #[serde(skip_serializing_if = "Option::is_none")]
    objective: Option<&'a str>,
    mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    client_model: Option<&'a str>,
    advanced_settings: AdvancedSettings<'a>,
}

impl<'a> Body<'a> {
    fn new(provider: &'a Parallel, call: &'a Call) -> Self {
        Self {
            search_queries: &call.search_queries,
            objective: call.objective.as_deref(),
            mode: provider.mode.as_str(),
            client_model: provider.client_model.as_deref(),
            advanced_settings: AdvancedSettings {
                max_results: call.max_results,
                source_policy: SourcePolicy {
                    exclude_domains: &call.exclude_domains,
                },
            },
        }
    }
}

#[derive(Debug, Serialize)]
struct AdvancedSettings<'a> {
    max_results: usize,
    source_policy: SourcePolicy<'a>,
}

#[derive(Debug, Serialize)]
struct SourcePolicy<'a> {
    exclude_domains: &'a [String],
}

#[derive(Debug, Deserialize)]
struct Response {
    results: Vec<RawResult>,
    /// Warnings mean the request was adjusted or part of the input was ignored. The results are
    /// still usable, but the answer is `Degraded` so it expires in a day rather than half a year.
    #[serde(default)]
    warnings: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Deserialize)]
struct RawResult {
    url: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    publish_date: Option<String>,
    /// Excerpts are markdown fragments; they are joined, not reordered or trimmed.
    #[serde(default)]
    excerpts: Vec<String>,
}

impl Response {
    fn into_answer(self) -> Answer<Vec<SearchResult>> {
        let warned = self.warnings.is_some_and(|warnings| !warnings.is_empty());
        let results: Vec<SearchResult> = self.results.into_iter().map(SearchResult::from).collect();
        if results.is_empty() {
            return Answer::nothing(if warned {
                Outcome::Degraded
            } else {
                Outcome::Empty
            });
        }
        Answer {
            outcome: if warned {
                Outcome::Degraded
            } else {
                Outcome::Found
            },
            body: Some(results),
        }
    }
}

impl From<RawResult> for SearchResult {
    fn from(raw: RawResult) -> Self {
        Self {
            url: raw.url,
            title: raw.title.filter(|title| !title.trim().is_empty()),
            excerpt: raw.excerpts.join("\n\n"),
            published: raw.publish_date,
        }
    }
}

/// A body we cannot read is a failure, never an empty answer: `Empty` is cached for a month, so
/// reading a malformed or changed response as "no results" would assert the negative for every
/// retry after it.
fn decode(text: &str) -> Result<Answer<Vec<SearchResult>>, FetchError> {
    let response: Response = serde_json::from_str(text).map_err(|error| {
        FetchError::Failed(format!(
            "parallel search returned an unreadable body: {error}"
        ))
    })?;
    Ok(response.into_answer())
}

#[async_trait::async_trait]
impl Transport for Parallel {
    type Kind = ParallelKind;
    type Payload = Vec<SearchResult>;

    /// Each logical request is already a multi-query call; batching two would still be two HTTP
    /// calls, so the gateway is told one at a time.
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
                FetchError::Failed(format!("unreadable parallel request: {error}"))
            })?;
            answers.push((request.query.clone(), self.call(&call).await?));
        }
        Ok(answers)
    }
}

#[async_trait::async_trait]
impl WebSearcher for Parallel {
    fn provider(&self) -> &'static str {
        ID
    }

    async fn search(
        &self,
        gateway: &Gateway<'_>,
        request: &SearchRequest,
    ) -> anyhow::Result<Vec<SearchResult>> {
        let call = Call::new(request)?;
        let query = serde_json::to_string(&call).context("serialising a Parallel search")?;
        let request = Request {
            provider: ID,
            kind: ParallelKind::Search,
            shape: self.shape(),
            query,
        };

        let mut answers = gateway
            .answers_for(self, std::slice::from_ref(&request))
            .await;
        let Some(answer) = answers.remove(&request) else {
            return Err(match gateway.refusal_for(ID) {
                Some(refusal) => anyhow::anyhow!("parallel search was refused: {refusal:?}"),
                None => anyhow::anyhow!("parallel search produced no answer"),
            });
        };

        match answer.outcome {
            Outcome::Found | Outcome::Degraded => Ok(answer.body.unwrap_or_default()),
            Outcome::Empty => Ok(Vec::new()),
            Outcome::Failed => anyhow::bail!("parallel search failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The serialised request is the cache key. It is asserted exactly because a field silently
    /// entering or leaving it would answer a different question from a row that looks the same.
    #[test]
    fn the_request_is_the_cache_key() {
        let request = SearchRequest::new(["Conshelf II", "Cousteau documentary"])
            .with_objective("Find sources about the Conshelf II habitat")
            .excluding(["facebook.com"]);
        let call = Call::new(&request).expect("a valid request");

        assert_eq!(
            serde_json::to_string(&call).expect("serialisable"),
            r#"{"search_queries":["Conshelf II","Cousteau documentary"],"objective":"Find sources about the Conshelf II habitat","max_results":20,"exclude_domains":["facebook.com"]}"#
        );
    }

    /// An empty set or a blank query is a caller bug, not a search that returns nothing. Sending it
    /// would spend a call and cache a negative for a month.
    #[test]
    fn empty_queries_are_refused_before_a_call() {
        assert!(Call::new(&SearchRequest::new(Vec::<String>::new())).is_err());
        assert!(Call::new(&SearchRequest::new(["  "])).is_err());
        assert!(Call::new(&SearchRequest::new(["ok"])).is_ok());
    }

    #[test]
    fn a_result_keeps_the_order_and_joins_its_excerpts() {
        let answer = decode(
            r#"{
                "results": [
                    {"url": "https://a.example", "title": "A", "publish_date": "2026-01-01",
                     "excerpts": ["first", "second"]},
                    {"url": "https://b.example", "title": null, "publish_date": null}
                ]
            }"#,
        )
        .expect("a readable body");

        assert_eq!(answer.outcome, Outcome::Found);
        let results = answer.body.expect("a payload");
        assert_eq!(results[0].url, "https://a.example");
        assert_eq!(results[0].excerpt, "first\n\nsecond");
        assert_eq!(results[0].published.as_deref(), Some("2026-01-01"));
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

        assert!(decode(r#"{"search_id": "search_1"}"#).is_err());
        assert!(decode("not json").is_err());
    }

    /// A warning means the provider adjusted the request: usable, but not worth six months.
    #[test]
    fn a_warning_degrades_the_answer() {
        let found = decode(
            r#"{
                "results": [{"url": "https://a.example", "excerpts": ["x"]}],
                "warnings": [{"type": "input_validation_warning", "message": "adjusted"}]
            }"#,
        )
        .expect("a readable body");
        assert_eq!(found.outcome, Outcome::Degraded);
        assert_eq!(found.body.expect("a payload").len(), 1);
    }

    /// The question `search` asks is the row it reads. A warm cache answers with no network; a cold
    /// one with no allowance is an error, not an empty candidate set.
    #[tokio::test]
    async fn a_warm_cache_answers_and_a_cold_miss_is_an_error() {
        use crate::fetch::FetchCache;
        use crate::test_support::db_or_skip;

        db_or_skip!(db);

        let provider = Parallel::new("key").expect("client");
        let request = SearchRequest::new(["Conshelf II"]).with_objective("explore the habitat");
        let call = Call::new(&request).expect("a valid request");
        let query = serde_json::to_string(&call).expect("serialisable");
        let cache = FetchCache::new(&db.conn);
        let gateway = Gateway::new(Some(&cache), None, false);

        assert!(
            provider.search(&gateway, &request).await.is_err(),
            "a miss with no allowance is not an empty answer"
        );

        let stored = vec![SearchResult {
            url: "https://a.example".to_string(),
            title: Some("A".to_string()),
            excerpt: "an excerpt".to_string(),
            published: None,
        }];
        cache
            .put(
                ID,
                &ParallelKind::Search,
                &provider.shape(),
                &query,
                &Answer {
                    outcome: Outcome::Found,
                    body: Some(stored.clone()),
                },
            )
            .await
            .expect("cache write");

        assert_eq!(
            provider.search(&gateway, &request).await.expect("a hit"),
            stored
        );
    }

    /// Mode and client model change what comes back, so they change the question's shape. Without
    /// this, switching from `basic` to `advanced` would serve the old mode's answers.
    #[test]
    fn the_shape_names_every_setting_that_changes_the_answer() {
        let basic = Parallel::new("key").expect("client");
        let advanced = Parallel::new("key")
            .expect("client")
            .with_mode(Mode::Advanced);
        let modelled = Parallel::new("key")
            .expect("client")
            .with_client_model("gemini-3.8-flash");

        assert_eq!(basic.shape(), "parallel/v1/search/mode=basic");
        assert_ne!(basic.shape(), advanced.shape());
        assert_ne!(basic.shape(), modelled.shape());
    }
}

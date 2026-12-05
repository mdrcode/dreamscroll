//! What a search asks for, what it hands back, and the seam a provider plugs into.
//!
//! Nothing here knows a provider, an endpoint, or the cache. A provider owns its own wire
//! (`fetch::Transport`) and receives a `Gateway`, which is the only route to the world.

use serde::{Deserialize, Serialize};

use crate::fetch::Gateway;

/// A search API, behind the fetch layer.
///
/// `search` is the whole contract: build one logical request, hand it to the gateway, and return
/// what came back. A provider cannot fetch; a cache miss with no allowance is an error, because the
/// caller asked for results, not for permission.
#[async_trait::async_trait]
pub trait WebSearcher: Send + Sync {
    /// The provider id stored on every cache row and reported with a discovery.
    fn provider(&self) -> &'static str;

    async fn search(
        &self,
        gateway: &Gateway<'_>,
        request: &SearchRequest,
    ) -> anyhow::Result<Vec<SearchResult>>;
}

/// Candidates a search may return for the whole call, not per query. Twenty is the measured pool
/// size (Tavily's maximum, the Parallel `basic` eval's size) and what the v4 prompt was written
/// against.
pub const DEFAULT_MAX_RESULTS: usize = 20;

/// One search: a small set of related queries and the intent behind them.
///
/// The set travels as one question. Parallel answers several queries in one call and ranks the pool
/// as a whole, so a provider — not this type — decides whether the queries can be answered together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchRequest {
    /// What to search for. Never empty, and only ever derived text — never a raw capture.
    pub queries: Vec<String>,
    /// The goal the queries serve, when a provider can use it to focus retrieval. Tavily has no
    /// place to put it and ignores it.
    pub objective: Option<String>,
    /// Upper bound on what one provider call returns. Parallel applies it to the pooled result set;
    /// Tavily applies it to each query it calls, and its documented maximum is 20.
    pub max_results: usize,
    /// Sources that must not appear, in the provider's domain syntax (an apex domain covers its
    /// subdomains). Retrieval-time exclusion, not a post-filter: the provider must not send them.
    pub exclude_domains: Vec<String>,
}

impl SearchRequest {
    pub fn new<I, S>(queries: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            queries: queries.into_iter().map(Into::into).collect(),
            objective: None,
            max_results: DEFAULT_MAX_RESULTS,
            exclude_domains: Vec::new(),
        }
    }

    pub fn with_objective(mut self, objective: impl Into<String>) -> Self {
        self.objective = Some(objective.into());
        self
    }

    pub fn excluding<I, S>(mut self, domains: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.exclude_domains = domains.into_iter().map(Into::into).collect();
        self
    }
}

/// One page a provider offered, in the provider's own ranking order.
///
/// Deliberately not canonicalised: stripping tracking parameters, deduplicating and choosing a
/// domain are selection policy. This is the wire's parse of what came back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub url: String,
    #[serde(default)]
    pub title: Option<String>,
    /// The provider's excerpt or excerpts, joined into one snippet. Empty when it offered none.
    #[serde(default)]
    pub excerpt: String,
    /// The provider's estimate of publication date, in whatever format it uses.
    #[serde(default)]
    pub published: Option<String>,
}

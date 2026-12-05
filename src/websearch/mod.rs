//! Web search: one trait, one provider per file, and the fetch layer as the only door.
//!
//! The seam is dormant: no task or product flow consumes it yet. A caller asks a question and gets
//! candidates back; it never sees an endpoint, a key or a cache row. A provider implements
//! [`WebSearcher`] and reaches the world only through the [`crate::fetch::Gateway`] it is handed, so
//! adding a second search API cannot forget the cache, the pace or the budget.

mod http;
pub mod parallel;
pub mod searcher;
pub mod tavily;

pub use parallel::{Mode, Parallel};
pub use searcher::{DEFAULT_MAX_RESULTS, SearchRequest, SearchResult, WebSearcher};
pub use tavily::{Depth, Tavily};

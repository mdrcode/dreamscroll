# Web search

One trait, one provider per file. The seam is dormant: no task or product flow consumes it yet. A
future caller asks for candidates; it never sees an endpoint, a key or a cache row.

```text
caller ──WebSearcher::search(req)──▶ provider ──answers_for──▶ fetch::Gateway ──▶ Parallel | Tavily
                                                                  cache first
```

## The seam

```rust
#[async_trait]
trait WebSearcher: Send + Sync {
    fn provider(&self) -> &'static str;
    async fn search(
        &self,
        gateway: &Gateway<'_>,
        request: &SearchRequest,
    ) -> anyhow::Result<Vec<SearchResult>>;
}
```

- **`SearchRequest`** — queries, an optional objective, a result cap for the whole call (not per
  query), and domains to exclude at retrieval time.
- **`SearchResult`** — URL, title, excerpt, publish date, in the provider's order. No
  canonicalisation, dedupe or domain policy: those are selection decisions, not the wire's.
- **A provider also implements `fetch::Transport`.** The gateway owns the cache, the pace and the
  budget; the provider owns the wire and cannot fetch around it.
- **A cache miss with no allowance is an error**, not an empty result. The caller asked for results,
  not for permission.

```rust
let allowance = Allowance::new(8, Duration::from_secs(1));
let gateway = Gateway::new(Some(&cache), Some(&allowance), true);
let provider = Parallel::new(api_key)?;

let results = provider
    .search(
        &gateway,
        &SearchRequest::new(illumination.suggested_searches.unwrap_or_default())
            .with_objective(summary)
            .excluding(["facebook.com"]),
    )
    .await?;
```

## Parallel

| | |
| --- | --- |
| endpoint | `https://api.parallel.ai/v1/search` |
| auth | `x-api-key` |
| default mode | `basic` — the measured eval mode; `turbo`, `fast`, `advanced` are selectable |
| batching | the whole query set is one call; one logical request per call |
| request placement | `max_results` and `source_policy.exclude_domains` nest under `advanced_settings` |

Docs: [API reference](https://docs.parallel.ai/api-reference/search/web),
[modes and cost](https://docs.parallel.ai/search/modes),
[source policy](https://docs.parallel.ai/resources/source-policy).

**Why the whole set is one cache entry.** Parallel ranks one pool across all queries and attributes
no result to a query. Split into per-query rows, each row would hold a pool produced by the other
queries, and re-asking one query alone would serve their results. One call, one question, one row.

**Exclusion is retrieval-time.** `exclude_domains` travels in the provider request, so blocked sources
are never fetched or ranked. The policy (today `facebook.com`) belongs to the caller, not this module.

## Tavily

| | |
| --- | --- |
| endpoint | `https://api.tavily.com/search` |
| auth | `Authorization: Bearer` |
| default depth | `basic` — the measured eval depth; `fast`, `advanced`, `ultra-fast` are selectable |
| batching | one query per call; a three-query request is three rows and three calls |
| request placement | `max_results` and `exclude_domains` are top-level; the documented ceiling is 20 results |

Docs: [search endpoint](https://docs.tavily.com/documentation/api-reference/endpoint/search).

**No objective, no pooled call.** Tavily has neither a goal field nor a multi-query request, so
`SearchRequest.objective` is ignored and each query is its own logical question. That is also why a
query answered for one capture is reusable for another: the row contains the query, limit and
exclusions, nothing capture-specific. Duplicate queries in one request collapse to one call.

## Cache behaviour

- `provider = "parallel"`, `kind = "search"`, `query = <the whole request as JSON>`,
  `shape = parallel/v1/search/mode=<mode>[/client_model=<model>]`.
- `provider = "tavily"`, `kind = "search"`, `query = {"query", "max_results", "exclude_domains"}`
  as JSON, `shape = tavily/v1/search/depth=<depth>`. One row per query.
- `Found` → 180 d, `Empty` → 30 d, `Degraded` → 23 h, `Failed` → 10 min: the fetch layer's TTLs,
  unchanged. Web answers move faster than Wikidata facts; see the entry in
  [plan/pragmatism.md](../../plan/pragmatism.md).
- A warning from the provider (the request was adjusted) makes the answer `Degraded`, so a warning
  cannot pin a changed response for half a year.
- An unreadable body is `Failed`, never `Empty`. `Empty` is a cached negative, and a changed response
  shape must be re-asked, not believed.

## Tests

The request's exact serialisation (it is the cache key), invalid-request refusal, response parsing
(nulls, excerpt join, a genuinely empty body versus a missing `results` field), warnings → `Degraded`,
shape invalidation by provider settings, and a cache roundtrip per provider. The gateway's cache,
pace and budget behaviour is tested in [`src/fetch/gateway.rs`](../fetch/gateway.rs).

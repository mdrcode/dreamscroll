# Discovery — one-shot enrichment

**Status:** Research — active; v1 simplified after cost review (2026-12-04). No code.

## What we are building

After illumination succeeds, Dreamscroll should answer: **what should catch your eye next?**

This is a small recommendation step, not an agent. One background task takes the illumination's
three search queries, fetches a bounded candidate set from one web-search provider, and makes one
LLM call to rank and select five links. The result is attached to the capture.

The agentic loop is deferred. Search is the expensive resource; a single bounded flow is the only
version whose cost we can defend today.

## Flow

```text
illumination succeeds
  -> enqueue one discovery task for the capture
  -> load suggested_searches (three queries)
  -> search one provider (20 results per query)
  -> canonicalize and dedupe candidates
  -> prompt v4: rank and select five
  -> validate and persist
  -> render the five cards on the capture
```

No planner, no follow-up searches, no page-browsing loop, no tool router.

## Task contract

- Enqueue only after illumination succeeds.
- Exactly one discovery per capture; idempotent by capture and illumination.
- Run off the request path in the existing task framework; status is visible like other tasks.
- Hard caps: three queries, at most 60 raw candidates, one LLM call.
- Retry transient provider/LLM failures at the task layer; do not loop or invent more queries.
- If queries or candidates are empty, finish with “no discovery” rather than forcing cards.
- Store provider, model, prompt version, cost, latency, and candidate count.

## Search

- Use `illumination.suggested_searches`; do not generate extra queries.
- Send only the derived queries. Never send the image, annotation, or raw capture.
- One search call where the provider supports multiple queries; otherwise up to three calls.
- Twenty results per query, then canonicalize, strip tracking params, and dedupe.
- Exclude `facebook.com` at retrieval time.
- No browser, page fetch, or extraction pipeline in v1.

Provider is configuration, not architecture. The measured candidates are Tavily basic and Parallel
basic; Parallel advanced is an escalation only if the 50-capture quality check shows the extra depth
is worth the cost. Do not default to advanced.

## Selection

Use [prompts/discovery_synthesis_v4.md](../prompts/discovery_synthesis_v4.md) unchanged:

- exactly five cards;
- one card per domain;
- `link_id` only; hydrate URL, title, and snippet from the selected candidate;
- exact-object and primary-text rules apply to the supplied titles/snippets;
- at most one overview, official record, watch/listen, and paywalled card;
- no non-English Wikipedia.

One inference call. No second model, no judge, no agent trajectory.

## Persistence and UI

One table is enough for v1:

| field | purpose |
| --- | --- |
| `capture_id` / `illumination_id` | identity and idempotency |
| `status` | pending, ready, empty, failed |
| `provider`, `model`, `prompt_version` | provenance |
| `queries` | the three queries sent |
| `items` | five validated cards plus synthesis/warnings |
| `cost_usd`, `created_at` | budget and debugging |

Do not build the agent run/proposal/evidence tables from the earlier design. If feedback needs
per-card actions later, normalize `items` then.

Render the cards on the capture first. A feed/section treatment is a follow-up once the capture
surface proves useful.

## Cost

Search is the recurring cost:

- roughly **$0.015–$0.024 per capture** at current provider pricing;
- one model call is small by comparison;
- 1,000 captures/day is **$15–$24/day** before any caps.

Use a per-user daily cap and a global circuit breaker. If a capture cannot be enriched within the
cap, leave it unenriched. Predictability matters more than coverage.

## Evaluation

The offline harness is [eval/websearch_202611/README.md](../eval/websearch_202611/README.md).

- Compare providers and prompt changes on the frozen 50-capture pools.
- Measure five-card quality, exact-object preservation, source specificity, validity, and cost per
  useful card.
- Do not draw version conclusions from 10-capture single-sample runs; rerun variance is comparable
  to version differences. Use 50 captures or repeated samples.
- Online, start with click/save and dismissal. Add a calibrated LLM judge only after human labels.

## What not to build

- agent planning or investigation loops
- MCP/tool-router surface
- browser or page-reading pipeline
- evidence/quote grounding pipeline
- agent run, proposal, or memory ledger
- multi-model routing
- standing curator

## What would make us revisit agentic discovery

Only a measured ceiling: the one-shot stack has a stable save rate, and users repeatedly ask for
follow-ups the fixed three queries cannot reach, or exact-object/page-level evidence is the missing
quality dimension. Then add one bounded investigation step, not a general agent.

## Open questions

- Tavily basic vs Parallel basic as the one provider.
- Capture-only surface vs feed/section placement.
- Opt-in per user vs ambient enrichment under a daily cap.
- Save/dismiss semantics; whether a discovery can become a capture.
- The real per-user budget after the first production sample.

## Handoff state (2026-12-04)

- Branch: `discovery-websearch`, one squashed commit `29c2036d`, pushed and tracking
  `origin/discovery-websearch`. Its tree matches the older `discovery-agent` branch.
- This is research/eval only. No discovery task, provider client, schema, UI, or Rust code exists.
- Start implementation at the flow above, not at the deferred agent design.
- Use [eval/websearch_202611/README.md](../eval/websearch_202611/README.md) for prompt/provider
  checks. Do not make prompt decisions from 10-capture single-sample runs.
- Do not rebuild the agent loop, tool router, browser, evidence pipeline, or run ledger.


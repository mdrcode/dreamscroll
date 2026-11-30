# Agentic discovery — the long-term plan

**Status:** Research — active (2026-11-21). No code. This is the umbrella document for the
discovery initiative; the supporting research lives in the five sibling docs linked below.

> **Research set**
> - [discovery-runtime.md](discovery-runtime.md) — where the agent runs on GCP, and why.
> - [discovery-harness.md](discovery-harness.md) — Rig, ADK, Claude Agent SDK, and the alternatives.
> - [discovery-models.md](discovery-models.md) — model landscape, prices, benchmarks, routing.
> - [discovery-web.md](discovery-web.md) — search, similarity, extraction, and browsing APIs.
> - [discovery-eval.md](discovery-eval.md) — how to know whether any of this is good.
>
> **Related:** [knowledge-agent-curation.md](knowledge-agent-curation.md) is the same control
> philosophy applied to the graph. Discovery is a sibling domain: propose, verify, decide, measure.
> The existing spark pipeline (`src/logic/spark.rs`, `src/ignition/`) is the thing this replaces.

## The short version

Dreamscroll already captures what catches your eye. Discovery should answer the next question:
**what should catch your eye next?**

That is a recommendation problem, not a search problem. The scarce resource is attention, and the
product is a small number of *surprising but defensible* items: a link, a book, a film, an artist, a
place, a paper, a person — each with a reason rooted in the user's own recent curiosity, and each
traceable to a real page the system actually read.

The winning shape is not "a chatbot that searches the web." It is an **ambient curator**: a
per-user, off-critical-path run that turns a compact taste snapshot into a handful of candidate
threads, investigates the promising ones with a bounded set of read-only tools, and writes verified
discoveries into a ledger the UI can render. The agent plans and investigates; deterministic code
retrieves, scores, verifies, deduplicates, and enforces budgets. The user decides what was good.

The first version should be deliberately small: one user (the founder), one primary search
provider, one strong model, five tools, a hard budget, and a human-rated eval set. The agent earns
more autonomy and more scope only after the ledger shows it deserves them.

## 0. Decisions from the first eval (2026-11-23)

- **Tavily is good enough for “learn more.”** It is a relevance engine, not the planner; the
  planner still supplies multiple angles and the verifier still filters source quality.
- **Use Tavily `basic` by default.** Advanced mostly changes ranking, snippets, and context, not
  unique high-value candidates: only **8 of 245** combined-pool cards were absent from the basic
  pool across 50 captures.
- **Use all three illumination queries.** Q1 alone supports ~49% of final cards; Q1+Q2 ~80%; all
  three 100%. Q3 contributes ~20% unique cards, including reviews and primary sources.
- **Basic-only synthesis is the quality-per-cost candidate.** It is roughly **59% cheaper per
  capture** than advanced+basic; the remaining gap is secondary research/essay depth, not primary
  objects.
- **Use the synthesis prompt** — [prompts/discovery_synthesis_v4.md](../prompts/discovery_synthesis_v4.md) —
  with exact-object and primary-text preservation. Role balancing was tested and rejected; it moved
  role counts without reliably improving subjective quality.
- **Top-10 variant is exploratory, not a replacement.** On 10 captures × 2 Parallel pools, the
  ten-card variant was 20/20 valid and preserved the top-5 stack in 17/20 captures, appending five
  cards. But the extras often duplicate the same object/claim (Lynch favorite-film listicles, Tank
  Wars abandonware pages, Chopin score pages) rather than add new value. Keep top-5 as the default
  curated stack; use [prompts/discovery_synthesis_v4_top10.md](../prompts/discovery_synthesis_v4_top10.md)
  only for an explicit "more to explore" expansion.
- **v5 iteration is promising but not promoted.** Neon tested two 5-card candidates on the same
  10 captures × 2 pools: [v5_min](../prompts/discovery_synthesis_v5_min.md) went 10 wins / 7 ties /
  3 regressions vs v4, fixing the targeted 784 warning, 402 edition context, 811 subject wiki, 199
  listicle duplication, and 790 visual gallery; [v5_rewrite](../prompts/discovery_synthesis_v5_rewrite.md)
  went 7 / 8 / 5 and admitted opaque raw-filename titles after dropping the explicit no-opaque rule.
  Both were 20/20 valid. Keep v4 canonical; add a substantive-source guard to `v5_min` (the 747
  regressions picked thin `giantbomb.com`/`dosgames.com` stubs over substantive Wikipedia), then run
  the 50-capture sample before promotion. Report:
  `eval/websearch_202611/review/neon-v5/REPORT.md`.
  Reviewer correction: the 306-advanced and 747-advanced swaps are ties, not losses — Thales is a
  substantive Esolen essay behind a bad title, and 747 keeps both primary artifacts. Advanced-only:
  **6W / 4T / 0L**.
- **Fresh-10 advanced replication is mixed.** On a disjoint set
  (`276,374,498,538,766,768,769,780,795,798`), v5_min was **1W / 6T / 3L** vs v4. The clear win was
  374 (Linda McCartney's official archive); the losses were 276 (Cook's own presentation replaced by
  Uptime commentary), 538 (New Objectivity art context replaced by another Nietzsche notes page), and
  795 (the exact railway-scene clip replaced by a review). Combined advanced sample: **7W / 10T / 3L**.
  v5_min does not generalize cleanly; v4 stays canonical. Review:
  `eval/websearch_202611/review/fresh10-v5min-vs-v4-advanced/index.md`.
- **Run-to-run variance dominates the 10-capture comparisons.** Repeating the fresh-10 at temperature 0
  changed cards materially: v4 kept 43/50 cards and was identical on 4/10 captures (mean Jaccard
  0.776); v5_min kept 39/50 and was identical on 2/10 (0.662); v5_min2 kept 42/50 and was identical
  on 3/10 (0.743). Cross-version overlap on the second run was 40–44/50 — the same range as
  rerun overlap. Do not treat 10-capture single-sample win/loss counts as stable. Use the 50-capture
  set or multiple samples per capture before making a version decision.
- **v5_min2 follow-ups are rejected as a bundle.** Neon authored
  [v5_min2](../prompts/discovery_synthesis_v5_min2.md) with the remaining prompt follow-ups
  (language preference, named-source absence, free-copy preference, candidate-set wording,
  rendered HTML, substantive-stub guard). It was 20/20 valid, but the six changes moved too much:
  it fixed 730's free paper copy, 306's opaque title, and 747-basic, while losing 747-advanced's
  `BOMB.TXT`/archive, 199-advanced's listicle dedupe, 811-advanced's Zelda Wiki, and 790-advanced's
  Guardian gallery. Keep v4 canonical; test these follow-ups one at a time, starting with the
  substantive-stub guard on top of v5_min.
- **Stub guard alone is not safe.** `v5_min` + the substantive-stub guard was 20/20 valid and
  fixed 747's thin Giant Bomb/DOSGames cards, but the model then over-trusted Wikipedia: it reverted
  811-advanced's Zelda Wiki to Wikipedia, lost 790-advanced's Guardian gallery, lost 306-basic's
  Dartmouth text, and dropped 402-advanced's Evergreen/publishing context. Do not add the guard as
  written; `v5_min` remains the best candidate. A reliable fix needs source-substance metadata or a
  narrower, object-specific rule.
- **v2 combined remains the evaluated reference for combined pools; the synthesis prompt is the
  canonical basic-only candidate.** It was validated on a 50-capture run with the old harness; that
  run set was local-only and was removed in the harness reset. Regenerate the baseline with
  `python3 eval/websearch_202611/run.py --pool eval/websearch_202611/inputs/tavily-basic
  --out runs/baseline`. It is not wired into production; promotion is now a product decision, not a
  missing experiment.
- **Prompt lineage:** `prompts/discovery_synthesis_v4.md` is the current candidate; v3 was the last
  50/50 validated prompt. The latest
  numbered experiment was v3.4, but it had no final run and its prompt was removed. The v3.5
  biography tie-breaker is proposed in `eval/websearch_202611/README.md`; v3.6 language preference
  is planned in [discovery-web.md](discovery-web.md) §11. Do not treat v3.4 as the current baseline.
- **Prompt comparisons are single-sample per capture.** The 50 captures are the replication; use
  aggregate win rates and objective regression checks, not per-capture significance claims. Keep
  temperature at 0 and re-run only a targeted capture when a result is ambiguous. Do not build N=3
  prompt sets.

Evidence and run mechanics: [eval/websearch_202611/README.md](../eval/websearch_202611/README.md).

---

## 1. What we are building

### 1.1 The product, precisely

A discovery run takes a **recommendation context** and produces **discoveries**.

| Input | Examples | Why it matters |
| --- | --- | --- |
| Recent captures | screenshots, article fragments, lyrics, products, places | the live signal; what the user is actually curious about this week |
| Extracted entities | people, works, brands, places, concepts | the durable vocabulary; enables graph-aware dedup and expansion |
| User annotations | the owner's note on a capture | the only explicit statement of intent we have |
| Activity | opens, saves, archives, searches, dismissals | the difference between "looked at" and "cared about" |
| Existing graph | entities already known, links already captured | prevents recommending what the user already has |
| Constraints | language, region, time horizon, content boundaries | makes the output usable, not just interesting |

A **discovery** is not a search result. It is a typed recommendation:

```text
title, summary, why_this, url, canonical_url, source_name, published_at,
entities[], evidence[] (quoted spans + page ids), scores, run_id, status
```

`why_this` is the product. It is one or two sentences that connect the item to something the user
actually captured, using evidence the verifier can check. A discovery without a defensible
`why_this` is a link dump.

### 1.2 The three surfaces

Long term there are three ways discovery shows up, in increasing order of autonomy:

1. **Ambient digest** — a small set of items refreshed per user on a schedule or after a capture
   burst. No user prompt. This is the default and the first thing to build.
2. **Thread deepening** — the user taps "go deeper" on a theme; the agent investigates that thread
   with a larger budget and returns a structured brief.
3. **Standing curator** — a persistent agent that watches for new material, remembers what was
   dismissed, and can be steered ("less tech, more fiction", "only things I can do in Tokyo this
   month"). This is the long-term product, and it is mostly a memory and feedback problem, not a
   model problem.

Do not build a chat box first. A chat box makes the user do the work of formulating intent, and it
hides the one thing that matters: whether the recommendations are good. Build the digest, the
ledger, and the feedback loop.

---

## 2. First principles

### 2.1 Discovery is retrieval plus judgement under a novelty constraint

Classical recommendation predicts engagement from behavioral similarity. Discovery has a different
objective: **maximize the chance of a valuable new experience, subject to relevance and trust.** That
means:

- **Relevance** is necessary but not sufficient. A perfect match to what the user already likes is
  usually boring.
- **Novelty** is necessary but not sufficient. Random links are novel and worthless.
- **Evidence** is the tie-breaker. The system must be able to say *why*, with a page it actually
  read, not a plausible-sounding fabrication.
- **Diversity** is a constraint on the list, not a property of each item. Five variations of the same
  article are worse than one good one plus one adjacent surprise.

This is why a single "recommend me links about X" prompt fails. It collapses retrieval, novelty,
evidence, and diversity into one generative act. The system needs separable stages so each can be
measured and tuned.

### 2.2 The agent is a planner and investigator, not the ranker

The strongest production evidence points the same way. Meta's connected-TV discovery system uses
LLM agents for the parts that need semantic reasoning — topic generation, cross-signal synthesis,
final topic ordering — and keeps traditional retrieval and ranking for the latency-sensitive bulk
([Shi et al., 2026](https://arxiv.org/html/2607.09988v2)). Spotify's GLIDE formulates recommendation
as instruction-following over a discretized catalog, but still grounds generation in a catalog and
serves it under strict latency constraints
([Spotify Research, 2026](https://research.atspotify.com/publications/from-habits-to-discovery-deploying-llms-personalized-generative-recommendations-spotify)).

The lesson is not "use fewer LLMs." It is **put the LLM where semantics are irreducible**:

- planning which threads are worth pursuing;
- reading a page and deciding whether it actually answers the thread;
- synthesizing a `why_this` that a human would find insightful;
- recognizing that two differently-named things are the same entity.

Do **not** use the LLM for: fetching, URL validation, deduplication, budget accounting, scoring
hundreds of candidates, or deciding whether a link is live. Those are deterministic and cheap.

### 2.3 Every link must come from a tool result

The existing spark pipeline already discovered the failure mode. Its own source says it:

> "Unfortunately, the Gemini API continues to hallucinate recommended links at an unacceptable rate,
> producing fabricated links and soft-404/homepage fallbacks."
> — `src/ignition/gemini.rs`

The fix is structural, not a stronger prompt. The agent never emits a free-form URL. It emits a
**reference to a tool result** — a search result id, a fetched page id, or an entity id — and the
server resolves the URL from the stored tool output. If the model wants to recommend something it
did not retrieve, it cannot. This one rule removes the entire class of fabricated-link failures.

### 2.4 Run off the critical path

Meta's system is explicit: the agentic pipeline runs asynchronously after the user-facing response
and writes to a cache; the next request reads the cache. That is the only way to afford multi-step
reasoning without making the UI wait.

Discovery should follow the same shape. A run is triggered by a schedule, a capture burst, or an
explicit "go deeper"; it writes to Postgres; the feed reads the latest verified items. The user never
waits on a model. This also makes cost control and retries tractable.

### 2.5 Feedback is the product

The first version's most important output is not a recommendation. It is a **labelled example**:
saved, opened, dismissed, "more like this", "less like this". Without that loop, the system is a
demo that cannot improve. With it, the taste snapshot becomes a real model of the user, and the
evaluation set writes itself.

---

## 3. What the evidence says

### 3.1 The production patterns converge

| System | What it does | What to steal |
| --- | --- | --- |
| Meta CTV discovery ([paper](https://arxiv.org/html/2607.09988v2)) | Orchestrator + topic agent + retrieval/ranking agent + topic-ranking agent; off critical path; per-stage caches; every stage logged | explicit stage contracts; LLM for semantic stages; deterministic retrieval/ranking; provenance log |
| Spotify GLIDE ([abstract](https://research.atspotify.com/publications/from-habits-to-discovery-deploying-llms-personalized-generative-recommendations-spotify)) | Instruction-following recommender over Semantic IDs; long-term embeddings as soft prompts; online A/B | ground generation in a catalog; separate stable taste from transient intent; measure non-habitual discovery |
| Agentic recommender survey ([Lin et al., 2026](https://arxiv.org/abs/2607.04433)) | Taxonomy from retrieval assistance to multi-agent planning; evaluation must cover trajectory, grounding, tools, memory, safety, cost | evaluate the process, not only the list; L4 single-agent planning is the right first target |
| Knowledge-agent curation ([plan](knowledge-agent-curation.md)) | Propose, verify, decide; append-only ledger; reversible actions; autonomy earned per action | the control plane; discovery should use the same discipline |

### 3.2 The evaluation gap is the real risk

The survey's blunt finding: architecture has advanced faster than measurement. Many systems add
memory, tools, planning, and multi-agent orchestration but still evaluate with static ranking
metrics. A recommender can rank relevant items while using unsupported evidence, exposing private
profile attributes, or burning unacceptable cost.

For discovery, the minimum credible evaluation is:

- **offline**: human ratings of relevance, novelty, quality, and "would save"; URL validity;
  claim-level grounding; dedup rate; diversity;
- **trajectory**: tool choice, argument validity, pages read, searches used, cost, latency, failure
  recovery;
- **online**: save rate, dismiss rate, open rate, repeat exposure, diversity, retention;
- **economic**: cost per **saved** discovery, not cost per token.

If we cannot measure those, we are not building a product; we are generating plausible text.

### 3.3 The search API is not the agent

The web-access research ([discovery-web.md](discovery-web.md)) shows a wide spread in agentic search
quality and cost. But the more important finding is that **the API is a tool, not the strategy**.
Tavily and Parallel both return results; the differences are index coverage, query shape, excerpt
density, latency, and price. The agent's planning and verification matter more than the vendor
choice, and the provider should be swappable behind a small interface.

### 3.4 The model is a routing decision

The model landscape ([discovery-models.md](discovery-models.md)) is unusually fast-moving: Gemini 4
Carbon/Hydrogen/Neon, Claude Opus/Sonnet/Haiku 5.5, GPT-6, and strong open-weight challengers. The
right answer is not one model. It is a routing table:

- cheapest capable model for extraction, classification, and triage;
- fast strong model for planning and most investigation;
- deepest model only for the hardest synthesis or verification;
- a provider seam so the choice is configuration, not a rewrite.

---

## 4. The long-term architecture

```mermaid
flowchart LR
  subgraph Input
    C[captures + annotations]
    A[activity + feedback]
    G[(knowledge graph)]
  end

  C --> P[context builder]
  A --> P
  G --> P
  P --> S[taste snapshot<br/>versioned, compact]

  S --> PL[planner<br/>3–8 threads]
  PL --> T[tool loop<br/>search · similar · read · entity]
  T --> CP[candidate pool]
  CP --> TR[triage<br/>dedup · seen · cheap score]
  TR --> INV[investigation<br/>agent reads top candidates]
  INV --> SY[synthesis<br/>typed discoveries]
  SY --> V[verifier<br/>URL · quote · entity · safety]
  V --> L[(discovery ledger)]
  L --> UI[feed / digest / thread]
  UI --> F[feedback]
  F --> A
  F --> M[taste memory]
  M --> P
```

The pipeline is deliberately a **state machine with an agentic core**, not a free-running loop. Every
arrow is a checkpointed stage with a typed input and output. The agent lives inside `planner` and
`investigation`; everything else is deterministic code or a bounded model call.

### 4.1 Context builder: the taste snapshot

The agent should never see the raw corpus. It should see a compact, versioned brief:

```text
Stable interests:        the entities/themes that recur across weeks
Current curiosity:       the last N captures, weighted by recency and annotation
Open threads:            questions the user seems to be pursuing (unresolved entities, repeated topics)
Positive signals:        saved/opened/annotated items and what they have in common
Negative signals:        dismissed/archived items and the topics they represent
Constraints:             language, region, time window, content boundaries
Novelty budget:          how much exploration vs exploitation this run should attempt
```

Design rules:

- **Summarize, don't dump.** The brief is 1–3k tokens, not 50k. It is assembled by deterministic
  queries plus a cheap model call if needed.
- **Keep provenance.** Every statement in the brief points to capture ids or entity ids, so a
  discovery's `why_this` can cite them.
- **Version it.** `context_version` is stored on the run; a change in the builder is a measurable
  event, not an invisible drift.
- **Separate stable from transient.** Stable taste is cached aggressively; recent activity is fresh.
  Meta's per-component caching is the model here.

The existing graph already gives us entities, identities, and provenance. The capture corpus gives us
text and images. The missing piece is a `taste_snapshot` table and a builder; it does not require a
new ML system.

### 4.2 Planner: threads, not queries

A single model call turns the snapshot into 3–8 **threads**. A thread is a direction, not a query:

```json
{
  "thread": "Japanese joinery and the aesthetics of repair",
  "why": "Three captures about woodworking, one annotation about wabi-sabi, no existing entity for joinery.",
  "seed_entities": ["wikidata:Q...", "..."],
  "query_styles": ["semantic", "recent", "long_form"],
  "novelty": "adjacent",
  "constraints": {"language": "en", "recency_days": 365}
}
```

The planner is where diversity is enforced. Prompt it to produce a mix: two threads that deepen
existing interests, two adjacent, one wildcard, one time-sensitive. Reject threads that are
indistinguishable from the user's existing captures.

Why threads instead of queries: a query is a retrieval detail; a thread carries intent, evidence, and
a novelty target. The agent can replan after seeing results; the thread is the durable object.

### 4.3 Retrieval: a small tool surface

The agent gets **five read-only tools**, not a web browser and not a search console:

| Tool | Job | Returns |
| --- | --- | --- |
| `discovery_search` | broad web search for a thread | result ids, titles, URLs, dates, excerpts, source |
| `discovery_similar` | semantic neighbors of a seed page/text | same shape, ranked by meaning |
| `discovery_read` | read one page with a focus | page id, title, canonical URL, markdown/highlights, metadata |
| `discovery_entity` | resolve an entity to a canonical id | name, aliases, type, description, related entities |
| `discovery_seen` | has this URL/entity been captured, saved, or dismissed? | status + the relevant capture ids |

The write surface is separate: `discovery_propose`, called once at the end with typed items. There is
no `save`, `follow`, `buy`, or `send` tool. The agent cannot act on the world.

Tool design follows Anthropic's guidance and the repo's own fetch discipline: few workflow-shaped
tools, high-signal context, actionable errors, namespaced, paginated with hints, and no raw rows.
Search results should be normalized across providers so the model sees one shape.

### 4.4 Triage: the cheap gate

Before the agent reads anything, deterministic code and a cheap model do the bulk work:

- normalize and canonicalize URLs (strip tracking, resolve redirects);
- drop exact duplicates and already-seen/captured/dismissed items;
- drop obvious spam, parked domains, malware, and low-quality aggregators;
- cluster near-duplicates by embedding;
- score each candidate with a cheap relevance model or embedding similarity to the thread;
- keep the top N per thread for investigation.

This is where most of the cost is saved. The agent should read 10–20 pages, not 200. The cheap gate
is also where the "seen" constraint is enforced, so the agent does not waste a turn discovering
something the user already has.

### 4.5 Investigation: the actual agent loop

For each surviving thread, the agent runs a bounded loop:

1. search (one or two query styles);
2. inspect results, pick promising candidates;
3. read 1–3 pages with a focus question;
4. decide: is this a real discovery, a dead end, or a lead for another search?
5. stop when it has 1–3 defensible items or the budget is exhausted.

Budgets are structural, not prompt suggestions: max searches, max reads, max turns, max wall time,
max dollars per run. A run that hits a budget is a completed run with a partial result, not a
failure.

The agent should be allowed to **defer**. "I could not verify this" is a good outcome. The survey and
the knowledge-agent plan both emphasize that abstention is a feature; forcing a recommendation is how
hallucinations become product.

### 4.6 Synthesis: typed discoveries

One model call turns the investigated evidence into a small JSON array:

```json
{
  "items": [
    {
      "title": "...",
      "summary": "...",
      "why_this": "...",
      "url_ref": "search_result:abc123",
      "entity_refs": ["entity:wikidata:Q..."],
      "evidence_refs": ["page:def456#span-3"],
      "thread": "...",
      "confidence": 0.78
    }
  ]
}
```

Requirements:

- `url_ref` must resolve to a stored tool result; a bare URL is rejected.
- `evidence_refs` must point to quoted spans the verifier can check.
- `why_this` must mention at least one capture/entity id from the snapshot.
- The schema is enforced; length limits are prompt-level because Gemini's constrained decoding does
  not enforce `maxLength` (see [prod-vertex-gemini.md](prod-vertex-gemini.md)).

### 4.7 Verification: the part that makes it trustworthy

The verifier is deterministic and runs before anything reaches the ledger:

| Check | Reject when |
| --- | --- |
| URL liveness | non-2xx, redirect to homepage, parked domain, paywall-only stub |
| URL provenance | URL not present in a stored tool result |
| Quote grounding | evidence span not found in the fetched page text |
| Entity resolution | referenced entity does not exist or is ambiguous |
| Seen/dedup | URL or canonical entity already captured/saved/dismissed |
| Source quality | known spam/SEO/affiliate farm, malware, unsafe content |
| Claim consistency | `why_this` contradicts the evidence or the snapshot |
| Freshness | outside the thread's recency window (where required) |
| Budget | run exceeded its caps |

Only verified items are written with `status = 'ready'`. Failed items are retained with a reason, so
the eval can learn from them. This is the same "propose, verify, decide" law as the knowledge graph,
and it is what lets the system be autonomous later.

### 4.8 Delivery and feedback

The feed reads `discovery_items` ordered by score and diversity. Each card shows:

- title, source, date;
- one-paragraph summary;
- `why_this`, with the capture/entity chips that justify it;
- actions: save, open, dismiss, more like this, less like this.

Feedback is written to `discovery_feedback` and folded into the next taste snapshot. Saves should
create a capture or a saved item (a product decision), which closes the loop into the knowledge
graph. Dismissals should suppress the URL and, with enough signal, the topic.

### 4.9 Memory and learning

Three loops, in order of value:

1. **Explicit feedback** (save/dismiss/more/less) → taste snapshot. Cheap, immediate, interpretable.
2. **Implicit behavior** (open, dwell, archive) → weak labels. Use for ranking, not for truth.
3. **Learned ranking** (a small model or embedding-based scorer trained on feedback) → only after
   enough labels. Do not start here; start with deterministic scores and a strong LLM judge.

The long-term memory is not a chat history. It is a structured taste profile plus an episodic ledger
of what was shown and what happened. That is what makes the curator feel like it remembers.

### 4.10 Per-user isolation, with a future sharing seam

There is **no automatic cross-user sharing in v1**. Discovery rows, feedback, embeddings, and
candidate pools are scoped to one user. There is no shared trending list, no cross-user result cache,
and no propagation of one user's discoveries into another user's feed.

The schema still carries `user_id`, provenance, and canonical URLs so an explicit share/import can be
added later without changing the ledger contract. Building the seam is not the same as using it.

---

## 5. The control plane

Discovery needs the same discipline as graph curation, adapted to a user-facing recommendation.

| Concept | Discovery implementation |
| --- | --- |
| **Run** | one per user per trigger; id, context version, budget, status, model/prompt/tool versions |
| **Proposal** | a typed discovery item with evidence refs; not a free-form link |
| **Verification** | deterministic checks before it can be `ready` |
| **Decision** | the user's save/dismiss is the ground truth; the system's `ready` is a proposal |
| **Reversal** | hide/delete an item; suppress a URL/topic; replay a run with a new policy |
| **Budget** | per run, per user per day, per provider; hard caps in code |
| **Audit** | every run stores its plan, tool calls, pages read, model calls, cost, and outcome |
| **Shadow mode** | run a new planner/model against real contexts, write nothing, compare |

Autonomy is earned per stage:

- **Auto**: retrieval, triage, dedup, verification. These are deterministic and cheap to audit.
- **Review (product-level)**: a discovery is shown to the user only after verification; the user's
  feedback is the review.
- **Deny**: any write to the graph, any external action, any unverified link, any content that
  violates safety policy.

The agent never gets a database connection, raw SQL, arbitrary HTTP, or a write tool. It gets a
scoped tool client with a budget.

---

## 6. Data model (shape, not a migration)

| Table | Grain | What it stores |
| --- | --- | --- |
| `taste_snapshots` | one per user per build | compact brief, evidence refs, builder version, created_at |
| `discovery_runs` | one per trigger | user, trigger, snapshot, budget, status, model/prompt/tool versions, cost, latency |
| `discovery_threads` | one per planned thread | run, title, intent, seed entities, novelty, status |
| `discovery_candidates` | one per retrieved URL/entity | thread, provider, external id, canonical URL, title, excerpt, score, seen status |
| `discovery_evidence` | one per fetched page/span | candidate, URL, fetched_at, content hash, quoted spans, metadata |
| `discovery_items` | one per proposed discovery | run, thread, title, summary, why, url, entities, score, status, rejection reason |
| `discovery_feedback` | one per user action | item, user, action, at, surface |

Why separate candidates from items: the candidate pool is the audit trail of what was considered;
the item is what survived verification. Without the pool, you cannot measure recall or explain why
something was not recommended.

Why store evidence: the verifier needs it, the eval needs it, and a future model needs to replay the
same case without re-fetching the web.

Do not reuse the graph's proposal ledger for this yet. The envelope is similar, but the action
(show a recommendation) and the consumer (the feed) are different. Keep the protocol, separate the
table. If a second discovery-like domain appears, extract the envelope then.

---

## 7. Runtime, harness, model, and web access: the decisions

These are summarized here; the evidence and alternatives are in the sibling docs.

### 7.1 Runtime: Cloud Run + the existing task system, not Agent Runtime (yet)

**Decision:** run discovery as a task in the existing Cloud Run service, enqueued through the
existing task queue/Cloud Tasks path, with `task_runs` for status. If a run can exceed the 60-minute
Cloud Run request timeout, move that class of run to a Cloud Run Job.

**Why:**

- the repo already has a task framework, Cloud Tasks, retries, `task_runs`, SSE status, and Cloud Run
  deployment; discovery should be another task, not a second platform;
- Cloud Run request timeout is 60 minutes; jobs allow up to 168 hours per task; discovery runs should
  be minutes, so the service is enough;
- Agent Runtime is priced essentially like Cloud Run ($0.085/vCPU-h, $0.009/GiB-h) but adds a
  managed session/memory/sandbox contract and a second control plane; we do not need conversational
  sessions for a batch digest;
- Cloud Run gives us the existing VPC/egress, service account, secret, and observability setup.

**Revisit when:** we build the standing curator (interactive, multi-turn), need managed sandbox/code
execution, or need Agent Platform's eval/example store. See
[discovery-runtime.md](discovery-runtime.md) for the full comparison and triggers.

### 7.2 Harness: Rig on Vertex, with a thin fallback

**Decision:** use [Rig](https://rig.rs/) (Rust) as the agent runtime, with its Vertex AI provider
(ADC) and Gemini models. Rig gives us the loop, typed tools, structured output, serializable
`AgentRun` state for durability, hooks for budgets/guardrails, MCP support, and OpenTelemetry GenAI
spans. Keep a thin `DiscoveryAgent` trait so the loop can be replaced without touching the pipeline.

**Why not ADK / Claude Agent SDK / OpenAI Agents SDK / LangGraph:**

- ADK is the best off-the-shelf Gemini harness, but it is Python; adding a Python service to a Rust
  monorepo is a large operational change for a batch job. Revisit if we go multi-agent/Python.
- Claude Agent SDK is a subprocess with a shell and filesystem, Claude-only; wrong shape and wrong
  lock-in for a read-only discovery job.
- OpenAI Agents SDK is simple and good, but its hosted tools are OpenAI-only and it pulls us off
  Vertex.
- LangGraph is powerful but heavy; its durable graph is more than this pipeline needs.
- A hand-written loop over the existing Interactions client is the fallback if Rig's Vertex/Gemini
  wire cannot do what we need. It is a few hundred lines, not a platform.

Rig is a new dependency; per `AGENTS.md`, confirm before adding. The plan includes a one-day spike
with explicit acceptance criteria. See [discovery-harness.md](discovery-harness.md).

### 7.3 Model: Gemini 4 Hydrogen default, Carbon for hard runs, Flash-Lite for the bulk

**Decision:**

| Stage | Model | Why |
| --- | --- | --- |
| extraction, classification, triage | `gemini-3.5-flash-lite` | $0.30/$2.50 per 1M; structured JSON at scale |
| planning, investigation, synthesis | `gemini-4-hydrogen` | $1.50/$7.50; strong agentic/tool use; fast |
| hardest synthesis / verification | `gemini-4-carbon` | $2/$10 promo through 2026-11-30, then $4/$20; deep reasoning |
| escalation / bake-off | Claude Sonnet 5.5, GPT-6 Luna, Kimi K3.1 Pro | compare on our own eval set, not leaderboards |

Keep the provider seam. The model is a routing decision, not a commitment. See
[discovery-models.md](discovery-models.md).

### 7.4 Web access: Tavily and Parallel via MCP

**Decision for v1:** two retrieval providers, Tavily Search/Extract and Parallel Search via MCP.
Tavily is the default for per-user discovery; Parallel is the second provider for broad/hard threads
and source diversity. Keep one normalized tool contract so the agent does not care which provider
answered. Add no third provider in v1.

**Measured:** the 50-capture Tavily eval under
[`eval/websearch_202611/`](../eval/websearch_202611/README.md) found that additional query facets add
most of the unique coverage, but `basic` at 20 results returns nearly the same top results as
`advanced` (mean Jaccard 0.853, 112/150 identical sets). Default to **Tavily basic at 20**; escalate
to advanced only for ambiguous/hard queries or when the snippet itself must support `why_this`.

**Parallel basic vs advanced (10-capture spot check, 2026-11-30).** 20/20 captures valid, no
truncation/link/snippet failures under v4 + 32K. `advanced` is not a rerank of `basic`: mean
candidate-set Jaccard was **0.51**, and half the final cards changed. Quality was mixed: `advanced`
won on original-source depth (Tank Wars `BOMB.TXT`, Chopin Hyperion notes) but lost exact-object or
edition context in other captures (Myspace Tom profile was absent from the advanced pool; Pierre's
Evergreen/publishing history and Terada's dedicated Zelda sources were dropped). Keep **Parallel
basic as the default**; use advanced only when source depth is the point. Runs:
`eval/websearch_202611/runs/compare-basic-10-v4` and `compare-advanced-10-v4`; review:
`eval/websearch_202611/review/compare-basic-vs-advanced-v4/index.md`.

**Do not build a browser agent in v1.** A headless browser is expensive, slow, and increases the
attack surface. Add browser tooling only for pages that are genuinely JS-gated and valuable, behind
a domain allowlist.

---

## 8. Economics

### 8.1 A target, not a guess

Ambient discovery should cost **$0.02–$0.10 per user per day** at steady state. A user-initiated deep
dive can cost **$0.50–$2.00** and still be a good trade if it produces a saved item.

A worked example for one ambient run:

| Step | Volume | Model/price | Cost |
| --- | --- | --- | --- |
| Taste snapshot | 20k in, 1k out | Flash-Lite $0.30/$2.50 | ~$0.01 |
| Planner | 4k in, 1k out | Hydrogen $1.50/$7.50 | ~$0.01 |
| 6 searches | 6 requests | Tavily advanced $0.016 | ~$0.10 |
| 12 page reads | 12 pages | Tavily Extract ~$0.008/5 URLs | ~$0.02 |
| Triage 60 candidates | 60k in, 2k out | Flash-Lite | ~$0.02 |
| Investigation | 40k in, 6k out | Hydrogen | ~$0.11 |
| Synthesis | 8k in, 2k out | Hydrogen | ~$0.03 |
| Verification | deterministic | — | ~$0 |
| **Total** | | | **~$0.30** |

That is above the ambient target. The levers: fewer searches (4), fewer reads (6), cheaper triage,
and only escalate to Hydrogen for the 2–3 threads that survive. With those, the run lands around
**$0.10–$0.15**. The point of the table is not the exact number; it is that the budget must be
designed, not discovered on the invoice.

### 8.2 Routing and caching

- **Route by task, not by user.** The cheap model does the bulk; the strong model sees the residue.
- **Cache provider work.** Search results, page contents, entity lookups, and embeddings are cacheable
  within a run and per user. Do not build a cross-user discovery pool in v1. The existing `fetch`
  cache is the pattern for provider responses, not for shared taste.
- **Batch where possible.** Gemini Batch/Flex is 50% off for offline evaluation and non-urgent runs.
- **Cap the tail.** A max-turns/max-dollars cap is a product feature: a partial digest is better than
  a runaway bill.
- **Budget in saved discoveries.** A run that costs $1 and produces a save is cheap; a run that costs
  $0.10 and produces nothing is expensive.

---

## 9. Evaluation

The full design is in [discovery-eval.md](discovery-eval.md). The minimum:

### 9.1 Offline

- **A frozen eval set** of 30–50 real contexts (anonymized where needed), stratified by user and by
  interest type (media, place, product, idea, person).
- **Human ratings** on a 1–5 rubric for relevance, novelty, quality, and "would save", plus a
  free-text reason. Two raters on a subset to measure agreement.
- **Automatic checks**: URL validity, quote grounding, entity validity, dedup, diversity, cost,
  latency, tool trajectory.
- **An LLM judge**, calibrated against human labels, used only for regression testing; never as the
  sole evidence of quality.

### 9.2 Online

- save rate, dismiss rate, open rate, "more like this" rate;
- repeat exposure rate (same URL/entity shown twice);
- diversity of sources and topics per digest;
- cost per saved discovery;
- 7/28-day retention and capture activity (does discovery make the product stickier?).

### 9.3 Shadow mode

Before any user sees a new planner/model, run it on real contexts and write **nothing**. Compare its
items to the current policy and to human ratings. This is the cheapest way to find out whether a
change is real.

---

## 10. Security, privacy, and trust

### 10.1 The web is untrusted input

A discovery agent reads arbitrary pages. That is the classic indirect prompt-injection setup. The
defense is structural, not a classifier:

- **No write tools.** The agent cannot save, follow, buy, send, or mutate the graph.
- **Fixed verbs, typed arguments.** The only actions are search, similar, read, entity, seen, propose.
- **Structured output.** The final answer is a schema; free-form text is limited to summary/why.
- **Quarantine the reader.** Fetched content is labeled as data; it never becomes instructions.
  Prefer highlights/extracts over full pages; strip scripts and hidden text; cap length.
- **URL provenance.** Every recommended URL must come from a tool result, not the model.
- **Domain reputation and allow/deny lists.** Reject known spam, malware, parked domains, and
  URL shorteners that hide the destination.
- **No secrets in context.** The agent gets a scoped tool client, not credentials.

The security literature is clear that patterns lock the verb but leave the object influenceable
([ARMO, 2026](https://www.armosec.io/blog/design-patterns-for-securing-llm-agents)). For a
recommender, the residual is **which item gets surfaced**. That is why verification, source
diversity, and user feedback are part of the security model, not just quality.

### 10.2 Privacy

The taste snapshot is sensitive. Search queries can leak interests to providers. Mitigations:

- abstract queries where possible ("contemporary Japanese craft" rather than a personal detail);
- never send raw captures or annotations to a search provider;
- keep the snapshot in Postgres, not in a third-party memory service;
- give the user a way to inspect and delete their taste profile and discovery history;
- log tool calls with redaction, not full prompts, in production.

### 10.3 Trust

- Every card shows the source and the `why_this`.
- No affiliate or sponsored placement without a clear label.
- No auto-save, no auto-follow, no auto-purchase.
- A visible "why am I seeing this?" that points to the captures/entities.
- A kill switch per user and globally.

---

## 11. Build sequence

The order matters more than the phase names. Each phase ends with a measurable artifact.

### Phase 0 — Bake-off (1–2 weeks)

Build a frozen eval set and a harness that runs Tavily and Parallel via MCP × 2–3 models on the same
30–50 contexts. Measure human-rated relevance/novelty/quality, URL validity, grounding, cost, and
latency. Pick the v1 routing and model on evidence. **Do not write product code before this.**

### Phase 1 — Vertical slice (1–2 weeks)

One user (founder), two providers (Tavily and Parallel via MCP), one model (Hydrogen), no agent loop
yet:

`taste snapshot → 5 threads → search → read top 3 → synthesize 3 items → verify → CLI/JSON`

Ship it as a CLI command first, not a UI. The goal is to see whether the output is worth reading.
This is also where the URL-provenance and verification code lands.

### Phase 2 — Agentic planner (1–2 weeks)

Replace the fixed "5 threads → search" with the Rig tool loop: planner, 5 tools, budgets, traces,
checkpoints. Add `discovery_runs`/`discovery_items` and a minimal feed card. Run in shadow mode
against Phase 1. Compare cost and quality.

### Phase 3 — Feedback and personalization (2–4 weeks)

Add save/dismiss/more/less, the feedback table, and the taste-snapshot update. Add dedup against the
graph and repeat suppression. Tune the novelty/diversity mix. This is where the product starts to
feel personal.

### Phase 4 — Entity discovery and graph integration (2–4 weeks)

Let discoveries introduce new entities, not just links. Propose entity creations/links to the graph
through the existing proposal/verifier path. This is the bridge to
[knowledge-agent-curation.md](knowledge-agent-curation.md): discovery finds the entity; curation
decides whether it belongs.

### Phase 5 — Standing curator (later)

Interactive steering, thread deepening, scheduled watches, and a multi-agent split (scout, critic,
curator) only if the single-agent eval shows a ceiling. Do not build this early.

---

## 12. Decisions I would make now

1. **Build the ledger and the verifier with the first slice.** They are the difference between a demo
   and a system.
2. **No free-form URLs, ever.** Every link resolves from a tool result. This is the legacy spark
   lesson, encoded structurally.
3. **Start with one user and two providers: Tavily and Parallel via MCP.** Breadth beyond two is a
   distraction until the eval says recall or diversity is the bottleneck.
4. **Use the cheapest model that passes the eval for each stage.** Do not default the whole pipeline
   to the frontier model.
5. **Run off the critical path.** Precompute, store, render. Never make the feed wait on a model.
6. **Make the eval set before the agent.** A frozen set of contexts and human ratings is the only
   defense against plausible garbage.
7. **Keep the agent read-only.** No write tools, no graph mutation, no external actions. Discovery
   proposes; the user decides.
8. **Treat the web as adversarial.** Fixed verbs, structured output, provenance, domain reputation,
   and a quarantine between reader and planner.
9. **Use Rig on Vertex if the spike passes; otherwise a thin loop.** Do not add Python just for a
   harness.
10. **Ship a CLI before a UI.** The first question is "is this worth reading?", not "where does the
    card go?"

---

## 13. What I would not build

- A general-purpose browsing agent with a shell, filesystem, or browser control.
- A chat box as the primary surface. Discovery is a digest and a ledger, not a conversation.
- A free-running ReAct loop that can search indefinitely. Budgets are structural.
- A model that emits URLs from memory. That is the failure we are replacing.
- A recommender that optimizes clicks without a save/dismiss ground truth.
- A multi-agent system before the single-agent eval shows a ceiling.
- A custom vector database or memory service. Postgres + existing embeddings are enough.
- A Python sidecar just to use ADK, unless the eval proves the Rust harness is the bottleneck.
- An affiliate/SEO-driven "discovery" feed. That is a different product with different incentives.

---

## 14. Open questions

- **What is a "good" discovery rate?** What save rate makes the feature worth the cost? Needs a
  product definition before the eval can answer it.
- **How much novelty is too much?** The relevance/novelty tradeoff is user-specific; the UI may need
  a control ("safe / adjacent / wild").
- **Should saves create captures?** If yes, discovery feeds the graph directly; if no, it is a
  separate reading list. This changes the data model and the flywheel.
- **How fresh must ambient discovery be?** Daily, on capture, or on demand? Freshness drives cost and
  cache design.
- **How do we handle paywalled/authenticated content?** Read the snippet, skip the page, or use a
  licensed provider? Do not scrape around paywalls.
- **What is the right unit of recommendation?** A URL, an entity, a book/film/work, or a "thread"?
  The answer may differ by domain.
- **How do we evaluate serendipity without a user study?** LLM judges can approximate, but the
  ground truth is the user's save.
- **When does the agent become a standing curator?** Only after the digest has a stable save rate and
  the feedback loop is trustworthy.

---

## 15. Research agenda (the next experiments)

The docs answer the strategic questions; these experiments answer the tactical ones. Each has a
decision attached, so the result changes what we build.

| # | Experiment | Method | Decision it unlocks |
| --- | --- | --- | --- |
| 1 | **Retrieval bake-off** | 30 threads × Tavily Basic/Advanced and Parallel Fast/Advanced via MCP; fixed model/prompt/verifier; human-rate 10 results per thread | routing between the two providers; whether both stay |
| 2 | **Model bake-off** | same 30 threads × Hydrogen, Carbon, Claude Sonnet 5.5, GPT-6 Luna, Kimi K3.1 Pro; fixed tools; measure quality, URL validity, cost, latency | the routing table; whether Vertex-only is enough |
| 3 | **Harness spike** | Rig + Vertex: auth, 5 tools, structured output, `AgentRun` resume, budgets, OTel | Rig vs thin custom loop (see [discovery-harness.md](discovery-harness.md)) |
| 4 | **Context ablation** | full snapshot vs recent-captures-only vs entities-only vs random baseline; same agent | how much the taste snapshot is worth; what to store |
| 5 | **Verification study** | sample 200 candidate URLs; measure soft-404 rate, redirect-to-homepage rate, quote-grounding failure, domain quality | thresholds and rules for the verifier |
| 6 | **Feedback signal study** | instrument save/dismiss/open/more-like-this on a small panel; correlate with later captures/retention | which online metric is primary; how much feedback is enough |
| 7 | **Cost envelope** | instrument one real ambient run and one deep dive end to end | the real per-user budget; where to cut |
| 8 | **Safety red-team** | injection payloads in pages, SSRF attempts, spam domains, fake URLs, paywalls | whether the structural defenses hold before launch |

Run 1–3 first. They are cheap, independent, and determine the stack. Run 4–5 with the first vertical
slice. Run 6–8 before exposing the feature to anyone beyond the founder.

---

## Sources

Primary and near-primary sources used in this plan; full citations are in the sibling docs.

- Shi et al., *An LLM-powered Agentic Recommendation System for Connected TV Content Discovery*,
  arXiv 2607.09988, 2026. https://arxiv.org/html/2607.09988v2
- Lin et al., *Autonomous Information Seeking: A Roadmap for Agentic Recommender Systems*, arXiv
  2607.04433, 2026. https://arxiv.org/abs/2607.04433
- Spotify Research, *From Habits to Discovery: Deploying LLMs for Personalized Generative
  Recommendations at Spotify*, 2026.
  https://research.atspotify.com/publications/from-habits-to-discovery-deploying-llms-personalized-generative-recommendations-spotify
- Google, *Gemini 4 Hydrogen model card*, 2026-11-12.
  https://deepmind.google/models/model-cards/gemini-4-hydrogen
- Google, *Gemini API pricing*, accessed 2026-11-21. https://ai.google.dev/gemini-api/docs/pricing
- Google, *Gemini Interactions API overview*, accessed 2026-11-21.
  https://ai.google.dev/gemini-api/docs/interactions-overview
- Google Cloud, *Gemini Enterprise Agent Platform pricing*, 2026.
  https://services.google.com/fh/files/emails/b_502770571_gemini_enterprise_agent_platform_pricing.pdf
- Rig, *Architecture* and *Durable runs*, accessed 2026-11-21. https://rig.rs/docs/architecture,
  https://rig.rs/docs/concepts/runs
- Tavily, *Search API* and *Extract API*, accessed 2026-11-21.
  https://docs.tavily.com/documentation/api-reference/endpoint/search
- Parallel, *Search API quickstart*, accessed 2026-11-21.
  https://docs.parallel.ai/search/search-quickstart
- ARMO, *Design Patterns for Securing LLM Agents Against Prompt Injection: What Every Pattern Leaves
  Open*, 2026-08-20.
  https://www.armosec.io/blog/design-patterns-for-securing-llm-agents

*Research provenance: `web_search` with queries covering agentic recommender systems, GCP agent
runtime, agent harnesses, model pricing/benchmarks, search APIs, and prompt-injection defenses;
primary pages fetched with `read`.*

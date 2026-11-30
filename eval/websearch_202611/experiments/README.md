# Synthesis prompt experiment

**Scope:** prompt-only synthesis over the frozen 50-capture candidate pools. No Tavily, Parallel,
or other retrieval calls.

## Experiment status — 2026-11-23

Canonical decisions live in
[`plan/discovery-agent.md` §0](../../../plan/discovery-agent.md#0-decisions-from-the-first-eval-2026-11-23).
This file records experiment mechanics and evidence.

- **v2 is the evaluated reference** on the combined advanced+basic pool. All 50 captures have been
  reviewed.
- **The promoted synthesis prompt is the best basic-only candidate.** It lives at
  [`prompts/discovery_synthesis.md`](../../../prompts/discovery_synthesis.md). It adds exact-object
  and primary-text preservation to the role-free v2 structure; the pilot recovered the ROM cover
  gallery, the Myspace Tom profile, and the Gutenberg text without observed regressions.
- **Role balancing was tested and rejected.** Role quotas moved the role mix but did not reliably
  improve subjective quality; they are not a target.
- **Basic-only is the quality-per-cost candidate.** It is roughly **59% cheaper per capture** than
  advanced+basic. The remaining gap is secondary research/essay depth, not primary objects.
- **A full 50-capture basic-only set exists** at `runs/prompt-basic-v3-final/` (one sample per
  capture, 50/50 valid). The 10-capture pilot preceded it; a subjective audit of the full set is
  still the next gate.
- **One sample per capture.** The 50-capture set is the replication; do not claim per-capture
  significance. Use temperature 0, aggregate win rates, and objective regression checks. Re-run only
  a targeted capture when a result is ambiguous; do not build N=3 prompt sets.

## Prompt lineage

| Prompt | Status |
| --- | --- |
| v2 combined (historical) | Evaluated reference for combined advanced+basic pools; prompt file removed |
| v3.1–v3.4 (historical) | Numbered experiments; v3.4 was latest but had no final run; prompt files removed |
| [`prompts/discovery_synthesis.md`](../../../prompts/discovery_synthesis.md) | Canonical synthesis prompt; used by all three final 50-capture runs; 50/50 validated |
| v3.5 biography tie-breaker | Proposed below; not run |
| v3.6 language preference | Planned in [`plan/discovery-web.md` §11](../../../plan/discovery-web.md) |

Do not use v3.4 as the comparison baseline unless you are explicitly testing that branch.

## Evaluation set

All 50 captures are **development**. All were reviewed, and the prompt rules were derived from that
review, so there is no clean holdout inside the 50.

- Optimize on all 50; report results as development evidence.
- `synthesis2.md` is a comparator on the 19 audited captures, not gold.
- A real test requires **new captures outside the 50**, frozen prompt, no further tuning.
- Do not call any subset of the 50 a holdout.

## Inputs

Build one candidate JSON per capture from the existing advanced/basic JSONL. Include capture summary,
details, suggested searches, and deduped candidates with title/domain/snippet/best rank/query. Do not
include `synthesis1.md`, `synthesis2.md`, or audit notes in the agent input.

## Run

One subagent per capture, or small batches. Output to:

```text
eval/websearch_202611/experiments/runs/<prompt-version>/capture-<id>.json
```

No writes to the capture folders.

### Sampling and retries

One sample per capture. Do not retry validation or JSON-parse failures as if they were fresh samples;
record the raw output, mark the capture invalid, and fail the run. Retry only transient HTTP/network
failures.

## Canonical basic-only set

`runs/prompt-basic-v3-final/` is the 50-capture comparison set for the current best prompt.

| field | value |
| --- | --- |
| prompt | [`prompts/discovery_synthesis.md`](../../../prompts/discovery_synthesis.md) |
| pool | `experiments/inputs-basic/` |
| model | `gemini-3.8-flash` |
| temperature | 0 |
| samples | 1 per capture |
| coverage | 50/50 captures, 50/50 validated |
| manifest | `runs/prompt-basic-v3-final/manifest.json` |

Use this directory for Parallel comparisons. `runs/` is gitignored, so the path and manifest are
local; this section is the tracked pointer.

## Canonical Parallel sets

| mode | run directory | validation |
| --- | --- | --- |
| `basic` | `runs/prompt-parallel-basic-final/` | 50/50; `769` is pool-limited to 4 domains |
| `advanced` | `runs/prompt-parallel-advanced-final/` | 50/50; five distinct domains |

Both use one Parallel request per capture with the three illumination queries, `max_results=20`,
`max_chars_total=50000`, `client_model=gemini-3.8-flash`, and the same synthesis prompt. Each
directory has a `manifest.json` and 50 `capture-<id>.json` files. Raw runs are gitignored.

## Review pages

Render v1→v2 pages with:

```bash
./eval/websearch_202611/experiments/render_diff.py
```

Open `experiments/review/index.md`; each capture page shows the v2 stack, added/removed cards, and
editorial rationale. Generated pages are local/gitignored.

## Scoring

Automated checks:

- exactly five cards; distinct domains; one official max; no non-English Wikipedia; no duplicate
  paper/claim; no metadata/marketplace/listing; snippet is verbatim; paywall flags.

Human/LLM rubric (1–5):

- usefulness, relevance, novelty, source-role fit, redundancy, trust/paywall handling;
- credit high-quality blogs/YouTube that add first-hand evidence, demonstration, or interpretation,
  and penalize reaction/SEO/aggregator content.

Compare pairwise against `synthesis2` on the 19 audited captures, but label it as a **recovery**
metric. Compare against `synthesis1` and the quality review on all 50. Freeze the prompt before any
new-capture test.

## Pending experiment — biography tie-breaker (v3.5)

**Status:** proposed, not run. Motivated by capture **276** (Richard I. Cook), where Parallel's
stack leaned into systems literature while Tavily kept Cook's career memoir. The tempting prompt
change is to emphasize biography for lesser-known subjects; the risk is capture **169**, where a
generic Tapiovaara biography must not displace the exact **Maija 30** lamp.

**Hypothesis:** a biography rule helps lesser-known-person captures without reducing exact-object
or primary-source preservation.

Candidate rule, placed after the “Favor specificity…” bullet:

> **Biographical context is a tie-breaker, not an override.** If the capture centers on a less
> well-known person or creator, prefer a substantive profile, interview, obituary, or career
> retrospective over a generic overview of the broader topic. Never let it displace the exact
> object, primary work, or central paper. Skip it for widely known figures and incidental people.

Candidate self-check line:

> If the capture centers on a less well-known person, include one substantive biographical/context
> card when available — unless it would displace the exact object.

Wording notes:

- Say “person or creator **featured in** the capture,” not “creator of the capture” (which reads as
  the photographer/uploader).
- “Less well-known” means the person is the main subject, not a passing mention.
- This is subordinate to the existing exact-object, primary-source, one-overview, one-domain, and
  no-opaque-cards rules.

**A/B protocol:** copy the current prompt to a v3.5 candidate, change only this rule, and run one
sample per capture at temperature 0 over the existing `inputs-basic/` pools. No new retrieval calls.
Check 276 (should gain a substantive Cook context card without dropping the canonical paper), 169
(must keep the Maija 30 lamp), 100, and 138, then the full 50. Re-run only a targeted capture if a
result is ambiguous. Compare against `runs/prompt-basic-v3-final/` on exact-object preservation and
subjective usefulness.

**Kill criteria:** any exact-object regression on 169 or comparable captures, no improvement on 276,
or biography cards crowding out primary material. Record results here; do not tune on new captures.

## Hill-climb

Change one rule at a time. Keep a changelog. Do not tune on new test captures. Results on the 50 are
development evidence, not a generalization claim.

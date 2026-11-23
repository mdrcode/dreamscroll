# Synthesis prompt experiment

**Scope:** prompt-only synthesis over the frozen 50-capture candidate pools. No Tavily, Parallel,
or other retrieval calls.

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

## Hill-climb

Change one rule at a time. Keep a changelog. Do not tune on new test captures. Results on the 50 are
development evidence, not a generalization claim.

# Synthesis prompt experiment

**Scope:** prompt-only synthesis over the frozen 50-capture candidate pools. No Tavily, Parallel,
or other retrieval calls.

## Sets — and what is contaminated

All 50 captures were reviewed, and the prompt rules were derived from that review. There is **no
clean holdout inside the 50**.

- **Development:** the 19 captures with `synthesis2.md`. These are directly polluted by the audit and
  the human edits.
- **Regression set:** the other 31 captures. They were not directly edited, but the global rules were
  informed by their review. Use them to catch regressions, **not** to claim generalization.
- **Clean test:** new captures not in the 50, selected after the prompt is frozen. This is the only
  set that can support a generalization claim.
- **Reference:** `synthesis2.md` is a comparator, not gold. It measures how well a prompt recovers a
  human-curated edit under known contamination.

Do not describe the 31 as a holdout.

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

## Scoring

Automated checks:

- exactly five cards; distinct domains; one official max; no non-English Wikipedia; no duplicate
  paper/claim; no metadata/marketplace/listing; snippet is verbatim; paywall flags.

Human/LLM rubric (1–5):

- usefulness, relevance, novelty, source-role fit, redundancy, trust/paywall handling.

Compare pairwise against `synthesis2` on the development set, but label it as a **recovery** metric.
After the prompt plateaus, run the 31 regression captures once and compare against `synthesis1` and
the quality review. Freeze the prompt before the clean test.

## Hill-climb

Change one rule at a time. Keep a changelog. Do not tune on new test captures. A rule that only helps
the 19 is overfit to the human edits; the 31 can catch regressions but cannot prove generalization.

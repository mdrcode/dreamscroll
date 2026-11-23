# Synthesis prompt experiment

**Scope:** prompt-only synthesis over the frozen 50-capture candidate pools. No Tavily, Parallel,
or other retrieval calls.

## Sets

- **Development:** the 19 captures with `synthesis2.md` (human-audited second pass).
- **Holdout:** the other 31 captures. Do not tune the prompt on them.
- **Reference:** `synthesis2.md` for development; `synthesis1.md` plus the quality review for
  holdout. The reference is a comparator, not gold.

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

Compare pairwise against `synthesis2` on the development set. After the prompt plateaus, run the 31
holdout captures once and compare against `synthesis1` and the quality review.

## Hill-climb

Change one rule at a time. Keep a changelog. Never tune on holdout. If a rule only helps development,
it is overfit.

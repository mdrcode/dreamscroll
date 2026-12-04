# Discovery synthesis prompt eval

Prompt-only evaluation over frozen web-search candidate pools. No retrieval calls: each capture
already contains its Tavily or Parallel candidates.

## Layout

```text
eval/websearch_202611/
  run.py                       # run one prompt over one pool
  compare.py                   # neutral diff of two runs
  inputs/
    tavily-basic/              # 50 captures, Tavily basic
    parallel-basic/            # 50 captures, Parallel basic
    parallel-advanced/         # 50 captures, Parallel advanced
  providers/
    tavily-basic.jsonl
    parallel-basic.jsonl
    parallel-advanced.jsonl
```

Each `inputs/<pool>/capture-<id>.json` is the frozen model input. The source provider result sets are
under `providers/`; they are provenance, not needed to run the harness.

## Quick start

```sh
# Validate the inputs and write a manifest without calling the model.
python3 eval/websearch_202611/run.py \
  --pool eval/websearch_202611/inputs/tavily-basic \
  --out runs/baseline --dry-run

# Run the canonical prompt.
python3 eval/websearch_202611/run.py \
  --pool eval/websearch_202611/inputs/tavily-basic \
  --out runs/baseline

# Run a candidate prompt over the same pool.
python3 eval/websearch_202611/run.py \
  --prompt prompts/discovery_synthesis_v4.md \
  --pool eval/websearch_202611/inputs/tavily-basic \
  --out runs/candidate

# Review the diff.
python3 eval/websearch_202611/compare.py runs/baseline runs/candidate --out review/candidate
```

Defaults: `prompts/discovery_synthesis_v4.md`, `gemini-3.8-flash`, temperature `0`,
`max-output-tokens 32768`, `--cards 5`. `--pool` is required. `--capture-ids 276,169` targets a
subset.

## Contract

- **One sample per capture.** The 50 captures are the replication. Do not build N=3 prompt sets.
- **No validation retries.** Invalid JSON or invalid cards are recorded and fail the run; only
  transient HTTP/network errors retry.
- **Input cleanup is explicit.** Soft hyphens and zero-width characters are stripped from candidate
  snippets before prompting; candidates get stable 1-based `link_id`s. `manifest.json` records the
  cleanup.
- **Model output is selection-only.** The model returns `link_id`, role, `why_this`, paywall flag,
  synthesis, and warnings. URL, title, and snippet are hydrated from the selected link. `capture_id`
  identifies the capture; `link_id` identifies a candidate within it.
- **Structural validation only.** `run.py` checks exactly `--cards` cards, distinct domains,
  `link_id`s from the pool, and paywall flags. Editorial rules remain a human review.
- **Every run is self-describing.** `manifest.json` records the prompt/pool hashes, git commit,
  model, temperature, requested/valid/invalid/failed captures, and timestamp.
- **Outputs are disposable.** `runs/` and `review/` are gitignored; re-run instead of editing results.

## Comparison

`compare.py` writes `index.md` and one page per capture. Each page shows added, removed, and kept
cards, both syntheses, warnings, and a blank reviewer-notes section. It has no hardcoded verdicts.

## Eval exclusions

Do not add these captures to websearch eval sets without a deliberate reason:

- **Gradients:** `801`, `802`, `803`, `804`, `805`, `806`, `810` — near-identical maroon gradient
  images with no searchable entity; queries collapse to color-palette/stock results.
- **Japanese landscape/photo:** `799`, `807`, `808`, `809` — Mount Fuji / Enoden / coastal photos
  with no stable named subject beyond the place.

## Provider domain exclusion

Every websearch eval run must exclude `facebook.com` **at retrieval time**, not post-filter it.

- Tavily: `exclude_domains: ["facebook.com"]`.
- Parallel Search: `advanced_settings.source_policy.exclude_domains: ["facebook.com"]` (apex domain
  covers subdomains; do not use `turbo` if path filters are needed).
- If a provider cannot exclude domains, post-filter and record the deviation in run notes.

## Cost

One model call per capture. A full 50-capture run is 50 calls; use `--capture-ids` for targeted
rechecks.

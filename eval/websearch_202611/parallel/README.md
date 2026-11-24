# Parallel

## Current runs — 2026-11-23

Full 50-capture runs for `basic` and `advanced`:

- `runs/basic.jsonl`, `runs/advanced.jsonl`
- 100 requests, 2,000 results, 0 errors
- 20 results per request; 3 illumination queries per request
- `max_chars_total=50000`, `client_model=gemini-3.8-flash`
- Facebook excluded at retrieval
- per-capture sheets: `capture-<id>/basic.md`, `capture-<id>/advanced.md`

Synthesis sets and manifests:

- `../experiments/runs/prompt-parallel-basic-final/`
- `../experiments/runs/prompt-parallel-advanced-final/`

`basic` is the exact-object/editorial candidate; `advanced` is the research-depth candidate.
`fast` was piloted on 10 captures and rejected as the default: it collapsed the two-topic 538
capture to one facet. `turbo` was not evaluated.

**Required:** exclude Facebook at retrieval time:

```json
"advanced_settings": {
  "source_policy": {"exclude_domains": ["facebook.com"]}
}
```

Apex-domain matching covers `facebook.com` subdomains. Do not use `turbo` if path filters are
needed.

This folder will mirror `../tavily/`:

```text
parallel/
  index.md
  runs/
  capture-<id>/
    advanced.md
    basic.md
```

# Parallel

No runs yet. **Required:** exclude Facebook at retrieval time:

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

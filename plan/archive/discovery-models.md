# Models and providers for discovery

**Status:** Archived (2026-11-21 research; archived 2026-11-30). Model landscape is stale; current
routing is summarized in [discovery-agent.md](../discovery-agent.md).

**Question:** which model(s) and provider(s) should plan, investigate, synthesize, and verify
discoveries?

**Short answer:** Gemini on Vertex, routed by stage. `gemini-3.5-flash-lite` for extraction,
classification, and triage; `gemini-4-hydrogen` for planning, investigation, and most synthesis;
`gemini-4-carbon` for the hardest synthesis/verification and deep dives. Keep the provider seam and
run a bake-off against Claude Sonnet 5.5 and one cheap frontier challenger (GPT-6 Luna or Kimi K3.1
Pro) on our own contexts. Do not pick a model from a leaderboard.

---

## 1. What the task needs

Discovery is not coding, not chat, and not a single hard question. It needs:

| Capability | Why | Weight |
| --- | --- | --- |
| **Tool use** | search, read, entity, seen; multiple rounds | high |
| **Long context** | taste snapshot + several pages + results | medium-high |
| **Instruction following** | stay in budget, use refs, don't invent URLs | high |
| **Structured output** | typed items, evidence refs | high |
| **Semantic judgement** | relevance, novelty, "is this actually interesting?" | high |
| **Freshness** | current pages, dates, events | medium |
| **Cost** | cents per user per day | high |
| **Latency** | off critical path, but a run should finish in minutes | medium |
| **Multimodal** | screenshots are the input to the snapshot | low-medium |
| **Grounding** | citations for claims | medium |

The hardest requirement is not raw intelligence. It is **discipline**: use only retrieved URLs,
respect the budget, return a schema, and say "I could not verify this" instead of guessing.

---

## 2. The landscape (November 2026)

Prices are USD per 1M tokens (input/output), list, unless noted. Context windows are the model's
advertised maximum.

### 2.1 Google Gemini

| Model | Price | Context | Thinking | Position |
| --- | --- | --- | --- | --- |
| `gemini-4-carbon` | $2/$10 promo through 2026-11-30; **$4/$20 from 2026-12-01** | 1M | low/medium/high | deepest reasoning, long-horizon, verification |
| `gemini-4-neon` | $3/$15 | 1M | low/medium/high/xhigh | deeper than Hydrogen, faster than Carbon |
| `gemini-4-hydrogen` | $1.50/$7.50 | 1M | low/medium/high/xhigh | fast agentic workhorse |
| `gemini-3.5-flash-lite` | $0.30/$2.50 | 1M in / 64K out | minimal/low/medium/high | high-volume extraction, classification |

Google's own model card for Hydrogen (2026-11-12) reports:

| Benchmark | Hydrogen | Claude Sonnet 5.5 | GPT-6.1 Terra |
| --- | ---: | ---: | ---: |
| SWE-sweep | **13.5%** | 3.1% | 5.8% |
| Terminal-Bench 4.1 (cheating-adjusted) | 57.0% | **63.9%** | — |
| Agents' Last Exam v1.1 | **71.6%** | 60.4% | 69.8% |
| AutomationBench-AA | **76.1%** | 71.8% | 60.2% |
| Vending-Bench 2 (bank balance) | **$14,549** | $11,165 | $9,107 |
| OSWorld-2.1 (offline) | 77.6% | **83.9%** | 74.2% |
| HLE-Diamond | **58.8%** | 53.3% | 47.3% |

That is a strong agentic profile at $1.50/$7.50. It is the obvious default for the loop.

Carbon's official October 2026 table (as reported and analyzed by
[Giallo Studio](https://giallostudio.it/en/blog/gemini-4-carbon-benchmarks)) puts it first in 15 of
17 rows against Argon, GPT-6 Astra, Claude Opus 5.5, and Claude Fable 5.1, with two exceptions:
FrontierSWE 2 (third, 61.2% vs Astra 65.5%) and OSWorld-2.1 (second, 81.5% vs Opus 5.5 87.2%). The
Artificial Analysis Intelligence Index v5.0 is 59 (Carbon), 58 (Opus 5.5), 57 (Astra) — a tight
leading group, not a runaway. The caveat is important: many rows are Google-computed for Google
models; competitor numbers are vendor/leaderboard figures. Treat the table as a candidate list, not
a verdict.

**Gemini strengths for discovery:** Vertex integration/ADC, 1M context, strong tool use, structured
output, implicit caching (95% discount on cached input for prompts ≥4,096 tokens), Batch/Flex at 50%
off, and Google Search grounding.

**Gemini caveats:** structured output does not enforce `maxLength`/`minLength` (prompt-level only);
grounding retention is 30 days and independent of `store:false`; the Interactions API is the
recommended interface but the model card/table mixes API surfaces; model IDs move fast (3.8 Flash →
4 Hydrogen migration is already documented).

### 2.2 Anthropic Claude

| Model | Price | Context | Position |
| --- | --- | --- | --- |
| `claude-fable-5-2` | $8/$40 | 1M | demanding reasoning, long-horizon agents |
| `claude-opus-5-5` | $4/$20 | 1M | long-running agentic coding/knowledge work |
| `claude-sonnet-5-5` | $2/$10 | 1M | best speed/intelligence balance |
| `claude-haiku-5-5` | $0.10/$0.50 up to 100k prompt; $0.50/$2.50 above | 1M | high-volume classification/extraction |

All current Claude models support text+image input, tool use, 128K output, adaptive thinking, and a
1M context; knowledge cutoff June 2026. Batch is 50% off; cache reads are 10% of base input (2.5% on
Fable 5.2, 5% on Opus 5.5/Sonnet 5.5); fast mode is premium.

**Strengths:** excellent instruction following, tool use, long-horizon agent behavior, strong
computer-use (Opus 5.5 87.2 OSWorld), good writing voice for `why_this`, prompt caching.

**Caveats:** not on Vertex's Gemini path (Claude is available on Google Cloud via a separate
model offering, but not through the same Interactions client); a second provider contract; higher
output cost than Hydrogen for equivalent work.

### 2.3 OpenAI

| Model | Price (leaderboard/list) | Context | BrowseComp |
| --- | --- | --- | ---: |
| `gpt-6-astra` | $10/$50 | 1.1M | 91.5 |
| `gpt-5.6-sol` | $5/$30 | 1.1M | 90.4 |
| `gpt-5.6-terra` | $2/$12 | 1.1M | 87.5 |
| `gpt-5.6-luna` | $0.20/$1.20 | 1.1M | 83.3 |

OpenAI's lineup moved to GPT-6/GPT-5.6; the GPT-6.1 Sol/Terra names appear in Google's Hydrogen
comparison. OpenAI's hosted web search is convenient but ties search to the model vendor; check the current
price sheet before modeling it.

**Strengths:** strong browsing/reasoning at the frontier; cheap Luna is a serious value option;
good structured outputs and tool calling.

**Caveats:** off Vertex; a second provider; hosted tools are OpenAI-only; pricing changes fast.

### 2.4 Open-weight and challenger models

From the BrowseComp leaderboard ([LLM Stats, updated 2026-11-21](https://llm-stats.com/benchmarks/browsecomp)):

| Model | Score | Size | Context | Price | Note |
| --- | ---: | ---: | ---: | --- | --- |
| Kimi K3.1 Pro | **92.1** | 2.8T | 1M | $2/$10 | leader; Moonshot |
| LongCat-2.5 | 91.9 | 1.6T | 1M | $0.30/$1.20 | extraordinary value if reliable |
| GPT-6 Astra | 91.5 | — | 1.1M | $10/$50 | OpenAI frontier |
| Kimi K3 | 91.2 | 2.8T | 1M | $2.85/$14.25 | |
| Claude Opus 5 | 90.8 | — | 1M | $5/$25 | |
| GPT-5.6 Sol | 90.4 | — | 1.1M | $5/$30 | |
| GPT-5.6 Terra | 87.5 | — | 1.1M | $2/$12 | |
| Claude Sonnet 5 | 84.7 | — | 1M | $2/$10 | |
| Hy3 | 84.2 | 295B | 262K | $0.14/$0.58 | top open-weight; Tencent |
| DeepSeek-V4-Pro-Max | 83.4 | 1.6T | 1M | $1.30/$2.60 | |
| MiniMax M3 | 83.5 | 428B | 1M | $0.28/$1.10 | |

**Read this table carefully.** BrowseComp is a short-answer, hard-to-find-fact benchmark. It measures
persistence and search creativity, not taste, novelty, or recommendation quality. The scores are
self-reported; harnesses differ; a model that wins BrowseComp can still produce boring
recommendations. It is useful as a **search-capability prior**, not as a product decision.

The value spread is real, though. LongCat-2.5 at $0.30/$1.20 with a 91.9 self-reported BrowseComp is
the kind of option that should be tested, not dismissed. The risk is provider reliability, data
terms, and tool-calling maturity, not capability.

---

## 3. What the benchmarks do and do not tell us

### 3.1 BrowseComp

- **What it is:** 1,266 questions requiring persistent browsing to find hard-to-locate, entangled
  facts. Short, verifiable answers. ([Wei et al., 2025](https://arxiv.org/abs/2504.12516))
- **What it measures:** search persistence, query formulation, multi-hop reasoning, reading.
- **What it misses:** taste, novelty, open-ended synthesis, recommendation quality, source quality,
  user-specific relevance, cost per accepted item.
- **How to use it:** as a prior for the investigation model. If a model cannot find a page, it will
  not discover interesting ones. But do not ship a model because of it.

### 3.2 Artificial Analysis / Vals / vendor tables

Aggregate indices compress very different tasks. A 1–2 point difference is noise. Vendor tables mix
self-computed and third-party rows. Use them to select 2–3 candidates, then run our own eval.

### 3.3 The only benchmark that matters

A frozen set of 30–50 real recommendation contexts, human-rated on relevance/novelty/quality/
"would save", with URL validity and grounding checks. See [discovery-eval.md](discovery-eval.md).
The model that wins there wins, even if it loses BrowseComp.

---

## 4. Routing plan

### 4.1 By stage

| Stage | Default | Why | Escalate when |
| --- | --- | --- | --- |
| Snapshot extraction | Flash-Lite | cheap, structured, high volume | ambiguous entities → Hydrogen |
| Candidate triage | Flash-Lite + embeddings | 50–200 candidates; only top N survive | borderline cluster → Hydrogen |
| Thread planning | Hydrogen | needs semantic breadth and diversity | repeated bland plans → Carbon |
| Investigation | Hydrogen | tool use, reading, judgement | hard/ambiguous thread → Carbon |
| Synthesis | Hydrogen | writing + grounding + schema | low-quality `why_this` → Carbon |
| Verification judge | deterministic + Carbon | high-stakes, low-volume | human review |
| Eval judge | Carbon / Claude Opus 5.5 | calibration, not production | human spot-check |

### 4.2 By budget

- **Ambient run:** Flash-Lite + Hydrogen, 4–6 searches, 6–12 reads, ≤$0.10.
- **Thread deep dive:** Hydrogen + Carbon escalation, 8–12 searches, 15–25 reads, ≤$1.00.
- **Eval/judge:** Carbon or Claude Opus 5.5, offline/batch, not per-user.

### 4.3 Why not one model

A single frontier model for everything is 3–10× the cost and often worse at the mechanical stages.
A single cheap model is worse at the semantic stages. Routing is the whole game. The pipeline should
take model IDs from config, log them on the run, and make a change a config deploy, not a code
change.

---

## 5. Provider mechanics that affect the design

### 5.1 Vertex / Gemini

- Production uses **Vertex** (`aiplatform.googleapis.com`, location `global`) with ADC, not an API
  key. Keep this; it is already how illumination works.
- `store: false` for normal runs. Stored interactions expire in 7 days on Vertex; `store: true` is a
  debug opt-in and retains user media.
- Grounding with Google Search retains prompt/context/output for 30 days, independent of `store`.
  That is a privacy decision, not just a cost one.
- `max_output_tokens` includes thinking tokens; the app's 8,192 ceiling is deliberate. Discovery
  synthesis may need more; set a per-stage limit rather than raising the global one.
- Implicit caching gives 95% off cached input for prompts ≥4,096 tokens. Put the stable preamble,
  tool definitions, and instructions first; put the volatile snapshot last.
- Batch/Flex is 50% off for offline eval and non-urgent runs.
- Structured output ignores `maxLength`; enforce lengths in code and prompt.

### 5.2 Anthropic

- Prompt caching is explicit (`cache_control`) or automatic; cache writes cost 1.25× (5 min) or 2×
  (1 h); reads cost 10% (or less on newer models).
- Batch is 50% off.
- Tool-use system prompt adds tokens; budget for it.
- Claude on Google Cloud exists, but as a separate model offering; it is not a drop-in for the
  existing Vertex Interactions client.

### 5.3 OpenAI

- Responses API is the primary surface; hosted tools are convenient but vendor-locked.
- Batch and prompt caching reduce cost; verify current rates.
- The deep-research model line has churned (o3/o4 shutdowns); do not build on a preview model.

### 5.4 Model drift

- **Pin model IDs.** A floating alias is a behavior change you did not deploy.
- **Record** model, prompt version, tool version, and provider request id on every run.
- **Eval on change.** A provider update is a release event; the eval set is the regression suite.
- **Keep a fallback.** If the primary model is unavailable, degrade to a cheaper model with a
  smaller budget, not to no discovery.

---

## 6. Cost model

One ambient run, using the routing above:

| Stage | Tokens | Model | Cost |
| --- | --- | --- | --- |
| Snapshot | 20k in / 1k out | Flash-Lite | ~$0.01 |
| Plan | 4k in / 1k out | Hydrogen | ~$0.01 |
| Triage | 60k in / 2k out | Flash-Lite | ~$0.02 |
| Investigate 3 threads | 40k in / 6k out | Hydrogen | ~$0.11 |
| Synthesize | 8k in / 2k out | Hydrogen | ~$0.03 |
| Verify | deterministic + 5k in | Carbon (only failures) | ~$0.02 |
| **Model total** | | | **~$0.20** |
| Search (6 Exa auto) | | | ~$0.04 |
| Contents (12 pages) | | | ~$0.01 |
| **All-in** | | | **~$0.25** |

The ambient target is $0.02–$0.10, so the first version must cut:
- 4 searches instead of 6;
- 6–8 reads instead of 12;
- Hydrogen only for the 2 threads that survive triage;
- Flash-Lite for synthesis of low-stakes items, Hydrogen for the top 3;
- cache the snapshot and preamble.

With those, ~$0.08–$0.12 is achievable. A deep dive at $0.50–$2.00 is fine if it produces a save.

**Measure cost per saved discovery.** A $1 run with one save is cheaper than ten $0.10 runs with
none.

---

## 7. The bake-off

### 7.1 Design

- **Contexts:** 30–50 frozen snapshots from real users (start with the founder + a handful of
  consented accounts), stratified by interest type.
- **Providers:** Exa and Parallel (and optionally Brave) as the retrieval variable.
- **Models:** Gemini 4 Hydrogen, Gemini 4 Carbon, Claude Sonnet 5.5, and one of GPT-6 Luna / Kimi
  K3.1 Pro / LongCat-2.5 if access is practical.
- **Fixed:** prompt, tools, budgets, verification, and the eval rubric. Only model/search changes.
- **Runs:** 2–3 per cell to see variance; report medians and ranges, not a single number.
- **Judging:** two human raters on a subset; an LLM judge calibrated to them for the rest.
- **Metrics:** relevance@5, novelty@5, quality@5, would-save rate, URL validity, quote grounding,
  source diversity, cost per run, cost per save, latency, tool-call count, failure rate.

### 7.2 Decision rule

Pick the cheapest configuration whose would-save rate is within the confidence interval of the best.
Do not pay 5× for a 2-point improvement that two raters cannot agree on.

### 7.3 What would change the answer

- If Gemini 4's tool-calling is unreliable in Rig, try Claude Sonnet 5.5 or Gemini via a custom
  Interactions loop.
- If search recall is the bottleneck, add Parallel before changing models.
- If `why_this` quality is the bottleneck, try Carbon or Claude Opus 5.5 for synthesis only.
- If cost is the bottleneck, move triage and synthesis down, not the investigator.

---

## 8. Recommendation

1. **Default:** Gemini 4 Hydrogen on Vertex, via Rig's Vertex provider.
2. **Bulk:** Gemini 3.5 Flash-Lite for extraction/triage.
3. **Escalation:** Gemini 4 Carbon for hard synthesis/verification and deep dives.
4. **Challengers:** Claude Sonnet 5.5 and one cheap frontier model in the bake-off.
5. **Do not** put a frontier model on every stage; route.
6. **Do not** choose a model from BrowseComp alone; use it to shortlist.
7. **Do not** let the provider seam leak into the pipeline; the pipeline takes a model ID and a
   client, not a vendor SDK.

---

## Sources

- Google, *Gemini API pricing*, accessed 2026-11-21. https://ai.google.dev/gemini-api/docs/pricing
- Google, *Choosing a model*, accessed 2026-11-21.
  https://ai.google.dev/gemini-api/docs/choosing-a-model
- Google DeepMind, *Gemini 4 Hydrogen model card*, 2026-11-12.
  https://deepmind.google/models/model-cards/gemini-4-hydrogen
- Giallo Studio, *Gemini 4 Carbon benchmarks: the full table and how to read it*, updated
  2026-11-14. https://giallostudio.it/en/blog/gemini-4-carbon-benchmarks
- Anthropic, *Models overview*, accessed 2026-11-21.
  https://platform.claude.com/docs/en/about-claude/models/overview
- Anthropic, *Pricing*, accessed 2026-11-21.
  https://platform.claude.com/docs/en/about-claude/pricing
- OpenAI, *Pricing* (business page; API rates vary). https://openai.com/business/pricing/
- LLM Stats, *BrowseComp leaderboard*, updated 2026-11-21.
  https://llm-stats.com/benchmarks/browsecomp
- Wei et al., *BrowseComp: A Simple Yet Challenging Benchmark for Browsing Agents*, 2025.
  https://arxiv.org/abs/2504.12516
- Google, *Interactions API overview*. https://ai.google.dev/gemini-api/docs/interactions-overview
- Google, *Grounding with Google Search*. https://ai.google.dev/gemini-api/docs/google-search
- Google, *Structured output*. https://ai.google.dev/gemini-api/docs/structured-output
- Repo: `plan/prod-vertex-gemini.md`, `src/llms/gemini/`, `src/config/config_def.rs`.

*Research provenance: `web_search` for model pricing, model cards, BrowseComp, and provider
comparisons; primary pages fetched with `read`. Leaderboard scores are self-reported and labeled as
such.*

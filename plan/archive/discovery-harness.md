# Agent harness for discovery

**Status:** Archived (2026-11-21 research; archived 2026-11-30). Decisions summarized in
[discovery-agent.md](../discovery-agent.md).

**Question:** what should run the agent loop — Google ADK, Claude Agent SDK, OpenAI Agents SDK,
PydanticAI, LangGraph, Rig, or a hand-written loop?

**Short answer:** use **Rig** (Rust) with its Vertex AI provider and Gemini models. It is the only
mature Rust-native harness with typed tools, structured output, serializable durable runs, hooks,
MCP, and OpenTelemetry GenAI spans. It keeps discovery inside the existing Rust service and Cloud Run
deployment. If the one-day spike fails on Vertex/Gemini specifics, fall back to a thin loop over the
existing Interactions client. Do not add a Python sidecar just to use ADK; revisit ADK if discovery
becomes a multi-agent, conversational product.

---

## 1. What the harness has to do

The harness is not the product. It is the machinery between "here is a taste snapshot" and "here are
verified discoveries." Its requirements follow from the job:

| Requirement | Why it matters |
| --- | --- |
| **Tool-calling loop** | search, similar, read, entity, seen; multiple rounds |
| **Typed tools** | JSON schema, argument validation, actionable errors |
| **Structured output** | final items must be a schema, not prose |
| **Turn/tool budgets** | a runaway loop is a cost incident |
| **Durable run state** | a crash/retry must not re-pay for finished steps |
| **Hooks** | redact, cap, veto, log, and inspect tool calls |
| **Observability** | per-run traces, tokens, cost, tool latency |
| **Provider seam** | Gemini today; Claude/GPT/open models for bake-offs |
| **MCP (optional)** | hosted search/fetch tools without custom clients |
| **Small operational surface** | one language, one image, one deploy path |
| **No shell/filesystem** | the agent reads the web; it does not run code |

Explicit non-requirements for v1: multi-agent handoffs, voice, realtime, browser control, managed
sessions, long-term managed memory, a visual builder, or a chat UI.

---

## 2. The candidates

| Harness | Language | Model freedom | Loop | Durable runs | Eval | Ops fit for this repo |
| --- | --- | --- | --- | --- | --- | --- |
| **Rig** | Rust | 20+ providers, Vertex ADC | yes, typed tools | `AgentRun` serializable state machine | via tracing/your harness | **best**: same language, same image |
| **Google ADK 2.0** | Python, TS, Go, Java, Kotlin | Gemini-first, others via adapters | yes, graph workflows | session/state, long-running patterns | built-in (Python) | second runtime; best if Python |
| **Claude Agent SDK** | Python, TS | Claude only | Claude Code loop | session store, subprocess | limited | wrong shape: subprocess + shell |
| **OpenAI Agents SDK** | Python, TS | OpenAI-first; other models via adapters | imperative runner | via Temporal/Dapr/Restate/DBOS | tracing + OpenAI evals | pulls off Vertex; hosted tools OpenAI-only |
| **PydanticAI** | Python | model-agnostic | yes, typed | 9 durable engines | Pydantic Evals | strong Python option, still a second runtime |
| **LangGraph** | Python, JS | model-agnostic | graph/state machine | checkpointer (Postgres/Redis) | LangSmith | powerful, heavy; graph is more than we need |
| **Custom loop** | Rust | whatever we wire | hand-written | we build it | we build it | smallest dependency, most code |

---

## 3. Rig, in detail

### 3.1 Why it fits

[Rig](https://rig.rs/) is a Rust library for LLM applications and agents. The 0.44 line has:

- **One facade, portable contracts.** `rig::providers::*` for provider clients, `rig::agent` for the
  loop, `rig::tool` for typed tools, `rig::vector_store` for retrieval.
- **Provider coverage.** OpenAI, Anthropic, Gemini, Vertex AI (ADC), Bedrock, Ollama, OpenRouter,
  DeepSeek, Moonshot, Perplexity, and more. Model choice becomes a string/config, not a rewrite.
- **A real agent loop.** `AgentBuilder` + `agent.prompt(..)` runs model → tool calls → results →
  repeat, with `max_turns`, hooks, streaming, and per-run overrides.
- **Typed tools.** `#[rig::rig_tool]` or the `Tool` trait; arguments are deserialized and validated
  before your code runs; errors can be written for the model or hidden from it.
- **Structured output.** `prompt_typed::<T>()` sends the JSON schema and deserializes the final
  answer, with retries.
- **Durable runs.** `AgentRun` is a serializable state machine (`CallModel`, `CallTools`, `Done`)
  that you can persist between steps and resume in another process. This is exactly the checkpoint
  primitive a discovery task needs.
- **Hooks.** Observe/rewrite/veto tool calls, patch requests, manage approvals, record entries.
- **MCP.** `rig::tool::rmcp` if we want hosted search/fetch MCP servers later.
- **Observability.** `tracing` spans following the OpenTelemetry GenAI semantic conventions:
  `invoke_agent`, `chat`, `execute_tool`, usage, tool outcomes. Works with any OTel backend.
- **Vertex AI.** `rig::vertexai::VertexAi::from_env()?.completion(id)` uses Application Default
  Credentials, which is exactly how production already authenticates to Vertex.

### 3.2 The caveats

- **It is a new dependency.** Per `AGENTS.md`, confirm before adding. The spike below is the
  confirmation mechanism.
- **Gemini wire differences.** Rig's Gemini client supports `generateContent` and an `interactions`
  path; the Vertex provider's exact surface must be verified. Discovery does not need server-side
  interaction state (we store our own run state), so `generateContent` with function calling is
  sufficient if that is what the Vertex provider exposes.
- **Grounding.** Rig's Gemini tool-calling path may not expose Google Search grounding steps. That is
  fine: search is a tool (`discovery_search`), not a model-side grounding feature. If we want
  grounding for freshness, make it a separate direct call or a tool wrapper.
- **Version pinning for durable runs.** `AgentRun` serialization refuses a different format version;
  resume with the same Rig version that saved it. Pin Rig and include its version in the run audit.
- **Ecosystem size.** Smaller than LangChain/ADK; fewer examples. The primitives are conventional,
  and the source is available.

### 3.3 What the integration looks like

```rust
// Sketch, not final code.
let model = rig::vertexai::VertexAi::from_env()?
    .completion(config.discovery_model_id);

let agent = AgentBuilder::new(model)
    .name("discovery")
    .preamble(discovery_prompt::PREAMBLE)
    .tool(DiscoverySearch::new(search.clone()))
    .tool(DiscoverySimilar::new(search.clone()))
    .tool(DiscoveryRead::new(fetch.clone()))
    .tool(DiscoveryEntity::new(fetch.clone()))
    .tool(DiscoverySeen::new(db.clone()))
    .default_max_turns(12)
    .build();

let run = AgentRun::new(planner_input).max_turns(12);
// Persist between steps; resume on retry.
// On Done, parse the typed proposal and hand it to the verifier.
```

The pipeline stages (snapshot, triage, verification, persistence) stay in ordinary Rust. The harness
only owns the loop.

### 3.4 Tool design rules

From Anthropic's tool-writing guidance and the repo's fetch discipline:

- **Few, workflow-shaped tools.** Five read tools + one propose tool. No `http_get`, no `sql_query`.
- **Return high-signal context.** Titles, URLs, dates, excerpts, source names; ids for follow-ups;
  truncate with a hint.
- **Errors are prompts.** "No cached page; try `discovery_read` on the canonical URL" beats
  `500`.
- **Namespace.** `discovery_*` makes the boundary obvious in traces and prompts.
- **No writes.** The only write is `discovery_propose`, validated server-side.
- **Normalize providers.** The model should see one result shape whether the result came from Exa,
  Parallel, or Brave.

---

## 4. Google ADK, in detail

[ADK](https://adk.dev/) is Google's open-source, code-first agent framework, 2.0 since May 2026. It
has:

- agents, tools, callbacks, sessions, state, memory, artifacts, events, runners;
- **graph-based workflows** (deterministic nodes + LLM nodes) and dynamic workflows;
- multi-agent hierarchies, agent-as-tool, task delegation;
- built-in evaluation (Python) with test files/evalsets, trajectory and final-response metrics;
- deployment to Agent Runtime, Cloud Run, or GKE, with managed sessions, tracing, and identity;
- native Gemini, model-agnostic via adapters; MCP, OpenAPI tools, human-in-the-loop confirmation.

**Why it is the best off-the-shelf choice for Gemini:** it is designed around Gemini's tool calling,
has a real graph runtime, and its eval/deploy story is integrated with the platform we already use.

**Why it is not the first choice here:**

- It is Python (or TS/Go/Java/Kotlin). The repo is Rust; adding a Python service means a second
  runtime, second dependency tree, second deploy artifact, second observability setup, and a
  cross-language boundary for every run.
- Discovery's pipeline is mostly deterministic stages around a bounded loop. ADK's graph runtime is
  attractive, but we can express the same stages as Rust functions with a typed state machine.
- The eval tooling is Python-only; if we used ADK Go/TS, we would lose it.
- Agent Runtime's managed sessions/memory are not needed for a batch digest.

**When to switch:** if discovery becomes conversational/standing, if we need multi-agent
orchestration that is painful in Rust, or if the team standardizes on Python for agents. At that
point, ADK + Agent Runtime is the natural pair.

---

## 5. Claude Agent SDK

The [Claude Agent SDK](https://code.claude.com/docs/en/agent-sdk/overview) exposes the Claude Code
loop: file read/edit, shell, web search, subagents, permission modes, MCP, automatic compaction,
sessions, and a `max_budget_usd` cap. Hosting docs are explicit that each session spawns a
`claude` CLI subprocess with a shell, a working directory, and JSONL transcripts on local disk; the
container needs ~1 GiB RAM, 5 GiB disk, and 1 CPU per agent as a starting point.

**Why it is wrong for discovery:**

- **Claude-only.** No Gemini/Vertex, no model bake-off.
- **Shell/filesystem by default.** The opposite of the read-only, no-code-execution posture we want.
- **Subprocess-per-session.** A batch worker would manage process trees and local state; Cloud Run
  scale-down loses transcripts unless a `SessionStore` is wired.
- **No graph/workflow primitive.** The model decides when to spawn subagents; we want deterministic
  stages and budgets.

It is an excellent harness for coding agents. Discovery is not a coding agent.

---

## 6. OpenAI Agents SDK

The [OpenAI Agents SDK](https://openai.github.io/openai-agents-python/) is a small, clean set of
primitives: agents, handoffs, guardrails, sessions, tracing, hosted tools, sandbox agents. It is
easy to learn and has durable-execution integrations (Temporal, Dapr, Restate, DBOS).

**Why not first:**

- Hosted tools (`WebSearchTool`, `FileSearchTool`, Code Interpreter) are OpenAI-only; using them
  locks the product to OpenAI and pulls us off Vertex.
- Its natural deployment is a Python/TS service, same second-runtime problem as ADK.
- The loop is imperative; complex deterministic stages are code you write anyway.
- It is a fine fallback if we decide the OpenAI ecosystem (GPT-6 + hosted search) is the better
  product bet. The provider seam should make that a config change, not a rewrite.

---

## 7. PydanticAI

[PydanticAI](https://pydantic.dev/docs/ai/overview/) is the strongest Python option for typed,
model-agnostic agents: Pydantic-validated outputs, dependency injection, usage limits (requests,
tokens, cost), MCP, durable execution via Temporal/DBOS/Prefect/Restate, Pydantic Evals, and
OpenTelemetry via Logfire.

It would be a good choice if the team were Python-first. It does not solve the Rust integration
problem, and its harness features (memory, planning, compaction, subagents) are more than the first
discovery slice needs.

---

## 8. LangGraph

[LangGraph](https://docs.langchain.com/oss/python/langgraph/graph-api) models agents as stateful
graphs with typed state, cycles, checkpointing (Postgres/Redis), human-in-the-loop interrupts, and
time-travel. It is mature and powerful.

**Why not:**

- It is Python/JS; second runtime.
- The graph/checkpointer is a larger abstraction than a five-stage pipeline needs. Rig's `AgentRun`
  gives durable stepping without a graph DSL.
- LangChain's abstraction depth is a debugging tax; the repo values legible, boring code.
- Its strengths (complex branching, multi-agent, time travel) are future problems, not v1 problems.

---

## 9. Custom loop

A hand-written loop over the existing `llms::InferenceClient` (extended to surface steps, function
calls, and call ids) is the smallest dependency:

- call model with tool definitions;
- parse `function_call` steps;
- execute tools;
- append `function_result` steps;
- repeat until `model_output` or budget;
- parse typed output; verify.

**Pros:** no new crate, full control, uses the existing provider seam, easy to audit.

**Cons:** you rebuild durable state, retries, hooks, OTel spans, token accounting, tool-schema
generation, MCP, and provider adapters. That is exactly the undifferentiated code Rig already has.

**Verdict:** keep it as the fallback if Rig's Vertex/Gemini path fails the spike. Do not start there
by default.

---

## 10. Recommendation

**Use Rig on Vertex AI.** Pin the version. Build a `DiscoveryAgent` trait so the harness is
replaceable:

```rust
#[async_trait::async_trait]
trait DiscoveryAgent: Send + Sync {
    async fn plan(&self, snapshot: &TasteSnapshot) -> anyhow::Result<Vec<Thread>>;
    async fn investigate(&self, run: &DiscoveryRun, thread: &Thread)
        -> anyhow::Result<Vec<ProposedItem>>;
}
```

The pipeline calls the trait; the Rig implementation lives behind it. If Rig is replaced by a custom
loop or an ADK service, the pipeline, verifier, ledger, and eval do not change.

### 10.1 The one-day spike

Acceptance criteria, in order:

1. **Auth:** `VertexAi::from_env()` works from a Cloud Run-like environment with ADC and no key file.
2. **Model:** call `gemini-4-hydrogen` with a preamble, five tool definitions, and a prompt that
   requires at least two tool calls.
3. **Tools:** arguments deserialize into typed structs; a tool error is visible to the model and the
   loop continues; parallel tool calls work if the model emits them.
4. **Structured output:** `prompt_typed::<DiscoveryProposal>()` returns valid JSON for a nested
   schema with arrays and optional fields.
5. **Durability:** serialize `AgentRun` between `CallTools` and resume in a fresh process; the
   pending calls re-emit and the run completes.
6. **Budgets:** `max_turns` stops a runaway loop; a hook can count tool calls and abort at a cap.
7. **Observability:** `tracing` spans show `invoke_agent`, `chat`, `execute_tool`, token usage, and
   tool outcomes.
8. **Failure:** a 429/5xx from the model is surfaced as a typed error, not a panic; retry policy is
   ours.

If 1–6 pass, adopt Rig. If 1–3 pass but 4–6 fail, use Rig for the loop and keep synthesis/durability
in our code. If 1–3 fail, write the thin loop.

### 10.2 What not to do

- Do not adopt ADK + Agent Runtime "because it is Google's" without a Python-service plan.
- Do not use the Claude Agent SDK for a read-only discovery job.
- Do not put a shell, filesystem, or browser in the agent container.
- Do not build a multi-agent framework before the single-agent eval shows a ceiling.
- Do not let the harness own the ledger, verifier, or budget policy; those are ours.

---

## Sources

- Rig, *Architecture*. https://rig.rs/docs/architecture
- Rig, *Agents*. https://rig.rs/docs/concepts/agent
- Rig, *Tools*. https://rig.rs/docs/concepts/tools
- Rig, *Durable runs*. https://rig.rs/docs/concepts/runs
- Rig, *Observability*. https://rig.rs/docs/concepts/observability
- Rig, *Model providers* (Gemini, Vertex AI, MCP, provider matrix).
  https://rig.rs/docs/integrations/model_providers
- Google, *Agent Development Kit*. https://adk.dev/
- Google, *ADK graph-based workflows*. https://adk.dev/graphs/
- Google, *ADK evaluation*. https://adk.dev/evaluate/
- Google, *ADK deploy to Cloud Run*. https://adk.dev/deploy/cloud-run/
- Google, *Build long-running AI agents with ADK*, 2026-05-12.
  https://developers.googleblog.com/build-long-running-ai-agents-that-pause-resume-and-never-lose-context-with-adk
- Anthropic, *Claude Agent SDK overview*. https://code.claude.com/docs/en/agent-sdk/overview
- Anthropic, *Hosting the Agent SDK*. https://code.claude.com/docs/en/agent-sdk/hosting
- OpenAI, *Agents SDK*. https://openai.github.io/openai-agents-python/
- Pydantic, *PydanticAI overview*. https://pydantic.dev/docs/ai/overview/
- LangChain, *LangGraph graph API*. https://docs.langchain.com/oss/python/langgraph/graph-api
- Speakeasy, *Choosing an agent framework in 2026*, 2026-11-09.
  https://www.speakeasy.com/blog/ai-agent-framework-comparison
- Anthropic, *Writing effective tools for agents*.
  https://www.anthropic.com/engineering/writing-tools-for-agents

*Research provenance: `web_search` for agent framework comparisons and Rig/ADK/Claude SDK docs;
primary docs fetched with `read`. Vendor claims are labeled where they matter.*

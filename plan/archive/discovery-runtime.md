# Discovery runtime on Google Cloud

**Status:** Archived (2026-11-21 research; archived 2026-11-30). Decisions summarized in
[discovery-agent.md](../discovery-agent.md).

**Question:** where should a per-user discovery run execute on GCP — Vertex/Gemini Enterprise Agent
Runtime, Cloud Run, Cloud Run Jobs, Cloud Tasks, GKE, or something else?

**Short answer:** reuse the existing Cloud Run service and task framework. A discovery run is a
bounded background task, not a conversation. Cloud Run gives us the request/worker model, the
service account, VPC egress, secrets, and observability we already operate. Agent Runtime is priced
almost identically, but its value is managed sessions/memory/sandbox for interactive agents — none of
which a batch digest needs. Move a run class to Cloud Run Jobs when it can exceed 60 minutes; revisit
Agent Runtime when we build the standing, interactive curator.

---

## 1. What the workload actually needs

| Requirement | Discovery reality | Consequence |
| --- | --- | --- |
| Trigger | schedule, capture burst, user "go deeper" | queue + scheduler, not a request path |
| Duration | 1–10 minutes typical; 30+ for deep dives | request timeout matters; jobs for the tail |
| Concurrency | many users, independent runs | horizontal scale, per-user isolation |
| State | run status, checkpoints, budget, artifacts | Postgres, not in-memory sessions |
| Retries | provider 429/5xx, transient fetch failures | idempotent task with bounded retries |
| Network | outbound to search/fetch providers; no inbound user traffic | controlled egress, allowlist |
| Identity | read-only tool client; no user credentials | dedicated service account, scoped secrets |
| Observability | tool calls, tokens, cost, latency, failure reasons | tracing + `task_runs` + provider metadata |
| Cost | cents per run; must be capped | hard budgets, cheap models, caching |
| Isolation | untrusted web content | no write tools, no shell, no arbitrary code |

The workload is **batch with an agentic core**, not a chat session. That single fact eliminates most
of Agent Runtime's differentiators.

---

## 2. The options

| Option | Trigger | Max duration | State | Ops surface | Best for |
| --- | --- | --- | --- | --- | --- |
| **Cloud Run service** (existing) | HTTP, Cloud Tasks, Pub/Sub push, Scheduler | 60 min per request | your DB | container, concurrency, min/max instances, VPC | APIs, webhooks, tasks that fit in an hour |
| **Cloud Run Job** | Admin API, Scheduler, Workflows, CLI | 168 h per task (10 min default) | your DB | job execution, task index, retries | long batch, backfills, isolation |
| **Agent Runtime** (formerly Agent Engine) | `:query` / `:streamQuery` via SDK/REST | request-scoped; keep-alive up to 3600 s | managed Sessions + Memory Bank | agent package/container, sessions, IAM, tracing | conversational agents, managed memory, sandbox |
| **GKE** | anything | anything | your DB | cluster | existing Kubernetes platform, special networking |
| **Cloud Functions** | events | minutes | your DB | function | tiny event handlers, not multi-step agents |
| **Vertex AI Batch** | batch job | job | GCS/BigQuery | batch | offline bulk inference, not tool-using agents |

Cloud Run's request timeout is 5 minutes by default and configurable up to 60 minutes; jobs have no
execution-wide timeout, and each task can run up to 168 hours. That is the relevant boundary for a
long investigation.

---

## 3. Agent Runtime, in detail

### 3.1 What it gives you

Gemini Enterprise Agent Platform (the 2026 rebrand of Vertex AI) includes **Agent Runtime**, the
managed runtime formerly called Agent Engine. It provides:

- a managed, autoscaling runtime for agent code (ADK, LangGraph, AG2, LlamaIndex, A2A, custom
  containers);
- **Sessions** for multi-turn conversation state;
- **Memory Bank** for long-term user memories, with generation, retrieval, revisions, and IAM
  conditions;
- **Code Execution** in a managed sandbox;
- **Example Store** and **Evaluation Service** for testing and continuous improvement;
- built-in tracing/logging/monitoring, agent identity, VPC-SC, CMEK, and data residency.

That is a real platform. If we were building a conversational agent with persistent memory and
managed evaluation, it would be the default.

### 3.2 What it costs

The 2026 SKU consolidation prices the platform on three resources:

| SKU | Price |
| --- | --- |
| Agent Platform Compute | **$0.085 / vCPU-hour** |
| Agent Platform Memory | **$0.009 / GiB-hour** |
| Agent Platform Storage | **$0.30 / GiB-month** |

Sessions, Memory Bank, and Code Execution now bill through those three. That is essentially the same
as Cloud Run's compute/memory rates (Cloud Run is about $0.0864/vCPU-hour and $0.009/GiB-hour at
list). **Compute price is not the differentiator.** The difference is what you have to operate and
what the runtime lets you do.

### 3.3 The constraints that matter

- **Runtime contract:** a custom container must listen on `0.0.0.0:8080`, implement
  `/api/reasoning_engine` and optionally `/api/stream_reasoning_engine`, and declare class methods.
  That is another serving contract to satisfy, alongside Cloud Run's `$PORT`.
- **Request-scoped execution:** the platform calls your container per query. Long background work
  needs the keep-alive probe (polls a path every 10 s while idle, up to 3600 s) or an external
  queue. It is not a general-purpose job runner.
- **Deployment methods:** source, Dockerfile, container image, Git/Developer Connect, or SDK. Python
  is the best-supported path; custom containers are supported but you own the contract.
- **Networking:** more constrained than Cloud Run for private egress; Private Service Connect and
  Agent Gateway exist, but the operational surface is different from our current VPC setup.
- **Sessions are for conversations.** A discovery run's state is a run record in Postgres, not a
  chat session. Using Sessions would duplicate our task state and add a retention question for
  user content.
- **Memory Bank is for long-term user facts.** Our taste snapshot is a product artifact with
  provenance and deletion semantics; putting it in a managed memory service would make it harder to
  inspect, version, and delete.

### 3.4 When Agent Runtime becomes the right answer

Adopt it when at least one is true:

1. **Interactive curator.** The user talks to the agent across sessions, and we want managed
   sessions/memory instead of building them.
2. **Managed sandbox.** The agent needs to run code or operate a browser in an isolated environment,
   and we do not want to build that.
3. **Evaluation/example store.** We want the platform's eval and feedback loop, not our own harness.
4. **Enterprise governance.** Agent identity, Agent Gateway, VPC-SC, CMEK, and data residency become
   requirements that are cheaper to inherit than to build.
5. **Multi-framework team.** We have Python agents from other teams and want one runtime.

None of those are true for the first discovery digest.

---

## 4. Cloud Run, in detail

### 4.1 Service vs job

| | Cloud Run service | Cloud Run job |
| --- | --- | --- |
| Shape | listens on `$PORT`, serves requests | runs to completion, exits |
| Trigger | HTTP, Cloud Tasks, Pub/Sub push, Eventarc, Scheduler | Admin API, Scheduler, Workflows, CLI |
| Timeout | 60 min per request (5 min default) | 168 h per task (10 min default) |
| Retries | caller/queue policy | 0–10 per task, default 3 |
| Parallelism | concurrency per instance | up to 10,000 tasks via `CLOUD_RUN_TASK_INDEX` |
| Billing | request-based or instance-based | per task resource time |
| Best for | APIs, webhooks, bounded tasks | long batch, backfills, isolated runs |

A discovery run of 1–10 minutes fits a service request comfortably. A deep dive that reads dozens of
pages and runs multiple model calls might reach 20–30 minutes; still within 60. A research-grade run
that takes hours should be a job, not a longer request.

### 4.2 The existing task framework is the integration point

The repo already has:

- `src/task/task_def.rs` — `Task`/`TaskRun` with entity type/id, owner, task type;
- `src/task/taskmaster.rs` — one run at a time per logical task, lifecycle and status;
- `src/task/taskqueue_cloudtask.rs` — Cloud Tasks backend;
- `src/task/taskruntracker.rs` — persisted run status, attempts, errors;
- `src/task/statuspublisher.rs` / `statuscatchup.rs` — SSE status for the UI;
- `src/logic/spark.rs` — the existing pattern: a task struct, an `exec` function, provider call,
  insert.

A `DiscoveryTask` should look like `SparkTask`:

```rust
pub struct DiscoveryTask {
    pub discovery_run_id: i32,
    pub user_id: i32,
    pub trigger: DiscoveryTrigger, // scheduled | capture_burst | user_request
    pub capture_ids: Vec<i32>,     // optional seed scope
}
```

`exec` loads the run, builds the snapshot, invokes the agent, verifies, writes items, and records
status. It is idempotent on `discovery_run_id`; a retry re-reads the run and resumes or restarts
according to status.

This reuses the queue, retry policy, status streaming, and operator tooling. It also keeps the
discovery feature inside the existing binary and deployment, which is the smallest operational
change.

### 4.3 Scaling and concurrency

Agent work is I/O-bound (model calls, search, fetch), so Cloud Run concurrency can be high — but
each run holds a model context and several HTTP connections. Start conservative:

- concurrency 4–8 per instance for the discovery worker (not the public web service);
- min instances 0 for cost, or 1 if cold starts hurt the schedule;
- max instances capped by provider rate limits, not by CPU;
- a separate Cloud Tasks queue for discovery so a burst cannot starve illumination/identity work;
- per-user and global concurrency caps in the task enqueue path, not just Cloud Run.

If discovery shares the public web service, a burst of runs can degrade the UI. Prefer a separate
Cloud Run service (same image, different entrypoint or route) or a job. The repo already runs
multiple binaries (`src/bin/`), so a dedicated worker is idiomatic.

### 4.4 Timeouts and retries

- Set the request timeout above the expected p99, not the median. A 60-minute ceiling is fine; the
  task's own budget should stop earlier.
- Retries are per task. A retry must not duplicate items: `discovery_items` has a unique key on
  `(run_id, canonical_url)` and the writer is idempotent.
- A provider 429 is retryable with jitter; a verification failure is not (it is a completed run with
  a rejected item). Classify errors in the task, not in the queue.
- A run that exhausts retries is `failed` with a reason; the next scheduled run is a fresh run, not a
  resume of the old one.

### 4.5 Networking and egress

Discovery needs outbound HTTPS to model and search providers. It does not need inbound public
traffic. Options:

- **Direct egress** with a static NAT if providers need an allowlisted IP. Simpler, but the egress IP
  is shared with other services.
- **Serverless VPC connector / Direct VPC egress** if we need private routing or a proxy. Adds
  latency and cost; use only if required.
- **Egress proxy with domain allowlist** for the agent's tools. This is the stronger security
  posture: the agent can only reach the search/fetch/model endpoints we approve, and credentials are
  injected outside the agent. It also gives us a single place to log and rate-limit.

For v1, direct egress with a scoped service account and provider API keys in Secret Manager is
enough. Add the proxy when we add a browser or any untrusted URL fetching at scale.

### 4.6 Identity and secrets

- One service account per workload: `discovery-worker@...`, not the default compute account.
- Roles: Vertex AI user (model calls), Secret Manager accessor (provider keys), Cloud SQL client,
  Cloud Tasks enqueuer (if it enqueues follow-ups), logging/monitoring.
- No user OAuth tokens in the agent. The worker acts as the service, scoped to the user id in the
  task payload; authorization is enforced by the application before enqueue and before write.
- Secrets injected as env vars or mounted files; never in prompts, tool descriptions, or logs.
- If a provider supports workload identity/OIDC, prefer it over a static key.

---

## 5. Recommended topology

```mermaid
flowchart LR
  S[Cloud Scheduler<br/>daily / hourly] --> E[enqueue discovery runs]
  U[user action<br/>"go deeper"] --> E
  C[capture burst] --> E
  E --> Q[Cloud Tasks<br/>discovery queue]
  Q --> W[Cloud Run service<br/>discovery worker]
  W --> M[Vertex Gemini<br/>Hydrogen / Carbon]
  W --> X[Exa / Parallel<br/>search + contents]
  W --> P[(Postgres<br/>runs · candidates · items)]
  W --> T[task_runs / traces]
  P --> F[feed / digest]
  F --> FB[feedback]
  FB --> P
```

For a run class that exceeds the service timeout:

```mermaid
flowchart LR
  Q[Cloud Tasks] --> J[Cloud Run Job<br/>deep dive]
  J --> P[(Postgres)]
  J --> M[models + search]
```

Keep the worker separate from the public web service. Same image, different entrypoint, different
service account, different concurrency and timeout. The public service should never spend its
concurrency budget on a 10-minute model run.

---

## 6. Cost comparison

| Item | Cloud Run service | Cloud Run job | Agent Runtime |
| --- | --- | --- | --- |
| vCPU-hour | ~$0.0864 list | same | $0.085 |
| GiB-hour | ~$0.009 | same | $0.009 |
| Idle | scale to zero; min instances cost | no idle | scale to zero; session storage billed |
| Sessions | your DB | your DB | managed, storage SKU |
| Memory Bank | your DB | your DB | managed, storage/compute SKU |
| Egress | standard | standard | standard + platform constraints |
| Ops | existing | existing + job config | new platform, new contract |

At our scale, the compute line is noise next to model and search costs. The real cost of Agent
Runtime is **operational**: a second deployment surface, a second identity model, a second way to
debug, and a session store we do not need. The real cost of Cloud Run Jobs is **a second execution
shape**; worth it only for the long tail.

---

## 7. Failure modes and safeguards

| Failure | Safeguard |
| --- | --- |
| Runaway agent loop | max turns, max searches, max reads, max dollars, wall-clock deadline |
| Provider outage | bounded retries with jitter; degrade to fewer threads; mark run `partial` |
| Duplicate items on retry | unique `(run_id, canonical_url)`; idempotent writer |
| Stale snapshot | snapshot version stored on run; builder version in the audit |
| Cost spike | per-user/day budget; global daily cap; alert at 50/80/100% |
| Prompt injection | no write tools; fixed verbs; structured output; URL provenance; domain allowlist |
| Data leak in logs | redact prompts/tool outputs in production; log ids and hashes, not content |
| Queue starvation | separate discovery queue; per-user concurrency cap |
| Cold start | min instances 1 for the worker if schedule latency matters; otherwise accept it |

---

## 8. Decision triggers

Revisit the runtime choice when any of these becomes true:

- **Interactive curator**: users talk to the agent, sessions span days, memory must be shared across
  channels → Agent Runtime Sessions/Memory Bank.
- **Sandbox**: the agent needs code execution or browser automation with strong isolation → Agent
  Runtime Code Execution or a dedicated sandbox provider.
- **Long runs**: p99 run time exceeds 45 minutes → Cloud Run Jobs.
- **Private networking**: providers require VPC-SC/PSC or a dedicated egress proxy → re-evaluate
  Cloud Run networking vs Agent Gateway.
- **Multi-framework**: a Python/ADK agent becomes the team standard → Agent Runtime becomes the
  natural host.
- **Eval platform**: we want managed example/evaluation store and feedback → Agent Runtime.

Until then, the boring choice is the right one: **Cloud Run + the existing task framework**.

---

## Sources

- Google Cloud, *Gemini Enterprise Agent Platform — Scale* (Agent Runtime, Sessions, Memory Bank,
  Code Execution, Evaluation). https://docs.cloud.google.com/gemini-enterprise-agent-platform/scale
- Google Cloud, *Deploy an agent on Agent Runtime*.
  https://docs.cloud.google.com/gemini-enterprise-agent-platform/scale/runtime/deploy-an-agent
- Google Cloud, *Agent Runtime contract* (port 8080, `/api/reasoning_engine`, keep-alive probe).
  https://docs.cloud.google.com/gemini-enterprise-agent-platform/scale/runtime/runtime-contract
- Google Cloud, *Gemini Enterprise Agent Platform pricing* (2026 SKU consolidation PDF).
  https://services.google.com/fh/files/emails/b_502770571_gemini_enterprise_agent_platform_pricing.pdf
- Google Cloud, *Cloud Run — configure request timeout*.
  https://docs.cloud.google.com/run/docs/configuring/request-timeout
- Google Cloud, *Cloud Run — set task timeout for jobs*.
  https://docs.cloud.google.com/run/docs/configuring/task-timeout
- Google Cloud, *Cloud Run — jobs retries and checkpoints*.
  https://docs.cloud.google.com/run/docs/jobs-retries
- Google Cloud, *Cloud Run — execute jobs*.
  https://docs.cloud.google.com/run/docs/execute/jobs
- Encore, *Cloud Run Jobs vs Services (2026)*, 2026-11-12.
  https://encore.dev/articles/cloud-run-jobs-vs-services
- Belgavi.AI Lab, *ADK deployment architecture — Cloud Run vs Agent Engine*, 2026.
  https://aicassindra.com/blogs/adk/adk_deployment.html
- Repo: `src/task/`, `src/logic/spark.rs`, `plan/prod-deploy.md`, `plan/topology_and_throughput.md`.

*Research provenance: `web_search` for Agent Runtime vs Cloud Run vs Jobs and Agent Runtime pricing;
primary docs fetched with `read`; the pricing PDF was read directly.*

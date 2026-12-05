# Production deploy

**Status:** shipped and exercised against production — one-off schema reset, first
`jobs execute`, first `--apply --web`, an ingress/queue stop-and-restore, the
knowledge v2 cutover, and a cost-ceiling change. Operating runbook, reset
procedure, and schema audits are included below.

> **Companion doc:** [`plan/prod-ops.md`](prod-ops.md) holds *open proposals* about production
> tooling — what this runbook lacks and why. Nothing there is procedure: a proposal is real only
> once it is written here. Read this doc to release; read that one to decide what to build next.
>
> **Provider operations:** [`plan/prod-vertex-gemini.md`](prod-vertex-gemini.md) covers Vertex/Gemini
> storage and retention, the output-token ceiling, thinking, thought-summary retrieval, and schema
> constraints. Use it when diagnosing production inference.

**Start here (fresh session):** read this doc, then run
`./gcloud/prod-apply.sh --check` to see whether production still matches the repo,
then read `plan/backlog.md` for open work. Verify anything date-specific in the
environment table — it is a snapshot, not a live query. **Updated:** 2026-12-05.

## Scope

This doc owns the production release path for everything that runs on Cloud Run:

- image build and push from the laptop,
- checked-in configuration for the `dreamscroll-webui-api` service and the
  `dreamscroll-db-sync` job,
- schema synchronization before application code that needs it,
- drift detection, verification, and rollback.

Out of scope, deliberately: application behavior, Cloud Tasks queue settings
(`gcloud/cloud_task_queue.md`), CI/trigger automation (researched and not
pursued — `plan/archive/cloud_build_release_deployment.md`), and the semantics
of schema sync itself (`plan/archive/schema-migration-strategy.md`).

## Decision

Two Cloud Run resources, released separately, configured from checked-in
manifests, driven by one script:

1. `gcloud/prod-build-push.sh` — build and push the image tagged with the
   current commit SHA.
2. `gcloud/prod-apply.sh --apply --db` — apply the job manifest at that image and
   execute `dreamscroll_db sync_schema` with `--wait`.
3. `gcloud/prod-apply.sh --apply --web` — apply the service manifest at that
   image, which deploys the new revision.

The two targets are never combined in one invocation, so code cannot ship in the
same command as the schema update. This stays laptop-driven: no Cloud Build
minutes for routine releases, and no pipeline in the critical path.

Operator prerequisites: `gcloud` authenticated as a project owner, `docker` for
the build, `yq` >= 4.18 (mikefarah, for `strenv`) and `jq` for manifest
rendering, canonicalization, and drift comparison. `gcloud` alone cannot compare
manifests structurally.

## Why a Cloud Run Job for the schema sync

| Approach | Verdict |
| --- | --- |
| Cloud Run Job | **Chosen.** Same image, no inbound traffic, execution history, task timeout and retries, logs in Cloud Logging, manual or CI trigger. Google's own execution matrix lists `create/update --execute-now` for "CI/CD deployments, schema migrations". |
| DDL on service startup | Rejected in `plan/archive/schema-migration-strategy.md`: every cold start would be a schema writer. |
| Cloud Build step running the binary | Needs Cloud SQL wiring inside ephemeral builders, cannot be re-run from the console, and pays build minutes per run. |
| Local `cloud-sql-proxy` + `cargo run` | Acceptable for a one-off dry run only; not a repeatable release mechanism. |

## Verified production environment (read-only, re-verified 2026-11-21)

| Fact | Value |
| --- | --- |
| Project / region | `mdrcode` / `us-central1` |
| Service | `dreamscroll-webui-api`, `https://dreamscroll-webui-api-xdrchnynaq-uc.a.run.app` (also `…-783246871160.us-central1.run.app`) |
| Current image | `…/dreamscroll-web@sha256:629eeede99f4bf05b3c4454238f78f07fe93a11b88a4d92287f625e99443f648` (tag `4964144…`), revision `00122-248` (2026-12-05; inference kinds and search-index embedding kind) |
| Custom domain | `dreamscroll.ai` (serves the same service) |
| Cloud Run Jobs | `dreamscroll-db-sync` exists; successful executions `7cnbm` (post-rename), `f42cv` (post-drop), `lk4j5` (schema 43), `6phhs` (`status`), `7dxkp` (`sync_schema --dry-run`), `nqckp` (schema 44), `n74rc` (schema 45 dry run), `hng5m` (schema 45), `g9zxd` (`status`) |
| Cloud SQL | `mdrcode:us-central1:dreamscroll-prod-db4`, PostgreSQL 18, tier `db-f1-micro`, **public IP** (`ipv4Enabled: true`), `GOOGLE_MANAGED_INTERNAL_CA` |
| DB access path | unix socket: `POSTGRES_CONNECTION_PARAMS=host=/cloudsql/mdrcode:us-central1:dreamscroll-prod-db4`, `POSTGRES_HOST_PORT=localhost` |
| DB name / users | `dreamscroll-prod`; `dreamscroll-web` (built-in), `mike.repass@gmail.com` (IAM), `postgres` |
| Password secret | `DREAMSCROLL_PROD_POSTGRES_PASSWORD`, referenced as `:latest` |
| Service identity | Compute Engine default service account (derived at check/apply time from the project, not committed) |
| Service networking | Direct VPC egress `private-ranges-only`, network/subnet `default` |
| Service shape | 32 env vars, 3 secret refs, 1 vCPU / 512 MiB, concurrency 80, port 8080, `timeoutSeconds 300`, startup probe `tcpSocket 8080` with `periodSeconds 240` |
| Max instances | 4, declared by both `run.googleapis.com/maxScale` (service) and `autoscaling.knative.dev/maxScale` (template). Deliberate cost ceiling set 2026-10-27 through the manifest (was 20). |
| Public access | annotation `run.googleapis.com/invoker-iam-disabled: 'true'` (no `allUsers` binding) |
| Schema marker | `dreamscroll_schema_version`; the current binary requires `45`, production is at `45` since 2026-12-05. Schema 45 adds `inference_metas.inference_kind` and backfills task-backed rows, including `search_index_embedding`. |

Because the instance has a public IP and the binary connects over the
`/cloudsql/...` socket, the job needs only `--set-cloudsql-instances`; no VPC
configuration is required ([connect-run](https://docs.cloud.google.com/sql/docs/postgres/connect-run)).
Mirror the service's `--network/--subnet/--vpc-egress` only if a socket connect
actually fails.

## Identity and IAM

No new IAM is needed for the manual flow. The job runs as the Compute Engine
default SA, exactly like the service.

| Principal | Bindings found | Consequence |
| --- | --- | --- |
| `783246871160-compute@developer.gserviceaccount.com` | project `roles/editor`; secret-level `secretmanager.secretAccessor` on `DREAMSCROLL_PROD_POSTGRES_PASSWORD` | `cloudsql.instances.connect`, secret read, and `run.services.*` / `run.jobs.*` are all covered — the same SA already serves production and reads this secret. |
| `783246871160@cloudbuild.gserviceaccount.com` (legacy Cloud Build SA) | project `roles/cloudbuild.builds.builder` only | Builds and pushes images; has **zero** `run.*` permissions, no `iam.serviceAccounts.actAs`, no Cloud SQL or Secret Manager access. A build using this identity could not run `gcloud run deploy`. |
| `user:mike.repass@gmail.com` | project `roles/owner`, `roles/cloudsql.instanceUser` | Operator; the manual flow authenticates as this identity. |

Cloud Build identity correction (2026-10-26): builds in this project run as
`783246871160-compute@developer.gserviceaccount.com`
(`gcloud builds get-default-service-account` agrees), and build
`43c3b3fa-b915-4216-bf06-dc95f4d678d3` (SUCCESS, 2026-10-01) ran the 3-step
build/push/`gcloud run deploy` config. Editor includes
`run.services.create/update`, `run.jobs.*`, and `iam.serviceAccounts.actAs`, so
that deploy step works. The legacy Cloud Build SA is *not* in use; only if
builds were switched to it would `run deploy` need explicit
`roles/run.developer` + `roles/iam.serviceAccountUser` grants.

Note that Editor does **not** include `secretmanager.versions.access`; secret
access comes from the secret-level binding. Any different runtime identity for
the job must receive its own `secretmanager.secretAccessor` binding on that
secret.

## What this repo manages

| Managed here | Managed outside this repo |
| --- | --- |
| Service spec (`prod-dreamscroll-web.yaml`) | Secret values (Secret Manager) |
| Job spec (`prod-dreamscroll-db.yaml`) | IAM bindings and service accounts |
| Which image tag is released | Cloud SQL instance, users, backups |
| When the schema sync runs | Cloud Tasks queues and OIDC identities |
| Drift detection between repo and prod | Artifact Registry repository, Cloud Build triggers |

Consequence: `prod-apply.sh` cannot make prod exist from nothing. It reconciles
an existing service and an existing-or-created job.

## Current state (end of 2026-10-27)

The cutover is done: the checked-in manifests, not the console, are the source of
truth, and `prod-apply.sh` is the only writer. The Cloud Run console is read-only
for configuration. Schema sync runs as the job, never at service startup. The one
remaining manual surface is Cloud Tasks queue settings (see below).

**2026-11-10:** the `dreamscroll-db-sync` job was deployed and executed against
production; `sync_schema` completed and the illuminate backfill was pumped
without incident. No rollback was needed. (The marker did not move: production
was still at `8` on 2026-11-18, so treat that note as a job deployment, not a
schema advance.)

**2026-11-18 — knowledge v2 cutover.** The first release since 2026-10-30, and
the first carrying main's v2 knowledge graph. Preflight found production at
schema marker **8** with the v1 `knowledge_entities` shape — one row per captured
mention, keyed by capture and position. The registry can only add columns, and
the v2 columns are `NOT NULL` with no default, so a populated v1 table cannot
become the v2 one; syncing without a fix fails on `alt_types contains null
values`. Schema 43 is that fix: rename the v1 table aside, then adopt its rows as
`user_observed_entities` (the columns are identical) and drop the source. The
rows are the capture history, so `link` rebuilds 5,125 entities from them; no
re-illumination is needed.

Rehearsal, before touching production: restore a `pg_dump` of prod into a scratch
database and run the release commit's `sync_schema` against it. That is where the
v1-table failure surfaced; after the migration, the copy reached marker 43 with
5,953 observations, and `knowledge link` built 5,125 entities (4,364 provisional,
761 identified by the captures' own platform links).

Release order: on-demand backup; create `knowledge-link` and `identity-resolve`
paused; ingress `internal` and pause all five queues; `--apply --db` (the job at
the new image executes `sync_schema`); `--apply --web`; restore ingress, then
resume queues. Historical illuminations predate observations, so the existing
graph is rebuilt by running `dreamscroll_knowledge link` as a one-off Cloud Run
job in-region (see "Operator one-off job"), not by the online path and not from a
laptop through the proxy.

Verified: execution `lk4j5` logged `Synchronized Postgres schema
schema_version=43`; the marker is `43` and the v1 table is gone; revision
`00113-vdx` (digest `sha256:e3334d35…`) logged `Database schema is compatible`;
`prod-apply.sh` reports `no drift` for both targets; `dreamscroll.ai/` and
`/login` return 200; the five queues are RUNNING at their documented
concurrency. Backup `1795050597065` was SUCCESSFUL before the apply, and the
sync adopted 5,966 observations (the rehearsal copy had 5,953). The rebuild
finished at 5,987 observations all linked, 5,155 entities (4,375 provisional, 780
identified), and zero illuminations awaiting link; the final 2,297 observations
took 79 s in the one-off job, after 3,690 took roughly 40 minutes from the laptop.

The historical identity drain followed: in-region slices at 1.5 s, then 0.8 s pacing (one writer,
queue concurrency temporarily 1). A first pass of 20 slices identified 3,746 entities, but it used
`--newest --limit 1200`, which re-selected the newest 1,200 awaiting entities each time and starved
the older tail; a full-scope sweep (`--limit 5000`, no `--newest`) then identified another 584.
Final: **4,297 of 5,158 identified**, **3,742 Wikidata identities**, **861 provisional** (the
unfindable tail). Queue restored to 2, throwaway job deleted.

**2026-11-20 — illumination annotation release.** Fast-forwarded `main` to commit `33afe05` and
built image `sha256:eddebb98…`. Schema 44 (nullable `inference_metas.raw_output`) was applied by
execution `nqckp` before the web apply, then revision `00119-5zn` took 100% of traffic and logged
`Database schema is compatible`. `prod-apply.sh --check` reports no drift. `dreamscroll.ai/`
returns the unauthenticated redirect and `/login` returns 200. The release adds owner-note-aware
re-illumination and retains failed provider output; it does not rebuild the graph.

**2026-11-21 — entity identity chip release.** Built image `sha256:41ade8c2…` from `main` at
`0a71857` and applied the web target only; schema remains 44. Revision `00120-5mx` took 100% of
traffic, logged `Database schema is compatible`, and the drift check is clean. The page now renders
one chip per identity, labels X identities with the display name first and `@handle`, and links to
X.

**2026-12-05 — inference-kind release.** Built image `sha256:629eeede…` from `main` at `4964144f`;
pre-change backup `1796488444149` was SUCCESSFUL. Schema 45 was dry-run by execution `n74rc`, then
applied by `hng5m`; `status` execution `g9zxd` reports applied=45 required=45. Revision `00122-248`
took 100% of traffic, logged `Database schema is compatible`, and the drift check is clean.
`dreamscroll.ai/` and `/login` return 200. Schema 45 adds `inference_metas.inference_kind` and
backfills task-backed rows, including `search_index_embedding`.

## Configuration as code

| File | Holds |
| --- | --- |
| `gcloud/prod-dreamscroll-web.yaml` | Full Service spec, captured from the live export, minus `image` |
| `gcloud/prod-dreamscroll-db.yaml` | Full Job spec; also the job's bootstrap (`jobs replace` creates it) |
| `gcloud/prod-apply.sh` | Render, `services`/`jobs replace`, execute the sync for `--db`, verify, drift check |
| `gcloud/prod-canonical.jq` | Canonical projection used for drift comparison (shared with the local tests) |
| `gcloud/prod-config.sh` | Shared constants: project, region, Artifact Registry repo, image name, service, job, Cloud SQL instance |
| `gcloud/prod-build-push.sh` | Build for linux/amd64, push, assert the platform, print the digest and release commands |

Rules:

- **Manifests omit `image:`.** `prod-apply.sh` sets
  `.spec.template.spec.containers[0].image` with `yq` (`strenv(IMAGE)`), so the
  committed file cannot be applied directly and the deployed image stays a
  function of the commit being released.
- **Secrets stay references.** Only `valueFrom.secretKeyRef`; a lint fails if a
  secret-named environment variable carries a literal `value:`.
- **Identity is not committed.** Manifests omit `serviceAccountName`; Cloud Run
  defaults it to the project's Compute Engine default service account.
  `prod-apply.sh` derives that address from
  `gcloud compute project-info describe --format='value(defaultServiceAccount)'`
  and asserts both live resources use it, so an out-of-band identity change is
  still reported even though the field is masked in the projection. A manifest
  that pins a service account fails validation.
- **No environment-value templating.** Only the image is injected. A gitignored
  values file was evaluated and rejected (2026-10-27) as machinery not worth its
  cost; environment values are literal in the manifests. The repo stays public,
  `gcloud/` stays in-tree (no submodule, no second repo), and the identifiers it
  publishes — project, region, instance, bucket, queue names, secret names — are
  not credentials. Credential values live only in Secret Manager.
- **`prod-apply.sh` is the only writer.** No arguments means `--check` for both
  targets (read-only). `--apply` takes exactly one target: `--db` replaces the
  job manifest *and* executes `sync_schema` with `--wait`; `--web` replaces the
  service manifest, which deploys that image. There is deliberately no
  `--apply --all`. `--apply` refuses a dirty worktree, checks that the image
  exists in Artifact Registry, waits for readiness, then requires `--check` to
  return empty.
- **Drift is a sorted `path = value` diff.** Both sides are canonicalized, then
  server-managed paths are deleted: `status`, `metadata.{namespace,uid,selfLink,
  resourceVersion,generation,creationTimestamp}`,
  `run.googleapis.com/{urls,ingress-status,operation-id,client-name}`,
  `serving.knative.dev/{creator,lastModifier}`,
  `cloud.googleapis.com/location`, `client.knative.dev/nonce`. Env arrays are
  `sort_by(.name)`, the image is blanked. Key order, indentation, and env
  ordering cannot fake drift, and each diff line names the field.
- **Invariants gate `--apply`**: kind/name, no `image` in the manifest, required
  env names present, the three secret refs intact, runtime SA, Cloud SQL
  annotation, port 8080, startup probe, `invoker-iam-disabled`, traffic 100 %
  latest; for the job, `command`/`args`, `taskCount 1`, `maxRetries 0`,
  `timeoutSeconds 900`.
- **No combined apply by design.** Applying the web manifest also deploys its
  image, so a single command touching both resources could ship code before the
  schema update. Separate invocations make the order explicit: `--db` then
  `--web` on schema-changing releases. If it is ever run in the wrong order, the
  new revision fails the startup marker check and traffic stays on the previous
  revision.

## Image build and push

`gcloud/prod-build-push.sh`, with all identifiers from `gcloud/prod-config.sh`:

- `docker buildx build --platform linux/amd64 --push` — one step, so a failed
  push cannot leave behind a locally built image that looks releasable.
- `--provenance=false` keeps the pushed reference a single image manifest whose
  digest is directly deployable; enabling provenance later yields an index
  digest (Cloud Run accepts either).
- Tags with the full commit SHA, labels `org.opencontainers.image.revision`, and
  never produces `latest`.
- Asserts that the pushed manifest advertises `linux/amd64`; a wrong-architecture
  image deploys fine and then dies with `exec format error`.
- Prints the digest and the exact `prod-apply.sh --image <base>@<digest>`
  commands, so the release pins an immutable reference instead of re-resolving a
  mutable tag later.
- Refuses a dirty worktree (`ALLOW_DIRTY=1` overrides, but such an image cannot
  be released: `prod-apply.sh` refuses dirty trees too).
- `--check` runs the preflight only — tools, buildx, project, worktree — and
  prints the reference it would push.

The destination is **declared**, not discovered: `prod-config.sh` holds project,
region, Artifact Registry repository, image name, service, job, and SQL instance,
and both scripts source it. Previously the build read `artifacts/location` and
`artifacts/repository` from local gcloud config (both unset, so it silently used
defaults) while the release script hard-coded its own copy — a mismatch would
only surface as "image not found" at apply time. Both scripts now also refuse to
run under a project other than `mdrcode`.

`.dockerignore` additionally excludes `gcloud/`, `plan/`, and `issues/`: the
image build never needs them, and keeping ops files out of the build context is
one less route for a future secret to reach a layer.

## Schema sync job configuration

These are the settings `gcloud/prod-dreamscroll-db.yaml` must express. The
manifest is also the bootstrap path: `jobs replace` creates the job on first use,
so there is no separate `jobs create` step and no env file.

Environment (literal, no templating):

```yaml
NO_LOCAL_CONFIG_FILES: "true"
RUST_LOG: info
POSTGRES_HOST_PORT: localhost
POSTGRES_USER: dreamscroll-web
POSTGRES_DB: dreamscroll-prod
POSTGRES_CONNECTION_PARAMS: host=/cloudsql/mdrcode:us-central1:dreamscroll-prod-db4
```

Fallback if the hand-authored YAML shape is rejected by the API: create the job
once with these flags, then export it and commit the export as the manifest.

```bash
gcloud run jobs create dreamscroll-db-sync \
  --region us-central1 \
  --image "$IMAGE" \
  --command /app/dreamscroll_db \
  --args sync_schema \
  --set-cloudsql-instances mdrcode:us-central1:dreamscroll-prod-db4 \
  --set-env-vars NO_LOCAL_CONFIG_FILES=true,RUST_LOG=info,POSTGRES_HOST_PORT=localhost,POSTGRES_USER=dreamscroll-web,POSTGRES_DB=dreamscroll-prod,POSTGRES_CONNECTION_PARAMS=host=/cloudsql/mdrcode:us-central1:dreamscroll-prod-db4 \
  --set-secrets POSTGRES_PASSWORD=DREAMSCROLL_PROD_POSTGRES_PASSWORD:latest \
  --tasks 1 --parallelism 1 --max-retries 0 --task-timeout 15m

gcloud run jobs describe dreamscroll-db-sync --region us-central1 --format export
```

| Setting | Value | Why |
| --- | --- | --- |
| `--command` / `--args` | `/app/dreamscroll_db` `sync_schema` | The image `CMD` is `/app/dreamscroll_web` and there is no `ENTRYPOINT`; the job overrides argv directly. |
| `--set-cloudsql-instances` | full connection name | Mounts `/cloudsql/<conn>`, which `POSTGRES_CONNECTION_PARAMS` expects. |
| `--set-secrets` | `POSTGRES_PASSWORD=DREAMSCROLL_PROD_POSTGRES_PASSWORD:latest` | Same secret and pinning style as the service; never a CLI argument or build substitution. |
| `--tasks` / `--parallelism` | `1` / `1` | One schema writer; the advisory lock would serialize overlap anyway. |
| `--max-retries` | `0` | Default is **3**; silent re-runs hide failures and the operation is already atomic. The script is the retry. |
| `--task-timeout` | `15m` | Default is **10m**, maximum **168h**. A timeout kills the connection, so PostgreSQL rolls the transaction back and releases the advisory lock. |
| service account | default Compute Engine SA | Absent from the manifest; Cloud Run fills it in, and `prod-apply.sh` derives and asserts it. Confirmed on the live job 2026-10-27. |
| execution environment | `gen2` | API default; recorded explicitly so drift comparison is exact. |
| resources | 1 vCPU / 512 MiB | API default; explicit so it can be tuned without inventing a difference. |

## Release sequence

```mermaid
flowchart LR
    B[build + push<br/>immutable commit tag] --> C[prod-apply --check]
    C --> D[prod-apply --apply --db]
    D -->|failure| X[stop: service untouched,<br/>current revision keeps serving]
    D -->|success| W[prod-apply --apply --web]
    W --> V[revision ready; --check clean]
```

### Script contract (`gcloud/prod-apply.sh`)

```
prod-apply.sh                          # --check for both targets (read-only)
prod-apply.sh --check [--web|--db|--all]
prod-apply.sh --apply (--web|--db) [--image REF] [--no-execute]
prod-apply.sh --lint                   # offline: render + invariants, no gcloud
```

Shared preflight for `--apply`: `yq` (>= 4.18, for `strenv`) and `jq` present,
project is `mdrcode`, worktree clean, image reference resolves in Artifact
Registry, committed manifests carry no `image`, no literal secrets, invariants
pass. There is no dirty-tree escape hatch: an image must correspond to a commit.

`--db` (the only path that touches the database):

1. Render `prod-dreamscroll-db.yaml` with the resolved image.
2. Assert job invariants (`command`, `args`, `taskCount`, `maxRetries`,
   `timeoutSeconds`, Cloud SQL annotation, secret ref).
3. `gcloud run jobs replace` — creates the job on first use, configures it after.
   (`jobs replace` has no `--dry-run`.)
4. `gcloud run jobs execute dreamscroll-db-sync --region us-central1 --wait`.
   With `--no-execute` this step is skipped: the job is configured and checked,
   nothing touches the database.
5. Print the execution name plus a `gcloud beta run jobs executions logs read`
   hint (the stable `gcloud run` track has no `executions logs`), then require
   `--check --db` to come back empty.

`--web`:

1. Render `prod-dreamscroll-web.yaml` with the resolved image.
2. Assert service invariants (env names, secret refs, SA, Cloud SQL annotation,
   port, startup probe, `invoker-iam-disabled`, traffic).
3. `gcloud run services replace <file> --dry-run` (validate only), then the real
   `replace`.
4. Poll until the newest revision is `Ready`; assert traffic is 100 % on it.
5. Require `--check --web` to come back empty.

### Verification (2026-10-27)

- `prod-apply.sh --lint` renders both manifests and passes every invariant.
- The canonical projection of `prod-dreamscroll-web.yaml` is byte-identical to
  the projection of the captured live export, which proves the scrub list is
  complete for the current service.
- Mutating one field in a copy of the export (`maxScale` 20 -> 4) yields exactly
  one diff line, naming the field.
- A simulated live job JSON (image, `status`, uid/generation/namespace,
  operation-id, deploy nonce, labels) projects identically to the committed job
  manifest, so the mask list covers the job shape too.
- Negative tests: removed `POSTGRES_PASSWORD`, a literal password value, a
  missing Cloud SQL annotation, and a committed `image:` each fail `--lint` with
  the expected message and exit 2.
- `prod-build-push.sh --check` passes its preflight and refuses a dirty
  worktree; the first real run came from a clean tree.
- Both scripts refuse a `gcloud` project other than `mdrcode` (verified with a
  stubbed `gcloud`).
- First real build and push (2026-10-27, commit `7da7378`): tag
  `…/dreamscroll-web:7da7378be2f8…`, digest `sha256:39d5fd29…`, platform
  `linux/amd64`, revision label set, `User=appuser`,
  `Cmd=["/app/dreamscroll_web"]`. The cached rebuild plus push took ~9s.
  **Not deployed**: the service still runs `sha256:058cd4db…`, and `--check`
  stayed clean afterwards.
- That first push caught a bug in the platform assertion: with
  `--provenance=false` the reference is a plain image manifest, so
  `imagetools inspect` prints no `Platform:` line and the assertion rejected a
  correct push. It now reads the platform from the image config and falls back
  to the rendered output for indexes.

Live, read-only:

- `--check --web` is clean against production. The only difference from the
  captured export was the stale `run.googleapis.com/maxScale` value, which the
  console rewrote to `20`; the manifest was corrected to match.
- The console edit created revision `dreamscroll-webui-api-00105-rtq` (same
  image digest `058cd4db…`, ready, 100 % of traffic) and changed nothing else.
  `--check` still reporting clean confirms the canonicalizer masks the
  server-managed fields a deploy injects: nonce, operation-id,
  creator/lastModifier, client-name, namespace.
- Job creation (2026-10-27) surfaced exactly the API-injected fields the design
  anticipated: `execution-environment: gen2` and `resources.limits` (now captured
  in the manifest) plus client/audit markers (`client-version`, `creator`,
  `lastModifier`, `lastUpdatedTime`, now masked). The job reports the derived
  runtime identity, confirming that omitting `serviceAccountName` defaults to the
  project's compute SA. After both fixes, `--check --db` is clean.
- Identity: `--check --web` derives `783246871160-compute@…` from the project and
  confirms the live service uses it. Stubbing `compute project-info` with a
  different address produces a drift line and exit 1; pinning
  `serviceAccountName` in a manifest fails `--lint` with exit 2.
- Every mode has now run against production (see the reset log below).

Production reset (2026-10-27):

- Backup `1793119914259` (`ON_DEMAND`, SUCCESSFUL) taken before any change.
- Ingress set to `internal` and all three Cloud Tasks queues paused for the
  window; both restored afterwards.
- First sync attempt failed with `column "task_run_id" of relation
  "illuminations" contains null values` — one stale table had not been renamed.
  The transaction rolled back: no partial schema, marker unchanged.
- After the rename the sync ran clean (`dreamscroll-db-sync-7cnbm`, ~0.5 s):
  `Synchronized Postgres schema schema_version=8`.
- Restoring ingress exposed that the deployed image (`058cd4db…`, built before
  the explicit-sync refactor) still ran model sync at startup and died on
  `constraint "idx-task_runs-backfill_task" of relation "task_runs" does not
  exist`. Deploying the current image fixed it: the first real
  `--apply --web` produced revision `00106-mzb` (ready, 100 % traffic,
  `/login` 200, no warnings), and its post-apply `--check` was clean.
- IAM is unchanged after `replace` (only `cloud-tasks-invoker` holds
  `run.invoker`) and `invoker-iam-disabled` survived.
- **Lesson:** a schema reset is not finished until the service runs code that no
  longer syncs at startup. Deploy the new image inside the same window.
- **Follow-up reset (2026-10-27 17:50):** keeping `users`, `captures`,
  `medias`, and `annotations`, the derived tables were dropped and recreated
  from the registry (`dreamscroll-db-sync-f42cv`, `schema_version=8`, ~4 s,
  no drift afterwards). The kept tables therefore still carry whatever columns
  they had; audit them for retired NOT NULL columns before trusting inserts,
  and re-illuminate existing captures with the backfill
  `illuminate-v2-all-captures-2026-10-16`.
- **Second lesson (found 2026-10-27 17:41):** renaming stale tables is not enough
  to make the working set match the entities. Tables that survive keep retired
  columns, and sync never drops or relaxes them. `task_runs.user_id` was still
  `NOT NULL` with no default, so every TaskRun insert failed and captures were
  stored without an illumination task — the enqueue error was swallowed at
  `warn!`. Audit *retired* columns after a reset, not just missing ones.

## Drift policy

- The Cloud Run console is **read-only** for configuration. Deploys happen
  through `prod-apply.sh` only.
- Emergency UI deploys are allowed, but they create drift: re-capture the export
  into the manifest and commit it before the next release, or `--check` will
  report the difference.
- `--check` is expected to be empty before a release and after an apply. Any
  non-empty result is either uncommitted intent (manifest ahead of prod) or
  out-of-band change (prod ahead of manifest); the diff names which.

## Rollback

| Failure | Recovery |
| --- | --- |
| Bad web revision | Re-apply the previous manifest at the previous digest: `git checkout <commit> -- gcloud/prod-dreamscroll-web.yaml && prod-apply.sh --apply --web --image <old-digest>`. Cloud Run creates a new revision from the old spec; no traffic games needed. |
| Bad job configuration | Same, with `--db`. Note this re-executes the sync. |
| Noisy but working revision | Shift traffic back to the previous revision in the console; the manifest then needs re-capturing to match reality. |
| Bad schema change | **No automatic rollback.** `SchemaBuilder::sync` is not reversible. Restore from the pre-change Cloud SQL backup or apply a forward fix. Use expand/contract for anything non-additive. |

Revision caveat after the 2026-10-27 reset: images built before the explicit-sync
refactor (`058cd4db…` and older) still synchronize models at startup, so they
cannot boot against the reset schema — they try to drop
`idx-task_runs-backfill_task` as a constraint and exit. Traffic rollback to
`00105` therefore fails; recovery is forward (a new image) or a database restore
from backup.

## Failure modes and safety nets

| Scenario | Behaviour |
| --- | --- |
| Sync fails mid-DDL | One transaction: `pg_advisory_xact_lock`, pre-sync index drop, model sync, index recreation, marker upsert. Failure rolls everything back; no partial schema. |
| Task killed by timeout or instance maintenance | Connection dies, PostgreSQL aborts the transaction and releases the lock. Re-run is safe. |
| Two executions overlap | The second blocks on the advisory lock; the marker check still guards direction. |
| Old image runs against a newer database | `sync_schema` refuses to downgrade when the marker exceeds the binary's requirement, and exits non-zero. |
| Sync skipped, service deployed anyway | `database::connect` fails the startup marker check, the revision never becomes ready, Cloud Run keeps traffic on the previous revision, and the deploy fails visibly. |
| Sync applied, old revision still serving | Model sync is additive, so the previous revision keeps working while traffic shifts. |
| Non-additive change needed | Use expand/contract; model sync cannot drop tables, columns, or change types. |
| Image missing from Artifact Registry | `prod-apply.sh` refuses before touching either resource. |

The known cost: every `sync_schema` run drops and recreates
`idx-task_runs-backfill_task` (SeaORM 2.0.4 workaround). That is an exclusive
lock on `task_runs` for the duration of the rebuild, which is why the run is
explicit rather than a startup side effect. At `db-f1-micro` scale this is
expected to be sub-second (the 2026-10-27 reset completed in ~4 s end to end,
including pool setup). If it ever grows, measure on a restored backup copy — not
a clone; clone provisioning stalled on 2026-10-27.

## Reset procedure (executed 2026-10-27)

For a one-off schema reset — dropping stale tables so the registry recreates them
in the current shape. Data loss is accepted; keep what matters.

1. Backup and record the ID:
   `gcloud sql backups create --instance=dreamscroll-prod-db4 --description=…`,
   then `gcloud sql backups list --instance=dreamscroll-prod-db4 --limit=3`.
2. Stop traffic and workers (see the runbook): ingress `internal`, pause the three
   queues.
3. Decide what survives. On 2026-10-27 that was `users`, `captures`, `medias`,
   `annotations` (plus `tower_sessions`); everything else is derived and was
   dropped. Kept tables still carry their original columns, so audit them (next
   section) before trusting inserts.
4. Drop the derived tables in Cloud SQL Studio. None of the kept tables has an FK
   into the dropped ones, so `CASCADE` is safe. Include
   `dreamscroll_schema_version` so the sync recreates the marker.
5. Configure the job without executing (`--apply --db --no-execute`), then run it
   (`gcloud run jobs execute dreamscroll-db-sync --region us-central1 --wait`).
   The transaction either recreates everything and writes the marker, or rolls
   back entirely.
6. Verify: sync log says `Synchronized Postgres schema schema_version=8`;
   `--check` is clean; restore ingress and queues (service first).
7. Regenerate derived content: existing captures now have no illumination. Both
   paths go through the REST API and need a cached token (prompted once per
   host+user pair on first use):

   ```bash
   API='cargo run --release --bin dreamscroll_api -- --host dreamscroll.ai --user <operator>'
   # one capture, with the projection and search indexing
   $API illuminate <capture_id> --wait-seconds 180
   # bulk: enqueue up to N candidates, then watch the queue
   $API backfill pump illuminate-v2-all-captures-2026-10-16 --limit 10
   $API backfill status illuminate-v2-all-captures-2026-10-16
   $API backfill failures illuminate-v2-all-captures-2026-10-16
   ```

   The backfill targets **all** captures (including archived and already
   illuminated ones); it is not per-capture. `--force` re-pumps after the latch
   records a dry state (409 otherwise).

Ownership check (the sync needs `CREATE` on schema `public` plus table
ownership; `dreamscroll-web` satisfied both on 2026-10-27):

```sql
SELECT current_user;
SELECT tableowner, count(*) FROM pg_tables WHERE schemaname = 'public' GROUP BY 1;
SELECT version FROM dreamscroll_schema_version;   -- expect 8
```

If ownership is missing, either `ALTER TABLE … OWNER TO "dreamscroll-web"` or
`GRANT <owner_role> TO "dreamscroll-web"`, then re-run the query. Record any
shortcut in `plan/pragmatism.md`.

Do **not** plan a Cloud SQL clone rehearsal: on 2026-10-27 `gcloud sql instances
clone` sat in `PENDING_CREATE` for over 20 minutes (COPY operation, uncancellable)
and had to be deleted. The transactional sync is the safer rehearsal — a failure
rolls back with no partial schema.

## Checking a schema jump

The job answers "would this sync succeed?" without touching data. `sync_schema --dry-run` runs the
whole reconciliation and rolls it back — PostgreSQL DDL is transactional, so the marker write is
undone too:

```bash
./gcloud/prod-apply.sh --apply --db --no-execute --image <release digest>   # job runs the new code
gcloud run jobs execute dreamscroll-db-sync --region us-central1 --args sync_schema,--dry-run --wait
```

Then run the real sync. The same execution also shows what the next sync would do:
`gcloud run jobs execute dreamscroll-db-sync --region us-central1 --args status --wait`.

### When a dump copy is still needed

Data, not DDL: a jump that migrates rows (observations, `link`) is exercised on a **logical copy**,
because the dry run rolls the data back too and proves only that the statements execute.

1. Take the on-demand backup first; the rehearsal does not replace it.
2. `pg_dump` production into a file (read-only; through the Cloud SQL proxy container is enough).
3. Restore the dump into a scratch database — a local Postgres 18 is fastest, since the sync issues
   hundreds of catalog round-trips and the proxy multiplies them by your RTT.
4. Run the **release commit's** `sync_schema` against the copy, then the graph command the release
   needs (`knowledge link`). Iterate on the migration in code, not by hand.
5. Drop the scratch copy.

The 2026-11-18 cutover predated the dry run, which is why it was rehearsed with a dump: the first run
failed on `knowledge_entities.alt_types`, and that is how schema 43 was found. Since 2026-11-18 the
image also ships `dreamscroll_knowledge`, so operator graph commands run in-region (next section).

## Operator one-off job (graph commands)

The image ships `dreamscroll_web`, `dreamscroll_db` and `dreamscroll_knowledge`
(since 2026-11-18), so operator work — `status`, `sync_schema --dry-run`, `link`,
`identity resolve`, `merge`, `proximity scan`, `stats` — can run in-region. The
existing `dreamscroll-db-sync` job already runs `dreamscroll_db`, so the first two
need no new job:

```bash
gcloud run jobs execute dreamscroll-db-sync --region us-central1 --args status --wait
gcloud run jobs execute dreamscroll-db-sync --region us-central1 --args sync_schema,--dry-run --wait
```

Graph commands need the `dreamscroll_knowledge` argv, so they use a throwaway job.
The proxy costs ~56 ms per statement (measured 2026-11-18: 40 trivial statements took
2.9 s), which turns an N+1 operator command into an hour: the same `link` of ~6k
observations took ~1.5 h from the laptop and 79 s of work in-region.

```bash
IMG=<image base>@sha256:<digest>
gcloud run jobs create knowledge-oneshot \
  --image "$IMG" --region us-central1 \
  --command /app/dreamscroll_knowledge --args link \
  --set-cloudsql-instances mdrcode:us-central1:dreamscroll-prod-db4 \
  --set-env-vars NO_LOCAL_CONFIG_FILES=true,RUST_LOG=info,POSTGRES_HOST_PORT=localhost,POSTGRES_USER=dreamscroll-web,POSTGRES_DB=dreamscroll-prod,POSTGRES_CONNECTION_PARAMS=host=/cloudsql/mdrcode:us-central1:dreamscroll-prod-db4 \
  --set-secrets POSTGRES_PASSWORD=DREAMSCROLL_PROD_POSTGRES_PASSWORD:latest \
  --tasks 1 --parallelism 1 --max-retries 0 --task-timeout 15m
gcloud run jobs execute knowledge-oneshot --region us-central1 --wait
gcloud beta run jobs executions logs read <execution> --region us-central1
gcloud run jobs delete knowledge-oneshot --region us-central1 --quiet
```

Rules:

- **One writer at a time.** A second `link` would create entities for observations
  the first is already linking. Stop any laptop run before executing the job.
- These jobs sit outside the manifests — only `dreamscroll-db-sync` is managed by
  `prod-apply.sh`. Create, use, delete; pin the image by digest.
- The command reads only `PostgresConfig`, so the environment is the same five
  `POSTGRES_*` values the schema job uses.

## Schema audits

`sync_schema` is additive: it never drops or relaxes columns. So a table that
survives a reset can keep **retired NOT NULL columns without defaults**, and every
insert that omits them fails (2026-10-27: `task_runs.user_id` broke every
illuminate enqueue while uploads still returned success).

Derive the expected shape from `src/model/*.rs` — `#[sea_orm(table_name = "…")]`
plus each `pub <field>: <Type>` in `struct Model`; `Option<…>` means nullable,
`column_name = "…"` overrides the field name — then diff against
`information_schema.columns`:

- Expected column missing from an existing table → the next sync fails with
  `column "…" of relation "…" contains null values` when it is NOT NULL.
- Column present in the DB but absent from the model → harmless while nullable;
  a blocker when `is_nullable = 'NO'` and `column_default IS NULL`.

```sql
WITH expected(tbl, cols) AS (
  VALUES ('task_runs', ARRAY['id','logical_id', /* … */]::text[]) /* one row per model table */
)
SELECT c.table_name, c.column_name, c.is_nullable, c.column_default
FROM information_schema.columns c
JOIN expected e ON e.tbl = c.table_name
WHERE c.table_schema = 'public' AND NOT (c.column_name = ANY(e.cols))
ORDER BY 1, 2;
```

Flip the join condition to find missing columns instead. `plan/backlog.md` tracks
a `dreamscroll_db` command that performs both without hand-built CTEs.

## Operating runbook

All commands from the repo root. Exit codes: `0` clean/success, `1` drift,
`2` precondition/usage, `3` apply or verification failure.

Routine release (code change):

1. `./gcloud/prod-build-push.sh` — build at HEAD for `linux/amd64`, push, prints
   the digest and the exact apply commands.
2. `./gcloud/prod-apply.sh --check` — the only diff should be the change you are
   releasing.
3. Schema-changing release: predict it first.
   a. `--apply --db --no-execute` — the job gets the release image without syncing.
   b. `gcloud run jobs execute dreamscroll-db-sync --region us-central1 --args sync_schema,--dry-run --wait`
      — the whole reconciliation runs and rolls back.
   c. `gcloud run jobs execute dreamscroll-db-sync --region us-central1 --wait` — the real sync.
   d. `--apply --web`.
4. `./gcloud/prod-apply.sh --apply --web` — dry-run, replace, wait for the new
   revision to be Ready at 100 % traffic, then re-check drift.

Config-only change (no code change): skip the build and pin the deployed digest —
`./gcloud/prod-apply.sh --apply --web --image <base>@sha256:…`. Any change to a
*template* annotation (scaling, VPC, env, probe) still rolls a new revision.

Stop / start the service:

```bash
gcloud run services update dreamscroll-webui-api --region us-central1 --ingress internal
for q in illuminate spark search-index knowledge-link identity-resolve; do
  gcloud tasks queues pause "$q" --location us-central1
done
# ... work ...
gcloud run services update dreamscroll-webui-api --region us-central1 --ingress all
for q in illuminate spark search-index knowledge-link identity-resolve; do
  gcloud tasks queues resume "$q" --location us-central1
done
```

`internal` ingress answers the public URL with 404. **Restore the service before
resuming queues** — on 2026-10-27 we resumed first and every dispatch would have
hit a failing revision (nothing was lost only because the queues were empty).

Verification after any change:

- `./gcloud/prod-apply.sh --check` — empty for both targets.
- `curl -sL -o /dev/null -w '%{http_code}\n' https://dreamscroll.ai/` — 200 after
  the `/login` redirect.
- `gcloud logging read 'resource.type="cloud_run_revision" AND severity>=ERROR' --freshness=10m`
  for the new revision.

Provider health (Wikidata) — two read-only checks, both pull-based:

```bash
# Online resolves: one line per run. `refused=true` means a provider 429 or a spent budget.
gcloud logging read 'resource.type="cloud_run_revision" AND jsonPayload.message="KnowledgeGraph identity identification completed"' \
  --freshness=1h --format='value(timestamp,jsonPayload.considered,jsonPayload.identified,jsonPayload.refused)'
```

```sql
-- Transport outcomes per provider. `found`/`empty` are answers; failed/degraded are provider trouble.
SELECT provider, outcome, count(*), max(fetched_at)
FROM fetch_cache
WHERE fetched_at > now() - interval '1 hour'
GROUP BY 1, 2 ORDER BY 1, 3 DESC;
```

The event vocabulary lives in **`src/telemetry/prod_event_registry.rs`** — treat it as part of this
runbook: renaming a constant there silently stops the metric matching, and changing its fields breaks
a label extractor or an alert condition.

A **429 never appears in the cache** — it is not cached; it latches the run. Since 2026-11-18 it is
also a structured log event: `jsonPayload.event="provider.rate_limited"`, with `provider`, `kind` and
`retry_after_secs` (0 when the provider sent no `Retry-After`). Query it, and build the metric on the
event name rather than on prose:

```bash
gcloud logging read 'resource.type="cloud_run_revision" AND jsonPayload.event="provider.rate_limited"' \
  --freshness=24h --format='value(timestamp,jsonPayload.provider,jsonPayload.kind,jsonPayload.retry_after_secs)'

gcloud logging metrics create provider_rate_limited \
  --description="A provider returned 429" \
  --log-filter='resource.type="cloud_run_revision" AND jsonPayload.event="provider.rate_limited"'
```

The metric carries a **`provider` label** (`EXTRACT(jsonPayload.provider)`), so one metric covers
every provider and an alert is scoped to one of them:

```bash
# logs, Wikidata only
gcloud logging read 'resource.type="cloud_run_revision" AND jsonPayload.event="provider.rate_limited" AND jsonPayload.provider="wikidata"' \
  --freshness=24h --format='value(timestamp,jsonPayload.kind,jsonPayload.retry_after_secs)'

# an alerting condition, Wikidata only
metric.type="logging.googleapis.com/user/provider_rate_limited" AND metric.labels.provider="wikidata"
```

The extractor is `EXTRACT(jsonPayload.provider)`; `provider` is the transport's own id
(`wikidata`, `x_twitter`, …), the same value the `fetch_cache` rows carry. An alerting policy on that
metric is the remaining step; it needs a notification channel. The metric
`provider_rate_limited` exists (created 2026-11-18), so only the policy is missing.
`dreamscroll_knowledge stats` prints the same outcome counts, plus candidates/no-match.

Troubleshooting:

- Revision fails startup with `constraint "idx-task_runs-backfill_task" … does not
  exist`: the image predates the explicit-sync refactor. Deploy current code;
  traffic rollback to such a revision does not recover.
- Uploads succeed but nothing illuminates: look for
  `null value in column … violates not-null constraint` — a retired NOT NULL
  column on a surviving table. Audit (above) and drop/relax it.
- Sync fails with `column "alt_types" of relation "knowledge_entities" contains
  null values`: the database still has the capture-scoped v1 entity table. A
  binary at schema 43 renames it aside and adopts the rows; a binary below 43
  cannot.
- `--check --db` exits 2 with "does not exist yet": the job is not created;
  `--apply --db --no-execute` configures it without touching the database.
- `--apply` refuses with "worktree is dirty": commit first; an image must
  correspond to a commit.

## Cloud Tasks queues

Queues are deliberately outside the manifests and `--check`, so they can drift
silently. Names must match the webhook route suffixes, and all five exist in
production since 2026-11-18: `illuminate`, `spark`, `search-index`,
`knowledge-link`, `identity-resolve`. Every queue has `maxAttempts 3`,
`maxDispatchesPerSecond 2`, burst 10; concurrency differs:

| Queue | Concurrent dispatch | Why |
| --- | --- | --- |
| `illuminate` | 1 | serializes Gemini inference (2026-10-27) |
| `spark`, `search-index` | 5 | the API default |
| `knowledge-link` | 1 | one graph writer at a time; link is DB-bound |
| `identity-resolve` | 2 | two 1 s-paced runs = 120 of Wikidata's 200 req/min, leaving 80 for an operator run. Temporarily 1 during the 2026-11-18 historical drain; restored afterwards. |

`knowledge-link` and `identity-resolve` were created 2026-11-18, before the web
revision that submits to them, and created paused so nothing dispatched against
the old schema. Commands and rationale: `gcloud/cloud_task_queue.md`.

## Deferred

- **Cloud Build release automation.** Now mostly optional: with config as code a
  release is a deliberate local script run, so CI would only remove the laptop
  step. The research, including the IAM this would need
  (`roles/run.admin` or `run.developer`, `roles/iam.serviceAccountUser` on the
  runtime SA, `roles/run.invoker` on the job, and a raised build `timeout`), is
  archived at `plan/archive/cloud_build_release_deployment.md`.
- **Terraform instead of manifests + script.** Revisit if a second environment
  appears or another operator needs to deploy; Terraform would also cover IAM,
  secrets, SQL, and queues, at the cost of a state backend and provider
  upgrades.
- **Dedicated migration service account** with only `cloudsql.client` +
  `secretmanager.secretAccessor`, instead of the broad default SA.
- **Dedicated migration DB role** instead of `dreamscroll-web`, which needs
  ownership of the application objects.
- **Sync automatically before every web release.** Today it is a separate
  `--db` invocation the operator must run; folding it into the web release
  becomes reasonable once sync stops rebuilding the hand-written unique index
  and lock duration is measured.
- **Image provenance/attestation.** `buildx --provenance` is deliberately
  disabled so the released reference stays a single-manifest digest; enable it if
  provenance in Artifact Registry becomes useful, accepting an index digest.
- **`latest` tag / image retention policy.** Not needed while the commit SHA is
  the identity; revisit if Artifact Registry growth becomes an issue.
- **Derive the SQL socket path from `/cloudsql`** instead of duplicating it in
  `POSTGRES_CONNECTION_PARAMS` (deferred 2026-10-27). The socket path is not
  required by Cloud Run — only the attachment annotation is — so a
  `resolve_socket_host(&Path)` helper could read the single attached instance and
  build `host=/cloudsql/<name>` at connect time. Deferred because it is an
  app-code change, and privacy was not a sufficient reason (the instance name
  must stay in the annotation anyway). Revisit as a consistency fix: it would
  make the instance name appear exactly once per manifest.

## Uncertainties — resolved 2026-10-27

All four are answered:

1. **`replace` round-trip**: both `--apply --db` and `--apply --web` left
   `--check` clean afterwards, so the manifests round-trip and the masks cover
   what the API injects on create and update.
2. **DB privileges**: the sync completed against production, so
   `dreamscroll-web` can create and alter the objects it owns.
3. **Clone rehearsal**: not needed. `gcloud sql instances clone` sat at
   `PENDING_CREATE` for over 20 minutes (COPY operation, uncancellable) and was
   deleted; the transactional sync itself was the safer rehearsal.
4. **IAM / public access**: unchanged after `replace`.

Implementation details worth not rediscovering:

- `yq` path joins are display-only: annotation keys contain dots
  (`run.googleapis.com/ingress`), so a projection line is a label, not a
  re-parseable path.
- The canonical filter must run on both `jq` and `jaq` 3.x. `jaq` errors on
  `del(.a.b)` / `.a[]?.b |=` when a parent is missing, and its `delpaths` is not
  tolerant either, so the filter deletes through a guarded `getpath` helper.
- `reduce` needs `(server_paths)`, not `(server_paths[])`: with `[]` the stream
  spreads each path array into its segments and every delete silently misses.
- In `yq`, `a | (x) and (y)` parses badly ("no matches found"); wrap the whole
  conjunction: `a | ((x) and (y))`.
- In `yq`, `==` does not deep-compare arrays; compare elements
  (`command[0] == ...`) plus `length` instead.
- `yq -e` exits 1 for false and >1 for an evaluation error; the invariant helper
  distinguishes the two so a broken expression cannot look like a manifest bug.
- `buildx` with `--provenance=false` pushes a single image manifest, whose
  platform has to be read from the image config (`{{.Image.OS}}/{{.Image.Architecture}}`),
  not from the rendered `inspect` output.

## Open questions

1. Should `--check` distinguish "manifest ahead of prod" (uncommitted intent)
   from "prod ahead of manifest" (out-of-band change)? Today both are one diff.
2. ~~When should the renamed legacy tables be dropped or moved to a `legacy`
   schema?~~ Open, but tracked: `plan/backlog.md` carries "Dispose of the renamed
   legacy tables". They are inert for sync but still occupy `public`.
3. Fold the sync into the web release automatically, or keep the explicit
   `--apply --db` then `--apply --web` step? Deferred until sync stops
   rebuilding the hand-written index.

## Research sources

- [Cloud Run jobs: create jobs](https://docs.cloud.google.com/run/docs/create-jobs)
  — job model, default 10-minute task timeout.
- [Set task timeout for jobs](https://docs.cloud.google.com/run/docs/configuring/task-timeout)
  — 168-hour maximum, per-attempt deadline, maintenance events and connection resets.
- [Set maximum retries for jobs](https://docs.cloud.google.com/run/docs/configuring/max-retries)
  — default 3, range 0–10, per task.
- [Execute jobs](https://docs.cloud.google.com/run/docs/execute/jobs)
  — `--wait`, execution/task model, required roles (`run.invoker`,
  `run.developer`), and the schema-migration/`--execute-now` use case.
- [`gcloud run jobs deploy`](https://docs.cloud.google.com/sdk/gcloud/reference/run/jobs/deploy)
  — `--command`, `--args`, `--set-cloudsql-instances`, `--env-vars-file`,
  `--set-secrets`, `--max-retries`, `--task-timeout`, `--execute-now`/`--wait`.
- [`gcloud run jobs execute`](https://docs.cloud.google.com/sdk/gcloud/reference/run/jobs/execute)
  — `--wait`, `--args`, `--task-timeout`, `--update-env-vars`.
- [`gcloud run services replace`](https://docs.cloud.google.com/sdk/gcloud/reference/run/services/replace)
  and [`gcloud run jobs replace`](https://docs.cloud.google.com/sdk/gcloud/reference/run/jobs/replace)
  — create-or-replace semantics, whole-spec authority, and the `--dry-run`
  validation flag that exists for services but not jobs.
- [Cloud Run YAML reference (v1)](https://docs.cloud.google.com/run/docs/reference/yaml/v1)
  — Service and Job field shapes, including `secretKeyRef` and Cloud SQL annotations.
- [Manage Cloud Run services](https://docs.cloud.google.com/run/docs/managing/services)
  — export/replace workflow used by `prod-apply.sh`.
- [Connect from Cloud Run to Cloud SQL for PostgreSQL](https://docs.cloud.google.com/sql/docs/postgres/connect-run)
  — `/cloudsql` socket for public IP, `roles/cloudsql.client`.
- [Build configuration schema](https://docs.cloud.google.com/build/docs/build-config-file-schema)
  — build and per-step `timeout` semantics (relevant only to automation).
- [yq](https://mikefarah.gitbook.io/yq/) — v4 expression language for rendering,
  canonicalization, and invariant assertions.

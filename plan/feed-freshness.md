# Cross-device freshness: the user watermark

Status: **Implemented 2026-11-21** in the working tree — pending review and commit. The
`UserWatermark` primitive, the `user_watermark` event, and the connect-time comparison are in place.

> **See also:**
> - `plan/archive/sse.md` — the stream this extends: one page, one EventSource, heartbeat,
>   reconnect, task-status catch-up.
> - `plan/archive/db.md` — the DB-clock/watermark ordering rule this reuses.
> - `plan/pragmatism.md` — the ledger this adds to when it ships.

## Problem

The motivating case: a phone left on the feed is a stale view. Captures uploaded from a desktop
never appear until the phone is reloaded by hand; archives made elsewhere do not remove cards. The
stream already exists and already reconnects at the right moments — it just carries nothing about
**user state**. Task-status catch-up answers "what happened to the captures on my page?"; nothing
answers "did the user's visible state change?"

The mechanism is not feed-specific. `UserWatermark` is a user-state fingerprint: any surface that
renders it can compare the token it rendered with the current one and refresh. The feed is simply
the first such surface, and captures are the content the fingerprint covers today."

## What already exists

- Live: a write calls `ServerEventNotifier::publish(&ServerEvent)`, PostgreSQL `NOTIFY` carries the
  envelope to every instance (`sse/notifier.rs`), `spawn_local_fanout` decodes and broadcasts it
  (`sse/listener.rs`), and every open `/events` stream forwards its owner's events.
- Catch-up: `/events?capture_ids=…` replays the latest task status for rendered captures
  (`StatusCatchup`), so a page that reconnects learns what it missed.
- Reconnects: the client closes after 2 min idle, the server ends a stream at 3 min, and the
  browser/JS reconnect on stream end, stale heartbeat, foreground, or activity.

The gap is a second vocabulary word on the same stream, not a second transport.

## Decision: derive the watermark; do not store it

The watermark is computed from the captures table whenever it is read. It is not a column, not a
counter, and not a bucket of state that writers maintain.

Measured on the dev corpus (`dreamscroll_dev1`, 806 captures, 791 for the largest user):

```
Aggregate  (actual time=0.131..0.131 rows=1)  Buffers: shared hit=6
  ->  Seq Scan on captures  Filter: (user_id = 1)  rows=791
Execution Time: 0.185 ms
```

A stored counter would trade that scan for a primary-key read and cost a second write on every
mutation. The trade is not worth it at this scale, and the failure bounds differ:

| token source | when a signal is lost, the client converges at |
| --- | --- |
| derived | the next successful reconnect (≤3 min foregrounded; immediate on foreground or the next live write) |
| stored counter | the next successful **write on that account** — unbounded if the user never writes again |

The stored failure is silent by construction (live publishing and catch-up compare the same stored
value), so a missed bump is invisible to both paths at once. Derivation has nothing to miss.

Revisit ladder, in order — do not jump to a counter:

1. add an index on `captures(user_id, id)` when the aggregate shows up in feed-render p99;
2. fold the aggregate into the feed's own capture query;
3. only then a stored version, bumped by a statement trigger so no writer can forget it.

Sparks are excluded deliberately: they are vestigial and will be replaced by the discovery module.
Adding a term for it later is a SQL edit, not a schema change.

## The watermark

One definition, used by the render, the catch-up, and the publisher:

```sql
SELECT COALESCE(MAX(id), 0) AS max_id,
       COUNT(*) AS total,
       COUNT(*) FILTER (WHERE archived_at IS NOT NULL) AS archived
FROM captures
WHERE user_id = $1
```

Token: `"{max_id}.{total}.{archived}"`, e.g. `810.806.13`. It is a fingerprint, not a checksum:
no hashing, no collision resistance, and deliberately readable in logs (`max_id` grows on a new
capture, `archived` on archive/unarchive, `total` on delete).

**Ordering invariant** (same rule as `plan/archive/db.md`): compute the token **before** reading
cards. A capture committing between the two then leaves the token older than the cards, costing one
extra refresh. The reverse order can claim "current" for a capture that was never rendered.

## Wire

Two sources, one word:

- **live** — a relevant mutation calls `UserWatermark::bump`, which recomputes the token and
  publishes it through the existing notifier;
- **catch-up** — `/events?…&watermark=…` compares the presented token with the current one and
  prepends the frame only when they differ.

```sequence
writer        -> postgres : capture write
writer        -> postgres : watermark query
writer        -> postgres : pg_notify(user_watermark, token)
postgres      -> fanout   : NOTIFY
fanout        -> client   : event: user_watermark {watermark}
client        -> client   : watermark != rendered ? reload #card-feed
```

Event shape, reusing the existing envelope so the listener keeps one gating path:

```json
{"schema_version":4,"event_type":"user_watermark","timestamp":"…","entity_type":"user",
 "entity_id":7,"payload":{"watermark":"810.806.13"}}
```

- frame name `user_watermark`, the same word as `event_type`: one wire spelling per kind, and
  `heartbeat` is the only transport-level label. `CURRENT_SCHEMA_VERSION` stays **4** —
  the gate is equality, so bumping it would make old instances skip *task-status* during a rolling
  deploy, while an unknown `event_type` is already skipped safely.
- `entity_type: "user"` is a small wart (a user-wide event in an entity envelope). Loosening the
  envelope's entity fields to optional costs more than the wart; keep the envelope.
- the payload carries the token so the client's rule is uniform for live and catch-up frames, and
  so a self-upload's own reload dedupes the frame.

## Components

| piece | where | change |
| --- | --- | --- |
| watermark + publisher | new `src/api/user/watermark.rs` | `UserWatermark { db, notifier }`, `current()`, `bump()` |
| producer call sites | `src/api/user/client.rs` | `self.watermark.bump(user_id).await` after the write in `insert_capture`, `import_capture`, `archive_capture`, `unarchive_capture`, `delete_capture` |
| event vocabulary | `src/sse/event.rs` | `ServerEventKind::UserWatermark`, `WatermarkPayload { watermark }`, `ServerEvent` union + `owner_id()` |
| notifier | `src/sse/notifier.rs` | one `publish(&ServerEvent)` method; a new kind extends the union, not the trait |
| listener/fanout | `src/sse/listener.rs` | decode and broadcast `ServerEvent` instead of `TaskStatusUpdate` |
| frames | `src/sse/http.rs` | `HttpStreamItem::Watermark`; `make_sse_stream` takes initial frames `Vec<HttpStreamItem>` and `Receiver<ServerEvent>` |
| catch-up | `src/webui/v2/r_events.rs` | optional `watermark` param; prepend the frame when stale |
| render token | `src/webui/v2/{r_feed,r_archived}.rs`, `partials/feed.html.tera` | hidden `<span id="user-watermark" data-watermark hidden>` first inside `#card-feed` |
| wiring | `src/webui/v2/{web_state,maker}.rs`, `src/bin/dreamscroll_web.rs` | new types; notifier injection into `UserApiClient` |
| client | `web/v2/static/webui-v2.js` | token in the events URL; `user_watermark` handler; equality rule |

`bump` is best effort and idempotent: failures are logged and dropped, two calls publish the same
token, and a forgotten call only costs latency because the derived token still differs at the next
reconnect. Call it **after** the mutation commits, or the token can omit the change it announces.

The watermark is user state; today the feed is the only surface that renders it, so reloading
`#card-feed` is the entire client response.

Client rule, identical for both sources:

```text
frame.watermark != rendered data-watermark  ->  reload #card-feed
```

- reload in place with the existing `reloadFeedFrame()` (preserves search/limit); `location.reload()`
  on `feed_content_mode === "archived"`;
- skip the reload while a `TEXTAREA`/`INPUT` inside `#card-feed` has focus — the inline annotation
  editor lives in feed cards, and the next reconnect retries;
- equality only: tokens are opaque strings, so no ordering comparison. A stale frame can cause one
  redundant reload, never a loop;
- no forced reconnect on foreground: an open stream gets the live frame, a dead one gets catch-up.

## Failure contract

Feed freshness is a hint; the database is authoritative. Every step may fail, and no failure may
leave a state that stops later retries.

| step fails | result |
| --- | --- |
| publish | logged; next reconnect repaints |
| watermark query (render) | the feed render fails normally; HTTP error |
| watermark query (catch-up) | `catchup_or_skip` degradation: live-only stream, next reconnect retries |
| reload skipped (typing guard) | token unchanged; next reconnect repaints |
| reload request | htmx leaves the DOM; token unchanged; next event/reconnect repaints |
| stream dead / tab killed | a fresh page load renders a fresh token |

No retries, no outbox, no durable change log. The only durable state is Postgres and the rendered
token in the DOM.

## Tests

- DB: `current()` changes on insert, archive, unarchive, delete, and not on another user's write;
  unchanged state yields the same token.
- Unit: `decode_server_event` for `user_watermark`; unknown kind still skipped; frame name and
  non-empty data; `owner_id()` routing.
- Unit: catch-up comparison — equal token omits the frame, different/garbage/absent token policy.
- Unit/DB: `bump` publishes the current token with the owner set, and a failing notifier never
  propagates.
- No JS harness (`plan/testing.md`). Smoke: two windows, upload/archive in one, observe the other
  refresh; foreground a backgrounded phone tab after a desktop upload.

## Deliberately not in scope

- **Sparks / discovery module.** The token covers captures only; the new module can add its own term.
- **Annotations.** A note edited on another device changes card text, not membership; it needs a
  different watermark and its own producers.
- **Post-swap task-status catch-up.** After a reload adds an in-flight card, its progress bar waits
  for the next event or reconnect because `capture_ids` is computed at connect. Pre-existing.
- **Live delivery on the CLI/REST-less writers.** Any writer that does not `bump` is caught at the
  next reconnect; that is the design, not a gap.

## As built

- `UserWatermark::current` returns `Watermark { token, at }`; the token is
  `"{max_id}.{total}.{archived}"` and `at` comes from the same query, so a published
  event carries the database clock.
- `bump` is called after successful writes in `UserApiClient::{insert_capture,
  import_capture, archive_capture, unarchive_capture, delete_capture}`. A notification
  failure is logged at debug; the mutation already succeeded.
- The SSE widening is one union (`ServerEvent`) through `notifier`, `listener`, `fanout`,
  and `make_sse_stream`; `make_sse_stream` now takes `initial: Vec<HttpStreamItem>`.
  The notifier has a single `publish(&ServerEvent)`; `sse/notifier.rs::pg_notify_json`
  keeps the routing owner that the HTTP frame strips, and serialization is the only
  kind-specific code in the notification path. It lives with the transport so the
  event vocabulary names no database function.
  `WatermarkUpdate::from_user` avoids colliding with the generic envelope constructor.
- Verification (local instance, `mdr`, 2026-11-21):
  - `/` renders `data-watermark="809.791.13"` and the browser's EventSource URL carries
    `?…&watermark=809.791.13`.
  - `GET /events?watermark=809.791.13` sends no frame; a stale token sends
    `event: user_watermark` with the current token.
  - A `pg_notify` on the real channel reaches both a `curl` stream and the browser:
    an equal token causes zero reloads, a different token causes exactly one
    `#card-feed` swap, and a focused feed textarea suppresses it until blur.
- Not runtime-verified: the five producer call sites themselves (they would need a
  local capture write, which needs owner approval). Two-window smoke: upload or archive
  in one window, watch the other refresh.

### Convention

Wire words are snake_case everywhere: JSON keys and values, query parameters, path
parameters, and SSE frame names. Kebab-case is reserved for what the browser
enforces (HTML attributes, CSS classes) and camelCase for JS identifiers. The frame
name is not a second spelling: `ServerEventKind::as_str()` is the single source for
both `event_type` and the frame, and the enum no longer derives `rename_all`.

Consequence of the change: the shipped `task-status` frame becomes `task_status`
too. A page loaded before that deploy keeps listening for the old name until it
reloads, so its progress hints pause (nothing corrupts; the heartbeat still
flows). One reload fixes it, and that is the whole migration.

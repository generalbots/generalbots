# Attendance API 🟡 BETA

> **The HTTP contract behind the Attendant console.** The route list is generated
> from the router — [API / attendance](./generated/api-attendance.md) — and this
> page documents the bodies, answers and record model.

The code is `botserver/crates/botattendance/`. Its router,
`configure_attendance_routes()` (`botserver/crates/botattendance/src/routes.rs:20-46`),
is mounted by `make_attendant_router()`
(`botserver/src/main_module/routes/feature_routers/make_saas_router.rs:346-370`)
and merged into the API router only under the `attendant` feature
(`botserver/src/main_module/routes/feature_merge_platform/channels.rs:52-58`,
`botserver/Cargo.toml:143`).

A second feature, `attendance`, depends on the same crate
(`botserver/Cargo.toml:166`) but mounts no router: enabling it alone adds the
crate to the build and no route to the server.

## Table of Contents

- [What is mounted](#what-is-mounted)
  - [Declared but not in the shipped build](#declared-but-not-in-the-shipped-build)
- [Authentication and roles](#authentication-and-roles)
- [Response conventions](#response-conventions)
- [The queue record](#the-queue-record)
- [Queue and session routes](#queue-and-session-routes)
  - [What each handler actually does](#what-each-handler-actually-does)
- [WebSocket](#websocket)
- [Webhooks](#webhooks)
- [LLM assist](#llm-assist)
- [What the console calls](#what-the-console-calls)
- [Not present](#not-present)
- [See also](#see-also)

## What is mounted

Fourteen paths, seventeen method-and-path pairs, all in the one router:

| Method | Path | Handler |
|---|---|---|
| GET | `/api/attendance/queue` | `queue_handlers::list_queue` |
| GET | `/api/attendance/attendants` | `queue_handlers::list_attendants` |
| POST | `/api/attendance/assign` | `queue_handlers::assign_conversation` |
| POST | `/api/attendance/assign-by-skill` | `queue_handlers::assign_by_skill` |
| POST | `/api/attendance/claim-next` | `queue_handlers::claim_next_conversation` |
| POST | `/api/attendance/transfer` | `queue_handlers::transfer_conversation` |
| POST | `/api/attendance/resolve` | `queue_handlers::resolve_conversation` |
| GET | `/api/attendance/insights/:session_id` | `queue_handlers::get_insights` |
| GET | `/api/attendance/kanban` | `queue_handlers::get_kanban` |
| POST | `/api/attendance/respond` | `routes::attendant_respond` |
| GET | `/api/attendance/ws` | `routes::attendant_websocket_handler` |
| GET, POST | `/api/attendance/webhooks` | `webhooks::list_webhooks`, `create_webhook` |
| GET, PUT, DELETE | `/api/attendance/webhooks/:id` | `webhooks::get_webhook`, `update_webhook`, `delete_webhook` |
| POST | `/api/attendance/webhooks/:id/test` | `webhooks::test_webhook` |

> **The generated page over-reports verbs.** `scripts/gen_api_reference.py`
> reads every verb in the 400 characters after a `.route(` call
> (`scripts/gen_api_reference.py:113-116`) and does not evaluate `#[cfg]`, so
> verbs are lent between adjacent registrations: `GET`, `PUT` and `DELETE`
> appear under paths that register none (for example `DELETE /api/attendance/ws`).
> The table above is authoritative.

### Declared and mounted

The six legacy `llm-assist` paths (seven with the write verb) sit behind the
crate's `llm` feature, which is the crate's default
(`botserver/crates/botattendance/Cargo.toml:39-40`) and which `botserver`'s
`attendance` feature names explicitly (`botserver/Cargo.toml:172`); `attendant`
implies `attendance` (`:149`), the default profile pulls `all-apps` (`:17`,
`:281`), and `allbutooxmlsdk` lists `attendant` and `attendance` (`:292-303`).
The default build therefore mounts them; `attendance_route_contract_tests.rs`
fails when a build drops them (#3287).

Two other surfaces in the crate are not reachable:

| Surface | State |
|---|---|
| SLA policies and breach monitor | `attendance_sla_policies`/`attendance_sla_events` are read by `sla.rs:28-104`, but `start_sla_breach_monitor` is called nowhere and no route serves the tables |
| Attendance/payroll services in `botpeople` | `botserver/crates/botpeople/src/attendance.rs:1-100` keeps an in-memory `HashMap` with no router; it is not this API and not the HR API |

## Authentication and roles

No `/api/attendance/**` path appears in `platform_public_routes()`
(`botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs:21`), so
the auth middleware requires a session. RBAC then admits `GET`, `POST` and `PUT`
for **any** authenticated caller
(`botserver/crates/botsecurity-auth/src/rbac_middleware/routes_admin.rs:128-137`);
the middleware's default is deny, and no `DELETE` rule is registered, so a
`DELETE` on this family is denied.

The tenant model is weak: the queue, insights and Kanban handlers read
`user_sessions` **without any branch filter**
(`queue_handlers/list_queue.rs:12-16`, `resolve_conversation.rs:60-72`), so every
authenticated tenant sees every session in the database. Webhook rows are the
exception — list and create resolve one branch from the default bot
(`webhooks.rs:135-141`), while the by-id routes filter on nothing but the UUID
(`webhooks.rs:201-269`).

## Response conventions

| Situation | Answer |
|---|---|
| Read or create a record | The resource JSON itself, no envelope |
| List | A bare array |
| Pagination | None on any route; `list_queue` hard-codes 50 and `insights` reads the last ten messages |
| Successful delete | `204 No Content` (`webhooks.rs:259-269`) |
| Validation failure | `400`, `404` or `500` with the localized envelope below |
| Missing query/body field | Axum's own `422` rejection (`Json`/`Query` extractors) |

Errors are `{code, message, error}` where `error` repeats `message` for legacy
clients and the database cause is logged, never returned
(`botserver/crates/botattendance/src/errors.rs:13-33`). Codes used by this family:
`error-attendance-session-id-invalid`, `error-attendance-session-not-found`,
`error-attendance-attendant-id-required`, `error-attendance-webhook-not-found`,
`error-db-unavailable`, `error-http-400`, `error-http-500`.

## The queue record

`QueueItem` (`botserver/crates/botattendance/src/queue_types.rs:4-19`) is built
per request, not stored:

| Field | Type | Source |
|---|---|---|
| `session_id`, `user_id`, `bot_id` | UUID | `user_sessions` row; `user_id` falls back to the nil UUID when the text column does not parse |
| `channel` | string | `context_data.channel`, else `web` |
| `user_name`, `user_email` | string, string or null | `users` row; a missing user becomes `user_<id>` / `<id>@unknown.local` |
| `last_message` | string | the session `title` column |
| `last_message_time` | string | `updated_at` as RFC 3339 |
| `waiting_time_seconds` | integer | now minus `updated_at` |
| `priority` | integer | `2` when the wait exceeds 300 seconds, otherwise `1` |
| `status` | enum | always `waiting` — the list never derives it |
| `assigned_to`, `assigned_to_name` | UUID or null, string or null | always null in the list |

One row, as `GET /api/attendance/queue` returns it:

```json
{
  "session_id": "0b7c1d2e-3f40-4a5b-8c9d-0e1f2a3b4c5d",
  "user_id": "6a5b4c3d-2e1f-4a0b-9c8d-7e6f5a4b3c2d",
  "bot_id": "11111111-2222-4333-8444-555555555555",
  "channel": "web",
  "user_name": "Ana Costa",
  "user_email": "ana@example.com",
  "last_message": "Order 1234 refund",
  "last_message_time": "2026-12-03T09:58:00Z",
  "waiting_time_seconds": 420,
  "priority": 2,
  "status": "waiting",
  "assigned_to": null,
  "assigned_to_name": null
}
```

`attendants` answers `AttendantStats[]` instead
(`queue_types.rs:31-41`): `attendant_id`, `attendant_name`, `channel`,
`preferences`, `active_conversations`, `total_handled_today`,
`avg_response_time_seconds`, `status`. The last four are literals: `0`, `0`,
`0` and `online` (`queue_handlers/list_queue.rs:96-105`).

## Queue and session routes

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | `/api/attendance/queue` | none used | `QueueItem[]`, at most 50, newest session first |
| GET | `/api/attendance/attendants` | `bot_id` (optional UUID) | `AttendantStats[]`, or `[]` when transfer is disabled |
| POST | `/api/attendance/assign` | `{session_id, attendant_id}` | `{success, session_id, attendant_id, assigned_at}` |
| POST | `/api/attendance/assign-by-skill` | `{session_id, required_skills[], channel?}` | `{success, session_id, assigned_to, assigned_to_name, assignment_type, assigned_at}` or `{success, session_id, message, assignment_type}` |
| POST | `/api/attendance/claim-next` | `{attendant_id}` | `{status: "claimed", session_id, attendant_id, queue_position, waiting_time_seconds, assigned_at}`; `200 {status: "empty"}`; `403` not joined; `409` lost the race; `503` database unavailable |
| POST | `/api/attendance/transfer` | `{session_id, from_attendant_id, to_attendant_id, reason?}` | `{success, session_id, from_attendant, to_attendant, transferred_at}` |
| POST | `/api/attendance/resolve` | `{session_id}` (free-form JSON) | `{success, session_id, resolved_at}` |
| POST | `/api/attendance/respond` | `{session_id, message, attendant_id}` | `{success, message}` or `{success, message, error}` |
| GET | `/api/attendance/insights/:session_id` | path UUID | the insights object below |
| GET | `/api/attendance/kanban` | `bot_id` (optional UUID), `channel` (optional string) | `{columns: KanbanColumn[]}` |

### What each handler actually does

`queue` deserializes `QueueFilters` (`queue_types.rs:80-85`) and then ignores
every field: `channel`, `status` and `assigned_to` change nothing, and the
session query has no `WHERE` clause beyond the 50-row limit
(`queue_handlers/list_queue.rs:3-63`).

`attendants` resolves `bot_id`, and when it is absent takes the first active bot
row. It then answers with the roster, or `[]` when `attendant.csv` lists nobody;
the retired `config.csv` `crm-enabled` gate is gone with the file (#3240)
(`queue_handlers/list_queue.rs:64-105`, `queue_csv.rs:6-45`). Names come from
`work/{bot_id}.gbai/attendant.csv`, whose first row is skipped and whose columns
are `id,name,channel,preferences,department,aliases,phone,email,teams,google`
(`queue_csv.rs:6-45`) — at least four must be present or the row is dropped.

`assign` merges `assigned_to`, `assigned_at` and `status: "assigned"` into
`context_data` and emits `session.assigned` (`queue_handlers/list_queue.rs:110-157`).
A session id that does not exist is a `500`, not a `404`.

`claim-next` is the atomic form of `assign` with no session id: it picks the head
of the queue in one transaction, ordered like the console (higher
`transfer_priority` first, then the oldest `transfer_requested_at`), locks the
waiting rows, and writes only assignment fields. `transfer_requested_at`,
`transfer_priority` and `priority` are preserved, so the customer keeps the
position and wait time already shown. Two attendants calling it at the same time
receive different conversations; the loser of a one-row race gets the explicit
`empty` state instead of a duplicate assignment
(`queue_handlers/claim_next.rs:121-307`).

`assign-by-skill` reads a **different, absolute** path,
`/opt/gbo/data/{bot_id}/attendants.csv` (`queue_handlers/list_queue.rs:177`),
not the `attendant.csv` the console uses. It scores each row by counting the
required skills that occur as substrings of `preferences` (ten points each, one
point for a `general` or empty preference) and assigns the best row, tagging the
session `assignment_reason: "skill_based"`
(`queue_handlers/list_queue.rs:158-257`).

`transfer` requires `from_attendant_id` in the body but never verifies it against
the current assignment; it writes `to_attendant_id` as `assigned_to`, stores the
reason and emits `session.transferred` (`queue_handlers/list_queue.rs:258-310`).

`resolve` takes an untyped JSON body, so a missing or malformed `session_id`
becomes the nil UUID and the request fails with a `500`
(`queue_handlers/resolve_conversation.rs:3-47`). It sets `status: "resolved"`,
`resolved_at` and `resolved: true`, and emits `session.resolved`.

`respond` persists the text as a `message_history` row with `role = 2`
(`routes.rs:63-194`) and then calls the optional delivery hooks. The mounted
router passes `send_bot_response: None` and `broadcast_notification: None`
(`make_saas_router.rs:365-366`), so in the shipped server an attendant reply is
**stored and never delivered** to the customer.

`insights` is keyword analysis, not a model call: the last ten messages are
decrypted, and a user message containing `urgent`, `problem` or `issue` yields
`negative`, one containing `thanks` or `great` yields `positive`, anything else
`neutral`. It answers `session_id`, `sentiment`, `message_count`,
`suggested_reply`, `key_topics` (always `["support", "technical"]`), `priority`
(`high` for negative, else `normal`) and `language` (always `en`)
(`queue_handlers/resolve_conversation.rs:48-116`).

`kanban` filters the bot's sessions with `context_data.contains({"status": ""})`
(`resolve_conversation.rs:134`) — only rows whose status is the *empty string*
pass — then buckets them into five fixed columns: `new`, `waiting`, `active`,
`pending_customer`, `resolved`. A session with status `assigned` lands in
`waiting`; `closed` and `abandoned` land in `resolved`
(`resolve_conversation.rs:170-185`).

## WebSocket

`GET /api/attendance/ws?attendant_id=<id>` (`routes.rs:196-210`). The auth
middleware authenticates the upgrade; the handler itself reads only
`attendant_id` and answers `400` without it. After the upgrade it sends one
`{"type":"connected", ...}` frame, one `{"type":"keepalive", ...}` frame, and
then returns, closing the socket (`routes.rs:212-256`). There is no broadcast of
queue changes, so the console receives no live updates.

## Webhooks

`GET /api/attendance/webhooks` and `POST` (`webhooks.rs:154-199`),
`GET`/`PUT`/`DELETE /api/attendance/webhooks/:id` (`webhooks.rs:201-269`), and
`POST /api/attendance/webhooks/:id/test` (`webhooks.rs:271-322`).

A row is `AttendanceWebhook`: `id`, `org_id`, `branch_id`, `webhook_url`,
`events` (string array or null), `is_active`, `secret_key`, `created_at`,
`updated_at` (`webhooks.rs:15-27`). Create takes `{webhook_url, events[],
secret_key?}`, defaults `is_active` to `true`, and returns the row — **including
`secret_key`**. Update takes `{webhook_url?, events?, is_active?, secret_key?}`
and returns the row.

Both create and update validate the URL with
`validate_url_ssrf_strict` and answer `400` for loopback, link-local, private or
non-HTTP targets (`webhooks.rs:176-178`, `224-228`). The same check runs again at
dispatch time (`webhooks.rs:94`), because DNS can change after storage.

`DELETE` answers `204`. The by-id routes are not branch-scoped, so any
authenticated caller holding a UUID can read, retarget or delete another
tenant's webhook.

Dispatch happens inside `emit_webhook_event` (`webhooks.rs:68-133`), which
resolves the branch from the bot row, loads that branch's active webhooks, keeps
the ones whose `events` array contains the event name, and POSTs
`{event, timestamp, bot_id, data}` with a five-second timeout. When a
`secret_key` is set the request carries `X-Webhook-Signature`: the hex HMAC-SHA256
of the exact body (`webhooks.rs:52-66`).

Events actually emitted today:

| Event | Emitted by |
|---|---|
| `session.assigned` | `POST /assign` (`list_queue.rs:136`) |
| `session.transferred` | `POST /transfer` (`list_queue.rs:287`) |
| `session.resolved` | `POST /resolve` (`resolve_conversation.rs:27`) |
| `test` | `POST /webhooks/:id/test` (`webhooks.rs:286-289`) |
| `sla.breached` | `sla.rs:86-95`, only if the monitor ran — it never starts |

Event names use dots, so there is no `session_queued` and no underscore
spelling, and `POST /respond` emits nothing. `test` returns
`{success, status_code, response_bytes, response}` where `response` is a fixed
redaction string — the remote body is never echoed (`webhooks.rs:304-321`). The
test payload's `bot_id` field is filled with `branch_id`, a mismatch worth
knowing when writing a receiver (`webhooks.rs:287`).

## LLM assist

Six legacy paths — seven method-and-path pairs with the write verb — serve the
Attendant console's assist panel and the Settings → Agent editor. They are
mounted under both prefixes (`/api/attendance/llm/*`, which the console calls,
and `/api/attendance/llm-assist/*`, the crate's own spelling):

| Method | Path | Body | Answer |
|---|---|---|---|
| POST | `/api/attendance/llm-assist/tips` | `{session_id, customer_message, history[]?}` | `{success, tips[], error?}` |
| POST | `/api/attendance/llm-assist/polish` | `{session_id, message, tone?}` | `{success, original, polished, changes[], error?}` |
| POST | `/api/attendance/llm-assist/replies` | `{session_id, history[]?}` | `{success, replies[], error?}` |
| GET | `/api/attendance/llm-assist/summary/:session_id` | path UUID | `{success, summary, error?}` |
| POST | `/api/attendance/llm-assist/sentiment` | `{session_id, message, history[]?}` | `{success, sentiment, error?}` |
| GET | `/api/attendance/llm-assist/config/:bot_id` | path UUID | five booleans plus `any_enabled` |
| PUT | `/api/attendance/llm-assist/config/:bot_id` | `{tips_enabled?, polish_enabled?, smart_replies_enabled?, auto_summary_enabled?, sentiment_enabled?}` | the same five booleans |

The smart-replies path keeps each prefix's own spelling: `smart-replies` under
`/llm/` and `replies` under `/llm-assist/` (`routes.rs:83-99`).

The request and response shapes are
`botserver/crates/botattendance/src/llm_assist_types.rs:25-166`; `tone` defaults
to `professional`; `history` entries are `{role, content, timestamp?}`. Each
feature is switched by one `bot_configuration` row — `attendant-llm-tips`,
`attendant-polish-message`, `attendant-smart-replies`,
`attendant-auto-summary`, `attendant-sentiment-analysis` (the field table in
`llm_assist_config.rs:27-40`, read by `LlmAssistConfig::from_lookup`,
`:138-147`) — and a disabled feature answers `200` with an empty payload and an
explanatory `error` string.

`PUT` is what Settings → Agent writes: one switch per request, each saved as
soon as it changes. A non-boolean or unknown field answers
`422 {"error", "field"}`; the bot reference is resolved server-side and the row
is written under that bot's own branch (`llm_assist_write.rs`,
`llm_assist_config.rs::save_switches`).

The callbacks the router needs are wired to the running server in
`make_attendant_router.rs:61-94`: `llm_generate` calls the deployment's
provider, `process_content` uses the chat handler and `config_get` reads the
bot's own Vault path.

The console calls `/api/attendance/llm/tips`, `/llm/polish`,
`/llm/smart-replies`, `/llm/sentiment`, `/llm/summary/:id` and
`/llm/config/:id` (`botui/ui/suite/attendant/attendant-transfer.js:169,181,198,248,311,389`);
both prefixes are registered over the same handlers (`routes.rs:33-99`).

## What the console calls

The Attendant app (`botui/ui/suite/attendant/index.html`) uses the API directly
with `fetch`, not through HTMX fragments:

| Call | Site | Works |
|---|---|---|
| `GET /api/attendance/attendants` | `attendant-events/01_init_queue.js:14` | yes |
| `GET /api/attendance/queue` | `attendant-events/01_init_queue.js:90` | yes |
| `POST /api/attendance/assign` | `attendant-events/02_chat_transfer.js:152` | yes |
| `POST /api/attendance/respond` | `attendant-events/02_chat_transfer.js:99` | yes (stored, not delivered) |
| `POST /api/attendance/transfer` | `attendant-transfer.js:51` | yes |
| `POST /api/attendance/resolve/{id}` | `attendant-transfer.js:88` | **no** — the route is `POST /resolve` with a body, so this is a `404` |
| `PUT /api/attendance/attendants/{id}/status` | `attendant-transfer.js:141` | **no** — no such route |
| `/api/attendance/llm/*` | `attendant-transfer.js:169-389` | yes — both prefixes are mounted |

The crate has no `/api/ui/attendance/**` fragments and this page therefore
documents none.

## Not present

| Claim | Reality |
|---|---|
| Queue filters `status`, `priority`, `channel`, `limit` | `channel`, `status` and `assigned_to` are parsed and ignored; the limit is fixed at 50 |
| `{queue[], total_waiting, average_wait_seconds}` | A bare `QueueItem[]`; no totals are computed |
| Attendant `skills[]`, `max_sessions`, `satisfaction_score`, `average_resolution_time_seconds` | The row carries `preferences` and three counters that are always zero |
| `POST /assign-by-skill {skills[]}` | The field is `required_skills` |
| `POST /transfer` without `from_attendant_id` | Required body field (`422` when absent) |
| `POST /resolve {resolution, satisfaction_rating, tags}` | Only `session_id` is read; there is no rating or tag column |
| `POST /respond` delivering the message | Delivery hooks are `None` in the mounted router |
| WebSocket events `session_queued`, `session_assigned`, `queue_stats` | Two fixed frames, then the socket closes |
| `webhooks[].name`, `.url`, `.headers`, `.total_deliveries` | The row has `webhook_url`, `events`, `is_active`, `secret_key`; no name, headers or counters |
| `PUT/DELETE` answering `{deleted: true}` or an updated-at stub | `DELETE` is `204`; `PUT` returns the whole row |
| `/api/attendance/insights/:id` returning an emotional timeline, urgency score or action list | One sentiment word, one canned reply, constant topics and language |
| SLA endpoints, compliance percentages, breach counters | No routes; the monitor is never started |
| `/api/attendance/llm-assist/*` in the shipped build | Mounted; the crate's `llm` feature is on by default and `botserver`'s `attendance` feature names it |

## See also

- [API / attendance](./generated/api-attendance.md) — generated route inventory
- [Attendance Queue](../06-channels/attendance-queue.md) — the queue model and CRM automations
- [Attendant Console API](./attendant-api.md) — agent management routes
- [Conversations API](./conversations-api.md) — chat and message storage

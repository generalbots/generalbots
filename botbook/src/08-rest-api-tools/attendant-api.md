# Attendant Console API 🟡 BETA

> **The HTTP contract behind the Attendant Console.** The route list is generated
> from the router — [API / attendant](./generated/api-attendant.md) — and the
> HTML fragment family from [API / ui](./generated/api-ui.md). This page
> documents the feature gate, the records, the request bodies and the answers.

The code is `botserver/crates/botattendant/`, re-exported as `crate::attendant`
(`botserver/src/attendant/mod.rs:1`) and mounted by
`botserver/src/main_module/server/server_layers.rs:296-316` under the `attendant`
feature (`botserver/Cargo.toml:143`), which `allbutooxmlsdk` includes
(`botserver/Cargo.toml:294`). The router itself is
`botserver/crates/botattendant/src/routes.rs:11-36`; the HTMX fragments are
`botserver/crates/botattendant/src/ui/mod.rs:113-125`.

> **The generated page over-reports methods.** `scripts/gen_api_reference.py`
> reads the verbs in the 400 characters after each `.route(` call
> (`scripts/gen_api_reference.py:113-116`), so a sibling route lends its verb to
> the path above it. `GET /api/attendant/agents/:id/status` and
> `POST /api/attendant/sessions/:id/rate`, for example, are not mounted. The
> tables below are authoritative.

## Table of Contents

- [Two crates share the word "attendant"](#two-crates-share-the-word-attendant)
- [Authentication, scope and the RBAC gap](#authentication-scope-and-the-rbac-gap)
- [Answers and errors](#answers-and-errors)
- [Queues](#queues)
- [Sessions](#sessions)
  - [Attachments](#attachments)
- [Agents](#agents)
- [Canned replies, tags and wrap-up codes](#canned-replies-tags-and-wrap-up-codes)
- [Statistics](#statistics)
- [HTMX fragments](#htmx-fragments)
- [AI and queue behaviour this prefix does not have](#ai-and-queue-behaviour-this-prefix-does-not-have)
- [Not present](#not-present)
- [Defects worth knowing](#defects-worth-knowing)
- [See also](#see-also)

## Two crates share the word "attendant"

The book has two differently spelled crates and they are not two views of one
service:

| Crate | Prefix | Backing store | What it does |
|---|---|---|---|
| `botattendant` (this page) | `/api/attendant/**` | `attendant_*` tables | a standalone contact-centre record store: queues, sessions, agent status, canned replies |
| `botattendance` | `/api/attendance/**` | `user_sessions`, `message_history` | the live queue of real chat sessions plus the LLM assist routes |

The suite console is built on the second one: the queue, the transfer dialog and
the reply composer call `/api/attendance/queue`, `/api/attendance/assign`,
`/api/attendance/respond`, `/api/attendance/transfer` and the LLM assist family
(`botui/ui/suite/attendant/attendant-events/01_init_queue.js:14,90`,
`02_chat_transfer.js:99,152`, `attendant-transfer.js:51,88,169,181,198,248,311,389`).
It touches **this** prefix in exactly two places, both reads:
`/api/attendant/sessions/{id}` for the thread
(`attendant-events/01_init_queue.js:260`, `attendant-emoji.js:133`,
`attendant-websocket.js:270`).

> **Consequence:** a row created through `/api/attendant/sessions` is not a chat
> conversation. Nothing in the chat pipeline, the WebSocket handler or
> `botattendance` reads `attendant_sessions`; a message posted to
> `/api/attendant/sessions/:id/messages` is inserted in
> `attendant_session_messages` and reaches no customer. Route live customer work
> through `/api/attendance/*` ([Attendance API](./attendance-api.md)) and use
> this prefix only for the console's own bookkeeping.

## Authentication, scope and the RBAC gap

| Prefix | Methods declared | Roles |
|---|---|---|
| `/api/attendant/**` | GET, POST | `Admin`, `SuperAdmin`, `Moderator` |
| `/api/ui/attendant/**` | GET | `Admin`, `SuperAdmin`, `Moderator` |

(`botserver/crates/botsecurity-auth/src/rbac_middleware/routes_admin.rs:102-108`.)

> **PUT and DELETE never reach the handler.** The RBAC configuration defaults to
> deny (`rbac_middleware/types.rs:76`) and the fallback denies an unmatched route
> (`rbac_middleware/manager.rs:121-137`). No PUT or DELETE rule exists for this
> prefix, so `PUT /api/attendant/sessions/:id/assign`, `/transfer`, `/end`,
> `/rate`, `DELETE /api/attendant/queues/:id` and
> `DELETE /api/attendant/queues/:queue_id/agents/:agent_id` answer **403 to
> every caller, administrators included**. The handlers below are correct but
> unreachable in a normally configured server; only the `no_security` profile
> (which sets `allow_all`) exercises them. See the defect table at the end.

Scope has the same shape as `/api/people` and `/api/products`: the mount passes
`get_default_bot = Uuid::nil()`
(`server_layers.rs:302,311`), so every handler filters
`branch_id = Some(nil)` and every insert writes `branch_id = nil`. `org_and_bot`
then looks up `bots` by that nil branch and falls back to
`(Uuid::nil(), Uuid::nil())` (`handlers/mod.rs:18-27`). There is **no per-bot
partition** in this mount: every bot of every org shares one set of queues,
sessions and canned replies.

Handlers perform no ownership check of their own. `get_queue`, `get_session`,
`rate_session`, `send_message` and `download_attachment` load by primary key and
never join `branch_id`, so any caller holding the role can read or mutate a row
from another branch if it has the UUID.

## Answers and errors

There is no envelope. Every successful answer is the bare row, the bare
`Vec<row>`, or the composed struct named in the section below; a delete answers
**204 No Content** with no body. Handlers return
`Result<Json<T>, (StatusCode, String)>`, so a failure is a **plain-text body**
with the handler's own message (`handlers/queues.rs:45,76` and siblings). The
only JSON errors come from the RBAC middleware before the handler runs
(`rbac_middleware/middleware.rs:73-103`).

## Queues

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/attendant/queues` | — | `Vec<AttendantQueue>`, active only, `priority DESC` |
| POST | `/api/attendant/queues` | `CreateQueueRequest` | the inserted `AttendantQueue` |
| GET | `/api/attendant/queues/:id` | — | `QueueWithStats` |
| DELETE | `/api/attendant/queues/:id` | — | 204 (denied by RBAC, see above) |
| POST | `/api/attendant/queues/:id/agents` | `AddQueueAgentRequest` | the inserted `QueueAgent` |
| DELETE | `/api/attendant/queues/:queue_id/agents/:agent_id` | — | 204 (denied by RBAC) |

`CreateQueueRequest` (`models.rs:198-205`) — there is no update route, so a
queue's fields are fixed at creation:

| Field | Required | Default when omitted |
|---|---|---|
| `name` | yes | — |
| `description` | no | `null` |
| `priority` | no | `0` |
| `max_wait_minutes` | no | `30` |
| `auto_assign` | no | `true` |

`AttendantQueue` carries `id`, `org_id`, `bot_id`, `name`, `description`,
`priority`, `max_wait_minutes`, `auto_assign`, `working_hours`, `is_active`,
`created_at`, `updated_at`, `branch_id` (`models.rs:8-24`).

> `working_hours` is always written as `{}` (`handlers/queues.rs:35`), and
> nothing reads `max_wait_minutes`, `auto_assign` or `working_hours` anywhere in
> the tree. They are stored fields, not behaviour: no timer escalates a long
> wait and no dispatcher assigns work automatically.

`GET /api/attendant/queues/:id` answers `QueueWithStats`
(`models.rs:310-316`): the `queue` object plus three counts — `waiting_count`
(sessions in status `waiting`), `active_count` (status `active`) and
`agents_count` (active `attendant_queue_agents` rows)
(`handlers/queues.rs:78-104`). It does not embed the agents or the waiting
sessions.

`DELETE` is a hard delete. Sessions that pointed at the queue keep the dangling
`queue_id`; nothing is rerouted.

`AddQueueAgentRequest` (`models.rs:265-271`): `agent_id` (required UUID),
`max_concurrent` (default `3`), `priority` (default `0`), `skills`. The answer is
the `QueueAgent` row — `id`, `queue_id`, `agent_id`, `max_concurrent`,
`priority`, `skills`, `is_active`, `created_at` (`models.rs:104-115`). Nothing
validates that the UUID names a real user.

## Sessions

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/attendant/sessions` | query `ListQuery` | `Vec<AttendantSession>` |
| POST | `/api/attendant/sessions` | `CreateSessionRequest` | the inserted `AttendantSession` |
| GET | `/api/attendant/sessions/:id` | — | `SessionWithMessages` |
| PUT | `/api/attendant/sessions/:id/assign` | `{ "agent_id": uuid }` | the updated `AttendantSession` |
| PUT | `/api/attendant/sessions/:id/transfer` | `TransferSessionRequest` | the updated `AttendantSession` |
| PUT | `/api/attendant/sessions/:id/end` | `EndSessionRequest` (ignored) | the updated `AttendantSession` |
| PUT | `/api/attendant/sessions/:id/rate` | `RateSessionRequest` | the updated `AttendantSession` |
| POST | `/api/attendant/sessions/:id/messages` | `SendMessageRequest` | the inserted `SessionMessage` |
| POST | `/api/attendant/sessions/:id/attachments` | multipart, field `file` | `AttachmentMeta` |
| GET | `/api/attendant/attachments/:id/download` | — | the stored bytes |

`ListQuery` (`models.rs:282-290`) has `status`, `queue_id`, `agent_id`,
`channel`, `limit` (default **50**) and `offset` (default 0). `status=all` skips
the status filter; any other value is compared literally, so the real vocabulary
is the three lifecycle states below. The answer is a plain array ordered
`created_at DESC` — there is **no `total` and no `page`**, and no
`assigned_to_me` shortcut (filter by `agent_id`).

`CreateSessionRequest` (`models.rs:207-218`): `channel` (required string),
`customer_name`, `customer_email`, `customer_phone`, `customer_id`, `queue_id`,
`subject`, `initial_message`, `priority`. The handler always starts the row in
`waiting`, assigns a `session_number` and leaves the agent empty
(`handlers/sessions.rs:27-57`).

> `session_number` is `SES-` followed by the row count plus one, formatted to six
> digits (`lifecycle.rs:26-29`, `handlers/mod.rs:29-36`). Two concurrent creates
> can compute the same number; it is a label, not a key.

`AttendantSession` (`models.rs:26-58`) is the object every route returns:
`id`, `org_id`, `bot_id`, `session_number`, `channel`, `customer_id`,
`customer_name`, `customer_email`, `customer_phone`, `status`, `priority`,
`agent_id`, `queue_id`, `subject`, `initial_message`, `started_at`,
`assigned_at`, `first_response_at`, `ended_at`, `wait_time_seconds`,
`handle_time_seconds`, `satisfaction_rating`, `satisfaction_comment`, `tags`,
`metadata`, `notes`, `transfer_count`, `created_at`, `branch_id`.

Status is one of `waiting`, `active`, `ended` (`lifecycle.rs:44-71`). `ended` is
terminal: `assign_session` answers **409** for it (`handlers/sessions.rs:143-150`),
and `lifecycle::accepts_work` treats an unknown label as still open so an older
row does not become read-only.

`GET /api/attendant/sessions/:id` answers `SessionWithMessages`
(`models.rs:304-308`): `{ "session": {…}, "messages": [ … ] }`. The customer
fields live on `session`; there is no nested `user`, `queue` or `transferred_to`
object. Messages are ordered oldest first.

`assign` sets `agent_id`, moves the status to `active`, stamps `assigned_at` and
records `wait_time_seconds` (`handlers/sessions.rs:152-169`). It does not check
the agent's status row or capacity.

`TransferSessionRequest` (`models.rs:225-231`) is `to_agent_id`, `to_queue_id`,
`reason`, `notes`. An agent destination wins when both are supplied; a queue
destination clears the agent and returns the session to `waiting`; with neither,
the transfer is only appended to `attendant_transfers` and the owner is
unchanged (`lifecycle.rs:124-143`, `handlers/sessions.rs:202-226`). Every call
increments `transfer_count`.

`end` **parses and discards its body** — the handler signature is
`Json(_req): Json<EndSessionRequest>` (`handlers/sessions.rs:239`), so
`wrap_up_code`, `notes`, `follow_up_required` and `follow_up_date` are accepted
and ignored. The update writes `status = ended`, `ended_at` and
`handle_time_seconds` only. There is an `attendant_session_wrap_up` table in the
schema but no route writes it.

`rate` (`RateSessionRequest`: `rating`, `comment`) writes
`satisfaction_rating` and `satisfaction_comment` without validating the range,
and answers the session row; there is no separate rating record and no
`recorded_at`.

`SendMessageRequest` (`models.rs:247-256`): `content` (required),
`content_type` (default `text`), `is_internal` (default `false`),
`sender_name`, `attachments` (an array of `AttachmentMeta` produced by the upload
route). The stored `SessionMessage` always has `sender_type = "agent"`,
`sender_id = None` and the `attachments` JSONB
(`handlers/sessions.rs:302-319`). The first **non-internal** message stamps
`first_response_at` (`lifecycle.rs:114-122`). Nothing is delivered: no
WebSocket frame, no channel send, no bot response.

### Attachments

`POST /api/attendant/sessions/:id/attachments` accepts a multipart body and reads
only the field named `file` (`handlers/attachments.rs:60-84`). It applies the
shared `ChatAttachment` policy — **25 MB**, filename ≤ 180 characters, an
extension allowlist and magic-byte validation
(`botsecurity-core/src/upload_policy.rs:128-137`) — and stores the bytes in
`attendant_attachments`. The answer is `AttachmentMeta`
(`models.rs:63-74`): `id`, `name`, `content_type`, `size_bytes`, `url`, and
`thumb_url` for images (both URLs are the same download path).

`GET /api/attendant/attachments/:id/download` streams the row with the stored
content type, a sanitised `Content-Disposition` and `X-Content-Type-Options:
nosniff` (`handlers/attachments.rs:130-158`). The UUID is the capability: there
is no session or ownership check, as the handler comment states.

## Agents

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/attendant/agents` | — | `Vec<AgentStatus>` ordered by `status` |
| PUT | `/api/attendant/agents/:id/status` | `UpdateAgentStatusRequest` | the `AgentStatus` row |

`AgentStatus` (`models.rs:117-135`): `id`, `org_id`, `bot_id`, `agent_id`,
`status`, `status_message`, `current_sessions`, `max_sessions`,
`last_activity_at`, `break_started_at`, `break_reason`, `available_since`,
`created_at`, `updated_at`, `branch_id`. There is no name, e-mail, queue list or
per-agent statistic in the answer; `agent_id` is a bare UUID supplied by the
caller and never joined to `users`.

`UpdateAgentStatusRequest` (`models.rs:258-263`) is `status`, `status_message`,
`break_reason`. `status` is a free string; the pieces that interpret it are:
`online` and `break` receive timestamps (`available_since` / `break_started_at`,
`lifecycle.rs:107-112`), and the statistics count only `online` and `break`. The
row is upserted on `(branch_id, agent_id)`; a new row starts with
`current_sessions = 0` and `max_sessions = 5` (`handlers/agents.rs:52-76`).

## Canned replies, tags and wrap-up codes

| Method | Path | Answer |
|---|---|---|
| GET | `/api/attendant/canned` | `Vec<CannedResponse>`, active, ordered by title |
| POST | `/api/attendant/canned` | the inserted `CannedResponse` |
| GET | `/api/attendant/tags` | `Vec<AttendantTag>`, active, ordered by name |
| GET | `/api/attendant/wrap-up-codes` | `Vec<WrapUpCode>`, active, ordered by name |

`CreateCannedResponseRequest` (`models.rs:273-280`): `title`, `content`
(required), `shortcut`, `category`, `queue_id`. The row keeps
`usage_count = 0` and `created_by = None` (`handlers/queues.rs:194-209`), and no
route increments the counter. There is no `language` field, no search or category
parameter, and no update or delete route — a canned reply is immutable once
created, and a wrong one can only be deactivated in the database.

`AttendantTag` (`models.rs:169-181`) has `id`, `org_id`, `bot_id`, `name`,
`color`, `description`, `is_active`, `created_at`, `branch_id`; there is no
creation route, so tags come from the seed or from SQL.

`WrapUpCode` (`models.rs:183-196`) has `id`, `org_id`, `bot_id`, `code`, `name`,
`description`, `requires_notes`, `is_active`, `created_at`, `branch_id`. It is
read-only for the same reason, and — since `end_session` ignores its body — the
codes cannot be attached to a session through this API at all.

## Statistics

`GET /api/attendant/stats` takes no query parameters and answers
`AttendantStats` (`models.rs:292-302`):

| Field | Source |
|---|---|
| `total_sessions_today` | rows created since midnight UTC |
| `active_sessions` | rows in status `active` |
| `waiting_sessions` | rows in status `waiting` |
| `agents_online` | agent status rows with `status = "online"` |
| `agents_on_break` | agent status rows with `status = "break"` |
| `avg_wait_time_seconds` | **always 0** |
| `avg_handle_time_seconds` | **always 0** |
| `satisfaction_avg` | **always 0.0** |

The three averages are struct literals in the handler
(`handlers/agents.rs:151-160`); the `wait_time_seconds`,
`handle_time_seconds` and `satisfaction_rating` columns are written but never
aggregated. There is no `period`, `agent_id` or `queue_id` filter and no
`by_queue` / `by_agent` breakdown.

## HTMX fragments

The console reads its counters and tables from these fragments
(`botserver/crates/botattendant/src/ui/mod.rs:113-125`); all of them answer
`text/html`, not JSON:

| Fragment | Content |
|---|---|
| `GET /api/ui/attendant/sessions` | the session table (`ui/sessions.rs:14`) |
| `GET /api/ui/attendant/sessions/count` | total row count as digits |
| `GET /api/ui/attendant/sessions/waiting` | count of `waiting` |
| `GET /api/ui/attendant/sessions/active` | count of `active` |
| `GET /api/ui/attendant/sessions/:id` | session detail with its messages (`ui/sessions.rs:123`) |
| `GET /api/ui/attendant/queues` | queue list (`ui/sessions.rs:247`) |
| `GET /api/ui/attendant/queues/:id/stats` | queue counters (`ui/sessions.rs:303`) |
| `GET /api/ui/attendant/agents` | agent status list (`ui/sessions.rs:342`) |
| `GET /api/ui/attendant/agents/online` | count of `online` |
| `GET /api/ui/attendant/dashboard` | four stat cards: today, waiting, active, agents online (`ui/dashboard.rs:9-83`) |

## AI and queue behaviour this prefix does not have

The word "attendant" suggests routing, skills, LLM tips and a live queue; none
of that is in `botattendant`.

| Capability | Where it really lives |
|---|---|
| live queue of chat sessions, skill-based assignment, transfer, resolve | `/api/attendance/queue`, `/assign`, `/assign-by-skill`, `/transfer`, `/resolve` (`botattendance/src/routes.rs:22-27`) |
| LLM tips, polish, smart replies, summary, sentiment | `/api/attendance/llm-assist/*`, behind that crate's `llm` feature (`botattendance/src/routes.rs:38-43`) |
| attendant notification WebSocket | `/api/attendance/ws?attendant_id=…` (`botattendance/src/routes.rs:31,196-256`) |
| queue priority / overflow / round-robin routing | **not implemented**: no dispatcher runs, and `auto_assign` is a stored flag with no reader |
| canned-response shortcuts, wrap-up codes applied to a session | **not implemented**: stored and listed only |
| search, pagination envelopes, per-agent aggregates | **not implemented** |

The LLM assist contract is documented in
[LLM-Assisted Attendant](../07-user-interface/apps/attendant.md) and the
queue in [Attendance queue](/standard/en/10-channels/handoff-human.html); the console
shell is [Attendant](../07-user-interface/apps/attendant.md). The columns of this
crate are in [Schema: attendant](../12-ecosystem-reference/schema/attendant.md);
`botattendance` uses the shared `user_sessions` and `message_history` tables from
[Schema: core](../12-ecosystem-reference/schema/core.md).

> The console calls `/api/attendance/llm/config/:bot_id`, `/llm/summary/:id`,
> `/llm/sentiment`, `/llm/smart-replies`, `/llm/tips` and `/llm/polish`
> (`attendant-transfer.js:169-389`), while the router mounts
> `/api/attendance/llm-assist/config/:bot_id`, `/summary/:session_id`, … Under
> the default deny those calls miss the route table; that mismatch belongs to
> [Attendance API](./attendance-api.md) and is noted here only so a reader does
> not look for the LLM routes in this prefix.

## Not present

Every item below appeared in an earlier revision of this page and has no route,
column or caller in `botattendant`.

| Claimed | Reality |
|---|---|
| `include_stats` on the queue list | no query parameters; stats come from `GET /queues/:id` |
| queue `routing` (`round_robin`, `least_loaded`, `most_idle`, `skill_based`) and `overflow_queue_id` | neither field exists |
| `max_wait_seconds`, `created_at` on create answers with a 201 | `max_wait_minutes`; both create and list answer `200` with the row |
| queue detail embedding `agents`, `waiting_sessions` and `stats` | `QueueWithStats` has three counters |
| delete rerouting sessions to an overflow queue | hard delete, no reroute |
| `POST /queues/:id/agents` answering `queue_position`/`added_at` | it answers the `QueueAgent` row |
| `assigned_to_me`, `page`, `total` on the session list | `agent_id`, `limit`, `offset`; no envelope |
| `PUT /sessions/:id/messages` and `canned_id` | the route is `POST` and takes `content`/`content_type`/`is_internal`/`sender_name`/`attachments` |
| `include_messages` on the session detail | always included; the answer nests `session` and `messages` |
| `previous_assignment` on assign, `transfer_history` on transfer | the session row, with `transfer_count` |
| `resolution`, `satisfaction_rating` and `duration_seconds` on end | body ignored; `ended_at` and `handle_time_seconds` |
| agent `name`, `email`, `queues`, `skills`, `stats`, `estimated_return` | `AgentStatus` row; identity is a UUID |
| canned `language`, `search`, `category` filter, `usage_count` increment | no such field or route |
| tag `usage_count`; wrap-up code `category` | absent |
| statistics `period`, `by_queue`, `by_agent`, first-response time, resolution rate | absent; three averages are zero constants |
| `429` rate limits and a JSON error envelope with codes | no per-route limiter; handler errors are plain text |

## Defects worth knowing

| Symptom | Cause | Evidence |
|---|---|---|
| every update and delete answers 403 | no PUT/DELETE rule for `/api/attendant/**` while RBAC defaults to deny | `routes_admin.rs:102-108`, `types.rs:76`, `manager.rs:121-137` |
| every tenant sees the same queues and sessions | `get_default_bot` is hard-wired to the nil branch and `org_and_bot` falls back to nil ids | `server_layers.rs:302,311`, `handlers/mod.rs:18-27` |
| statistics averages are always zero | struct literals, never computed | `handlers/agents.rs:151-160` |
| closing a session loses the wrap-up code and the note | the `end` body is `Json(_req)` | `handlers/sessions.rs:239` |
| a session can be read or rated across branches | handlers load by primary key, no branch join | `handlers/sessions.rs:109-118,269-290` |
| attachments are downloadable by anyone with the UUID | the UUID is treated as the capability | `handlers/attachments.rs:125-139` |
| a queue's wait limit and auto-assign flag do nothing | stored, no reader | `handlers/queues.rs:33-35` |
| the console's LLM calls miss the router | `/api/attendance/llm/*` vs `/api/attendance/llm-assist/*` | `attendant-transfer.js:169-389`, `botattendance/src/routes.rs:36-44` |

## See also

- [Attendance API](./attendance-api.md) — the live queue and LLM assist
- [LLM-Assisted Attendant](../07-user-interface/apps/attendant.md)
- [Attendance queue](/standard/en/10-channels/handoff-human.html)
- [Transfer to a human](../03-knowledge-ai/transfer-to-human.md)
- [Schema: attendant](../12-ecosystem-reference/schema/attendant.md)
- [API / attendant](./generated/api-attendant.md) — generated route list

# Attendance API 🟡 BETA

Use `/api/attendance` for human handoff, agent availability, live conversations
and reply assistance. The [generated route list](./generated/api-attendance.md)
indexes the full paths. The tables below use paths relative to this prefix.
A question mark marks an optional field.

## What is mounted

Enable the server's `attendant` feature to mount the router. It enables
`attendance`, which brings in the crate and its `llm` feature. The server checks
`attendant` when merging the routes in
`botserver/src/main_module/routes/feature_merge_platform/channels.rs`.
The route definitions are in `botserver/crates/botattendance/src/routes.rs`.

## Authentication and roles

Use an authenticated session. The attendance rules in
`botserver/crates/botsecurity-auth/src/rbac_middleware/routes_admin.rs` cover
GET, POST and PUT. The router declares a webhook DELETE handler, but this
rule set gives it no matching permission.

## Response conventions

Send JSON bodies on writes. Queue and roster reads return arrays. The message
history response wraps its array in `{session_id, messages}`. Check the HTTP
status and the response fields for the operation. For example, an empty queue
is a successful claim request with `status: "empty"`.

## The queue record

`GET /queue` selects sessions with `needs_human: true`. When the default branch
resolves to a non-nil UUID, the query restricts sessions to that branch.
It takes the 100 most recently updated sessions **before** applying the optional
`channel`, `assigned_to` (agent UUID) and `status` filters.

| Fields | Meaning |
|---|---|
| `session_id`, `bot_id`, `user_id` | Conversation, bot and customer UUIDs |
| `user_name`, `user_email`, `channel` | Customer identity and channel. Email can be null. The channel defaults to `web`. |
| `last_message`, `last_message_time` | Session title and the session update time in RFC 3339 format. Use the messages endpoint for conversation text. |
| `waiting_time_seconds`, `priority` | Elapsed time since the transfer request, falling back to the session update time. Priority ranges from 0 to 3. |
| `status` | `waiting`, `active`, `resolved` or `abandoned`. The filter also accepts `queued` for waiting and `assigned` for active. |
| `assigned_to`, `assigned_to_name` | Agent UUID and display name, both nullable |

The record type is in `queue_types.rs`. The selection and filters are in
`queue_handlers/list_queue.rs` under the attendance crate's `src/` directory.

## Queue and session routes

| Method and path | Input | Result |
|---|---|---|
| `POST /join` | `{agent_id, name?, channel?}` | Registers the agent, marks them online and returns the agent record |
| `GET /agents` or `GET /attendants` | None | Joined agents with availability, status and last activity |
| `PUT /agents/:id/status` | `{status, status_message?}` | Updated agent. Accepted states are `online`, `busy`, `away` and `offline`. |
| `GET /queue` | [Queue filters](#the-queue-record) | Array of queue records, newest update first |
| `POST /claim-next` | `{attendant_id}` | `claimed` with the session ID, position, wait and assignment time, or `empty` |
| `POST /assign` | `{session_id, attendant_id}` | Assigns a queued session to an agent |
| `POST /assign-by-skill` | `{session_id, required_skills[], channel?}` | Returns the assignment or a message about the match |
| `POST /transfer` | `{session_id, from_attendant_id, to_attendant_id, reason?}` | Transfers the session between agents |
| `GET /sessions/:id/messages` | Optional query parameter `limit` | Latest messages in chronological order. The default is 200 and the range is 1–500. |
| `POST /respond` | `{session_id, message, attendant_id, client_message_id?}` | Reply result with delivery and duplicate indicators on success |
| `POST /resolve` | `{session_id}` | Marks the session resolved and returns `resolved_at` |
| `GET /insights/:session_id` | Session UUID | Sentiment, message count, suggested reply, topics, priority and language |
| `GET /kanban` | Optional query parameters `bot_id` and `channel` | Columns for new, waiting, active, pending customer and resolved sessions |

### What each handler actually does

- **Claim.** Join first. A claim can return `403` if the agent has yet to join,
  `409` if another claim wins, or `503` if the queue is unavailable. Refresh the
  queue after a conflict. See `queue_handlers/claim_next.rs`.
- **History.** Each message has `role`, `sender`, `content` and `created_at`.
  The handler removes the internal metadata suffix and skips messages it cannot
  decrypt. See `queue_handlers/messages.rs`.
- **Reply.** Reuse the same `client_message_id` when retrying a reply so the
  handler can look up the prior receipt. Check `delivery` and `duplicate`.
  The default server wiring leaves `send_bot_response` unset. In that setup the
  handler records web replies as `delivered` and returns `503` for other channels
  after persistence. See `routes.rs` and
  `botserver/src/main_module/routes/feature_routers/make_attendant_router.rs`.

## WebSocket

Connect to `/api/attendance/ws?attendant_id=<id>`. The server requires the ID
and sends a `connected` frame after upgrade. It forwards live events from the
process-local broadcaster in `events.rs` and sends `keepalive` every 25 seconds.
Refresh the queue on `queue_update`, after reconnecting or on a `lagged` frame.
The latter includes the number of missed events in `missed`.

## Webhooks

| Method and path | Contract |
|---|---|
| `GET /webhooks` | List hooks for the current branch |
| `POST /webhooks` | Send `{webhook_url, events[], secret_key?}` to create an active hook |
| `GET /webhooks/:id` | Read a hook |
| `PUT /webhooks/:id` | Update any of `webhook_url`, `events`, `is_active` or `secret_key` |
| `DELETE /webhooks/:id` | See [access rules](#authentication-and-roles) before relying on this route |
| `POST /webhooks/:id/test` | Send a test event. The response reports the remote status and length when available and redacts the response body. |

Subscribe to `session.assigned`, `session.transferred` and `session.resolved`
using the dotted event names. The delivery body contains `event`, `timestamp`,
`bot_id` and `data`. Test deliveries use the hook's branch ID for `bot_id`.
The server checks the destination URL at registration and dispatch.
When a signing secret is configured, verify `X-Webhook-Signature` against the
hex HMAC-SHA256 of the raw body. The server omits `secret_key` from serialized
hook records. See `webhooks.rs` for the payload and signing code.

## LLM assist

The console uses `/api/attendance/llm/`. The older `/api/attendance/llm-assist/`
routes share the same handlers. For smart replies, use `smart-replies` under
`llm` and `replies` under `llm-assist`. The request types are defined in
`llm_assist_types.rs`.

| Method | Path | Body | Answer |
|---|---|---|---|
| POST | `/llm/tips` | `{session_id, customer_message, history[]?}` | `{success, tips[], error?}` |
| POST | `/llm/polish` | `{session_id, message, tone?}` | `{success, original, polished, changes[], error?}` |
| POST | `/llm/smart-replies` | `{session_id, history[]?}` | `{success, replies[], error?}` |
| GET | `/llm/summary/:session_id` | path UUID | `{success, summary, error?}` |
| POST | `/llm/sentiment` | `{session_id, message, history[]?}` | `{success, sentiment, error?}` |
| GET | `/llm/config/:bot_id` | path UUID | five booleans plus `any_enabled` |
| PUT | `/llm/config/:bot_id` | `{tips_enabled?, polish_enabled?, smart_replies_enabled?, auto_summary_enabled?, sentiment_enabled?}` | the same five booleans |

## What the console calls

Under `botui/ui/suite/attendant/`, the console uses `attendant-events/00_join.js`
for registration and the roster, `01_init_queue.js` for claims and assignments,
and `02_chat_transfer.js` for message history and replies.
`attendant-transfer.js` handles transfers, resolution, status and LLM assistance.
`attendant-websocket.js` connects to the live event stream.

## See also

- [API / attendance](./generated/api-attendance.md) — generated route inventory
- [Attendance Queue](/standard/en/10-channels/handoff-human.html) — the queue model and CRM automations
- [Attendant Console API](./attendant-api.md) — agent management routes
- [Conversations API](./generated/api-conversations.md) — chat and message storage

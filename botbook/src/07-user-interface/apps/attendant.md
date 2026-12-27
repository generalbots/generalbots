# Attendant 🟡 PREVIEW - Human Agent Console

> **AI-assisted customer support**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/attendant-screen.svg" alt="Attendant Console Screen" width="960" height="600"></div></figure>

---

## Overview

Attendant is the human agent console in General Bots Suite. The console works
against the standalone contact-centre records in `botserver/crates/botattendant/`
under `/api/attendant/*`: queues, sessions, messages, attachments, transfers,
agent presence, tags, canned responses and wrap-up records. The chat-side
`needs_human` queue, skill routing and LLM assist remain in the `botattendance`
crate under `/api/attendance/*`.

A signed-in agent joins the roster, views the waiting queue, accepts a session,
replies, transfers to another agent, tags the conversation, inserts a canned
response and completes a wrap-up with an optional note and follow-up date.

---

## Features

### Queue

| Status | Description |
|--------|-------------|
| 🟢 Waiting | New conversations awaiting acceptance |
| 🟡 Active | Conversations being handled by an agent |
| ⚪ Resolved | Ended conversations kept for history |

The queue sidebar filters by All, Waiting, Mine and Priority. **Claim next**
(button or `N`) atomically takes the head waiting session, ordered by priority
descending and then oldest first.

### Chat

| Feature | Description |
|---------|-------------|
| Message Area | Real-time conversation view; a late reply from a previously selected conversation is never shown under another customer's header |
| Drafts | Unsent text stays with its conversation; a confirmed reply clears only the version it sent |
| Reply | Posts to `/api/attendant/sessions/:id/messages`; empty content is rejected and ended sessions refuse new messages |
| File Sharing | Uploads via `/api/attendant/sessions/:id/attachments`; messages render stored attachment links |
| Quick Replies | Canned responses loaded from `/api/attendant/canned`; using one fills the composer and records usage when sent |
| Emoji | Express tone with reactions |

### Info Panel and workflow

| Section | Description |
|---------|-------------|
| User Details | Name, email, phone and channel |
| Tags | Applied tags rendered from the session; **Tags** opens the catalog from `/api/attendant/tags` and saves through `/api/attendant/sessions/:id/tags` |
| Transfer | Sends the active session to another available agent through `PUT /api/attendant/sessions/:id/transfer` |
| Wrap up | **Resolve** opens the wrap-up dialog: code from `/api/attendant/wrap-up-codes`, notes, follow-up flag and date; `PUT /api/attendant/sessions/:id/end` stores the terminal state and the `attendant_session_wrap_up` record |
| History | Resolved conversations from the loaded queue |

### Status

| State | Icon | Description |
|-------|------|-------------|
| Online | 🟢 | Available for new conversations |
| Busy | 🟡 | Handling conversations |
| Away | 🟠 | Temporary unavailability |
| Offline | ⚪ | Not accepting conversations |

Joining registers the signed-in account in the workspace roster through
`POST /api/attendant/join` and marks it online. Status changes use
`PUT /api/attendant/agents/:id/status`; Online and Break stamp the availability
and break timestamps.

### Transfer and wrap-up

| Step | Action |
|------|--------|
| 1 | Agent selects a waiting session or claims the next one |
| 2 | Agent replies from the composer or inserts a canned response |
| 3 | Agent tags the session or transfers it to another agent |
| 4 | Agent wraps up with a code, note and optional follow-up date |
| 5 | The session becomes `ended`, disappears from the waiting queue and appears in history |

Wrap-up codes with `requires_notes` refuse an empty note. Ending an already
ended session is idempotent and returns the saved row without changing its
timestamps.

---

## Sample fixture

The fixture is deterministic, idempotent, branch-scoped and synthetic. It seeds
the dedicated sample branch lazily on console reads and can be loaded explicitly
into the caller's workspace by an administrator with **Load sample data** in the
queue header, `?fixture=1`, or `POST /api/attendant/fixture`.

The fixture creates:

- the **Support** queue and two online agents (with queue-agent assignments);
- a waiting session, an active session with messages, an internal note and a
  text attachment, and an ended session with messages;
- a transfer history row on the active session;
- tags (`Billing`, `Technical`, `Priority`) and the active session's tag;
- three canned responses with shortcuts;
- two wrap-up codes (`resolved` and `follow_up` requiring notes) and one stored
  wrap-up record on the ended session.

Every row uses a fixed UUID derived from the branch and a stable key, with
`ON CONFLICT DO NOTHING`, so rerunning returns zero inserted rows and never
duplicates data. Customer names are synthetic (`Sample Customer …`), addresses
use `@sample.com`, and there are no secrets, real PII, outbound sends, payments,
VM starts or paid model calls. Non-administrators receive `403`; a workspace
without a bot receives `409`.

---

## Keyboard shortcuts

| Shortcut | Action |
|----------|--------|
| `N` | Claim the next waiting conversation |
| `Enter` | Send the composer message (Shift+Enter inserts a newline) |
| `Escape` | Close the open modal or mobile queue drawer |

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/attendant/join` | POST | Register the signed-in account as an online agent |
| `/api/attendant/claim-next` | POST | Atomically claim the head waiting session |
| `/api/attendant/sessions` | GET, POST | List sessions (`status=all`) or create one |
| `/api/attendant/sessions/:id` | GET | Session with ordered messages and optional wrap-up record |
| `/api/attendant/sessions/:id/assign` | PUT | Accept/assign a session to an agent |
| `/api/attendant/sessions/:id/messages` | POST | Send an agent reply, optionally with a canned response id |
| `/api/attendant/sessions/:id/tags` | PUT | Replace the session tags |
| `/api/attendant/sessions/:id/transfer` | PUT | Transfer to another agent or back to a queue; idempotent per destination |
| `/api/attendant/sessions/:id/end` | PUT | End and wrap up a session, persisting code/notes/follow-up |
| `/api/attendant/sessions/:id/rate` | PUT | Record a 1–5 satisfaction rating |
| `/api/attendant/sessions/:id/attachments` | POST | Upload an attachment |
| `/api/attendant/attachments/:id/download` | GET | Download an attachment |
| `/api/attendant/agents` | GET | Agent roster for the branch |
| `/api/attendant/agents/:id/status` | PUT | Change agent presence |
| `/api/attendant/queues` | GET, POST | List or create queues |
| `/api/attendant/canned` | GET, POST | List or create canned responses |
| `/api/attendant/tags` | GET | List active tags |
| `/api/attendant/wrap-up-codes` | GET | List active wrap-up codes |
| `/api/attendant/stats` | GET | Branch session and agent counters with averages |
| `/api/attendant/fixture` | POST | Administrator-only idempotent sample fixture for the caller's branch |

All reads and writes resolve the branch from verified claims, the opaque suite
session binding, or the configured default branch. Requests carrying no
verified caller scope fall back to the workspace default configured on the
server.

### Session response shape

```json
{
  "id": "00000000-0000-0000-0000-000000000000",
  "session_number": "SES-000101",
  "channel": "web",
  "customer_name": "Sample Customer One",
  "status": "waiting",
  "priority": 2,
  "agent_id": null,
  "queue_id": "…",
  "subject": "Question about a recent invoice",
  "tags": ["Billing"],
  "transfer_count": 0,
  "branch_id": "…"
}
```

### Accept request

```json
{
  "agent_id": "00000000-0000-0000-0000-000000000000"
}
```

### Reply response

The inserted message is returned with `content`, `sender_type`, `attachments`,
`is_internal` and `created_at`, plus `"success": true`, `"delivery":
"persisted"` and `"duplicate": false` so the composer can confirm delivery and
clear only the submitted draft revision.

---

## Configuration

Attendant has no `config.csv` setting. The five optional model-assist switches
live in the per-bot settings store and are edited in **Settings → Agent**:
`attendant-llm-tips`, `attendant-polish-message`, `attendant-smart-replies`,
`attendant-auto-summary` and `attendant-sentiment-analysis`. The console reads
and writes them through `/api/attendance/llm/config/{bot_id}` and calls the
assist routes under `/api/attendance/llm/*`.

---

## Troubleshooting

### Queue not populating

1. Select **Load sample data** (requires administrator access) or open the
   dedicated sample branch.
2. Confirm the workspace has a bot row; `/api/attendant/fixture` answers `409`
   otherwise.
3. If a 401/403 state is shown, sign in with a role permitted for
   `/api/attendant/**`.

### Messages or wrap-up not saving

1. A `409` on reply or transfer means the session already ended; reopen the
   resolved list to inspect it.
2. A wrap-up code that requires notes rejects an empty note with `400`.
3. `409` on transfer means another agent changed the owner or transfer count;
   the queue refreshes automatically.

### Tags or canned responses missing

1. The catalog endpoints return active rows for the current branch; load the
   sample fixture or create canned responses through
   `POST /api/attendant/canned`.
2. Failed loads show a localized toast and leave the composer's built-in quick
   replies available.

---

## See Also

- [Suite Manual](../suite-manual.md) - Complete user guide
- [Attendant Console API](../../08-rest-api-tools/attendant-api.md) - HTTP contract reference
- [Chat App](./chat.md) - Direct messaging
- [Handoff](./handoff.md) - Bot-to-human transition queue
- [Tickets](./tickets.md) - Support ticket management

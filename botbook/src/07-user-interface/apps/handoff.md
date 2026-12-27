# Handoff 🟡 PREVIEW - Chatbot Analytics

> **Bot-to-human handoff management**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/handoff-screen.svg" alt="Handoff Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Handoff manages the transition from bot automation to human agents in General Bots Suite. Monitor the handoff queue, accept and transfer conversations, track resolution times, and measure customer satisfaction across all support channels.

---

## Features

### Handoff Queue

Manage conversations waiting for human attention:

- **Waiting Queue** — See all conversations pending human takeover
- **Accept** — Claim a conversation from the queue
- **Transfer** — Route a conversation to another agent or department
- **Priority** — Queue items sorted by priority and wait time

**Queue Statuses:**

| Status | Description |
|--------|-------------|
| **Queued / Requested** | Chat escalated and the handoff is waiting for an agent |
| **Assigned** | An agent was chosen by transfer; the row stays in the queue |
| **Accepted** | The signed-in agent claimed the conversation |
| **Completed** | Resolved, with the transcript stored under **Transcripts** |

A handoff row is never deleted on transfer. Claiming or transferring persists
the assignee and the agent load; resolving closes the row and writes the
transcript. A workspace with no agents shows a **Join as an agent** call to
action instead of an empty table, and a missing or expired session is reported
as a sign-in requirement rather than an empty console.

The **Transfer** dialog keeps its reason and internal note with the conversation
they were typed for: opening another conversation shows that conversation's own
draft or the default fields, and a successful transfer clears only the submitted
draft (edits typed while it was pending stay). A workspace, branch, account,
session or bot change discards drafts, thread and briefing, and the conversation
thread shows the transfer reason without the internal note.

### Analytics

Track handoff performance metrics:

| Metric | Description |
|--------|-------------|
| **Average Wait Time** | Mean time before an agent accepts |
| **Average Resolution Time** | Mean time from acceptance to resolution |
| **Handoff Rate** | Percentage of conversations escalated to humans |
| **Agent Utilization** | Percentage of time agents spend on conversations |
| **First Contact Resolution** | Resolved without follow-up |

### Multi-Channel Support

Handle handoffs across all connected channels:

| Channel | Capabilities |
|---------|-------------|
| **WhatsApp** | Full handoff with media support |
| **Web Chat** | In-app chat with typing indicators |
| **Instagram** | DM handoff with image support |
| **Facebook** | Messenger handoff |
| **Email** | Thread-based handoff |
| **Telegram** | Direct message handoff |

### CSAT (Customer Satisfaction)

Measure satisfaction after handoff resolution:

- **Surveys** — Automatic satisfaction surveys sent after resolution
- **Scores** — 1-5 star rating system
- **Feedback** — Optional free-text comments
- **Trends** — Track satisfaction over time per agent and channel

**CSAT Score Distribution:**

| Score | Label | Meaning |
|-------|-------|---------|
| 5 | Excellent | Exceeded expectations |
| 4 | Good | Met expectations |
| 3 | Neutral | Acceptable |
| 2 | Poor | Below expectations |
| 1 | Terrible | Unacceptable |

### Working a conversation

**Open** loads the stored conversation for the handoff session. Chat messages
are read from `message_history` and decrypted with the per-bot scope key; a
message that cannot be decrypted is shown as unreadable instead of failing the
whole view. **Send reply** stores an agent message in the same conversation.
An unsent reply stays with the conversation that showed it: switching customers
restores that customer's own draft, or an empty box when the reply form is not
available to the signed-in agent. A reply is only stored for the conversation
visible in the composer, and a late confirmation never clears a newer draft.
**Resolve** asks for an outcome, an optional 1–5 rating and notes, writes the
transcript (customer, agent, channel, duration, first-response time, message
count, outcome and a message snapshot), records the rating and closes the row.

Only the conversation selected last fills the view: a response for a customer
the agent already left — late messages, an empty transcript, a missing chat
session or an error — is discarded instead of replacing the visible thread, its
history events or its scroll position.

A transfer follows the same ownership rule. The reason and internal note stay
with the conversation that opened the dialog, pending work is tracked per queue
entry, and a completion updates only that row and that transcript. A result that
arrives after the agent opened another conversation never closes, focuses or
rewrites the newer dialog.

The transfer briefing is a snapshot of the conversation as it was when the
transfer was prepared. Messages the server returns after the briefing cursor are
counted above the thread with their times, the first two are previewed and
**Jump to first new message** focuses that message. **Mark briefing reviewed**
moves the boundary deliberately and states that ownership is unchanged, so
acknowledging reading is not accepting the conversation. A removed message or
attachment, unreadable messages, a skipped range of messages and a handoff with
no linked chat session are reported as explicit uncertainty, and **Request
missing history** re-reads the thread instead of assuming the briefing is
complete.

### Transcripts

**Transcripts** lists every resolved conversation. **View** opens the stored
snapshot and the handoff audit trail (claim, transfer, resolve and agent
replies). Deleting a queue row is not a user action; a transcript is the
record that survives.

### Sample fixture and browser fixture

The dedicated sample branch is seeded on schema sync with deterministic,
idempotent rows: waiting (`queued`/`requested`) and active (`accepted`)
handoffs linked to `user_sessions` and encrypted `message_history` messages,
sample agent seats, configured channels, claim/transfer/resolve events, two
resolved transcripts with message snapshots and their CSAT ratings. Every row
uses a fixed branch + key UUID and `ON CONFLICT DO NOTHING`, so reruns never
duplicate data and real tenants are untouched.

An administrator can load the same fixture into the signed-in workspace with
**Load sample data** in the header, `?fixture=1`, or `POST /api/handoff/fixture`.
The response reports the inserted counts; a rerun returns zero inserted rows.
A non-administrator receives an explicit forbidden state, and a workspace that
has no bot or user yet receives an honest conflict message.

---

## Handoff via Chat

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Show handoff queue</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Current handoff queue: <strong>5 conversations</strong> waiting</p>
      <p>| # | Channel | User | Wait Time | Priority |</p>
      <p>| 1 | WhatsApp | Maria S. | 2 min | High |</p>
      <p>| 2 | Web Chat | John D. | 5 min | Medium |</p>
      <p>| 3 | Instagram | Pedro L. | 8 min | Medium |</p>
      <p>| 4 | WhatsApp | Ana R. | 12 min | Low |</p>
      <p>| 5 | Web Chat | Carlos M. | 15 min | Low |</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>What's the average wait time?</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Today's handoff metrics:</p>
      <p>- **Average Wait Time:** 3m 42s</p>
      <p>- **Average Resolution Time:** 12m 15s</p>
      <p>- **Handoff Rate:** 18% (of total conversations)</p>
      <p>- **CSAT Score:** 4.3 / 5.0 (127 responses)</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
</div>

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/handoff/queue` | GET | Open handoffs (queued, assigned, accepted) |
| `/api/handoff/queue/:id/claim` | POST | Claim the conversation as the signed-in agent |
| `/api/handoff/queue/:id/resolve` | POST | Close the row, store the transcript and the rating |
| `/api/handoff/queue/:id/messages` | GET | Decrypted conversation for the session |
| `/api/handoff/queue/:id/messages` | POST | Store an agent reply in the conversation |
| `/api/handoff/transfer/:id` | POST | Assign the handoff to another agent |
| `/api/handoff/agents` | GET | List agent seats |
| `/api/handoff/agents` | POST | Create an agent seat |
| `/api/handoff/agents/self` | POST | Make the signed-in account an agent |
| `/api/handoff/transcripts` | GET | List stored transcripts |
| `/api/handoff/transcripts/:id` | GET | One transcript with its message snapshot |
| `/api/handoff/analytics` | GET | Daily totals derived from transcripts |
| `/api/handoff/channels` | GET | Configured channels, or the queue's channels |
| `/api/handoff/csat` | GET | Ratings joined to their transcript |
| `/api/handoff/csat` | POST | Record a 1–5 rating |
| `/api/handoff/sla` | GET | First-response, resolution and CSAT percentages (or `null` with no data) |
| `/api/handoff/deflection` | GET | Handoff reasons grouped by count |
| `/api/handoff/fixture` | POST | Admin-only idempotent sample fixture for the caller's branch |

---

## Related Pages

- [Chat](./chat.md) — Bot conversation management
- [Tickets](./tickets.md) — Support case tracking
- [Analytics](./analytics.md) — Handoff dashboards and reports
- [CRM](./crm.md) — Customer data during handoff conversations

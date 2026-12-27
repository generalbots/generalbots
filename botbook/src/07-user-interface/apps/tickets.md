# Tickets 🟡 PREVIEW - AI-Assisted Support Cases

> **Manage customer support with AI-powered resolution suggestions**


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/tickets-screen.svg" alt="Tickets Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Tickets is your AI-assisted support system following Microsoft Dynamics nomenclature. Create and manage support cases, track resolution times, and leverage AI to suggest solutions and automate common responses.

---

## Key Concepts (Dynamics Nomenclature)

| Entity | Description |
|--------|-------------|
| **Case** | Support ticket/request from a customer |
| **Resolution** | AI-suggested or manual solution to a case |
| **Activity** | Actions taken on a case (responses, calls, etc.) |

---

## Features

### Case Management

Track and resolve customer support requests:

- **Case Number** - Unique identifier
- **Subject** - Brief description of the issue
- **Account** - Customer reporting the issue
- **Contact** - Person who reported the issue
- **Priority** - Urgency level
- **Status** - Current case state
- **Category** - Issue classification
- **Description** - Full issue details
- **Assigned To** - Support agent handling the case

### Case Statuses

| Status | Description |
|--------|-------------|
| **Open** | New case awaiting attention |
| **Pending** | Waiting for customer response or external input |
| **In Progress** | Being actively worked on |
| **Resolved** | Solution provided, awaiting confirmation |
| **Closed** | Case completed and closed |

### Priority Levels

| Priority | Description |
|----------|-------------|
| **Critical** | System down, immediate attention required |
| **High** | Major issue affecting business operations |
| **Medium** | Standard issue with workaround available |
| **Low** | Minor issue or general inquiry |

### AI Assistance

The AI assistant helps with:

- **Auto-categorization** - Automatically classify incoming cases
- **Solution Suggestions** - Recommend resolutions based on similar cases
- **Response Templates** - Generate contextual reply drafts
- **Priority Detection** - Identify urgent cases from description
- **Knowledge Search** - Find relevant KB articles automatically

---

## Summary Dashboard

Real-time support metrics:

| Metric | Description |
|--------|-------------|
| **Open Cases** | Number of unresolved cases |
| **Urgent** | Cases with critical/high priority |
| **Resolved Today** | Cases closed today |
| **AI Resolved** | Percentage of cases resolved by AI |

---

## Navigation Tabs

| Tab | View |
|-----|------|
| **All Cases** | Complete case list |
| **Open** | Only open cases |
| **Pending** | Cases awaiting response |
| **Resolved** | Completed cases |

---

## SLA Triage Queue

The **SLA** button opens the triage queue, not a policy editor
(`botui/ui/suite/tickets/partials/sla.html`, `tickets-queue.js`). Cases are
ordered by the first deadline still outstanding: the first-response target while
no one has replied, then the resolution target. A manual `due_date` overrides the
policy-derived resolution target. Each row carries one state:

| State | Meaning |
|-------|---------|
| **Breached** | The deadline is strictly in the past |
| **At risk** | The deadline is due now or within four hours |
| **On track** | The deadline is further out |

State comes from the exact deadline compared with the current instant, before
any display rounding; only the wait label is rounded. The label reads
**Due now**, **Less than 1 minute left** or **Less than 1 minute overdue**
instead of a zero or negative-zero minute count. Each row also exposes the exact
deadline as a `<time datetime>` element, localised by `gbFormatDateTime`.

The filters (`All`, `Breached`, `At risk`, `On track`) hide rows locally and
show the count per state. Every row of the active scope is rendered, so the
counts, the rows and their chronological order always agree; `tickets-queue.js`
toggles the empty status region. Opening a row selects the case in the focused
pane and loads its detail. The queue is rendered by `sla_queue.rs` at
`GET /api/ui/tickets/sla/queue`; it falls back to priority defaults
(urgent 1 h/4 h, high 4 h/24 h, medium 8 h/72 h, low 24 h/120 h) when the
branch has no active `ticket_sla_policies` row.

---

## Focused Case Pane

`tickets-pane.js` pins priority, owner, next due, SLA state and case state above
the case body from the server-rendered case fragment.
The same strip offers **Summarize this case for handoff**, which opens Chat with
a prepared question; nothing is sent automatically.

Above the editor an audience banner distinguishes the two destinations:

| Mode | Behaviour |
|------|-----------|
| **Reply to requester** | Visible to the requester; sets `first_response_at` when it was empty |
| **Internal note** | Never shown to the requester |

The pane posts to `POST /api/tickets/:id/comments` and reloads the rendered case
from `GET /api/ui/tickets/:id`, so the editor never swaps raw comment JSON into
the pane. The note is sent as JSON (`Content-Type: application/json`, with
`is_internal` a boolean): the comments routes reject an urlencoded body with
415. The submit is claimed in the capture phase, before htmx binds the form. The
server form keeps a non-JavaScript fallback at
`POST /api/ui/tickets/:id/comments`, which accepts the checkbox as a string and
returns the same rendered case.

Comments accept an `attachments` array in the JSON body
(`tickets-controls.js`): up to five entries with `name`, a `data:` or `http(s)`
`url`, `content_type` and `size` (2 MB each). Stored entries are rendered as
links next to the comment. The reply editor also offers a canned-response picker
(`GET /api/tickets/canned`) and a KB-article picker that inserts a link to
`/api/ui/tickets/kb/:id`.

### Triage, Canned Responses, Tags, Attachments and KB Links

`tickets-controls.js` adds a triage form to the focused case pane. It edits
status, priority, category, assignee, due date, tags and linked KB articles and
saves them through `PUT /api/tickets/:id` and `PUT /api/tickets/:id/assign`.
The create modal sends requester name/email, assignee, due date and
comma-separated tags with the case. `tickets-controls.css` styles the controls
with the identity tokens.

- **Status, priority and category changes** validate against the shared status
  and priority sets (`ticket_fields.rs`); reopening clears `resolved_at` and
  `closed_at`.
- **Tags** are trimmed and de-duplicated on create/update; a tag can be added to
  the branch catalogue with `POST /api/tickets/tags`.
- **Due dates** accept `YYYY-MM-DD` or RFC 3339 and override the policy-derived
  SLA resolution target in the queue; an empty value clears the date.
- **KB links** are stored on the ticket in `custom_fields.kb_links`; only
  published KB articles from the caller's branch resolve and the article body
  renders at `GET /api/ui/tickets/kb/:id`.
- **Canned responses** are listed per branch from `ticket_canned_responses` and
  inserted into the reply editor; the API still exposes create at
  `POST /api/tickets/canned`.

Resolve, Close and Reopen return JSON and use `hx-swap="none"`. After a
successful transition the pane reloads `GET /api/ui/tickets/:id`, the list
reloads `GET /api/ui/tickets?status=…` into `#tickets-list-body`, and the SLA
queue refreshes; focus returns to the action button that was used.

### Fixture

`bottickets::fixture::seed_ticket_fixture(conn, org_id, bot_id, branch_id)`
seeds a complete branch-scoped MVP data set: categories, SLA policies, canned
responses, tags, published KB articles, three cases and two comments. Row ids
are derived from the branch and fixture key, every row carries the branch scope,
and inserts use `ON CONFLICT DO NOTHING`, so repeated runs are idempotent and two
tenants never collide.

---

## API Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/tickets` | GET | List cases with filters |
| `/api/tickets` | POST | Create new case |
| `/api/tickets/:id` | GET | Get case details |
| `/api/tickets/:id` | PUT | Update case |
| `/api/tickets/:id/resolve` | PUT | Mark case as resolved |
| `/api/tickets/:id/close` | PUT | Close case |
| `/api/tickets/:id/reopen` | PUT | Reopen closed case |
| `/api/tickets/:id/assign` | PUT | Assign to agent |
| `/api/tickets/:id/activities` | GET | Get case activities |
| `/api/tickets/:id/activities` | POST | Add activity to case |
| `/api/tickets/:id/ai-suggest` | GET | Get AI resolution suggestions |
| `/api/tickets/search` | GET | Search cases |
| `/api/tickets/stats/*` | GET | Get support statistics |
| `/api/tickets/sla` | GET | List active SLA policies |
| `/api/tickets/canned` | GET/POST | List or create branch canned responses |
| `/api/tickets/categories` | GET/POST | List or create branch categories |
| `/api/tickets/tags` | GET/POST | List or create branch tag catalogue entries |
| `/api/tickets/kb` | GET/POST | List or create branch KB articles |
| `/api/ui/tickets/kb/:id` | GET | Render one published KB article fragment |
| `/api/ui/tickets/sla/queue` | GET | Render the SLA triage queue |
| `/api/ui/tickets/:id` | GET | Render one case in the focused pane |
| `/api/ui/tickets/:id/comments` | POST | Save a reply or internal note and return the rendered case |

---

## @ Mentions in Chat

Reference cases directly in chat conversations:

| Mention | Example |
|---------|---------|
| `@case:` | @case:CS-2024-001 |

Hover over a mention to see case details. Click to navigate to the record.

---

## Filtering Options

### Status Filters

| Filter | Options |
|--------|---------|
| **Status** | All, Open, Pending, In Progress, Resolved, Closed |

### Priority Filters

| Filter | Options |
|--------|---------|
| **Priority** | All, Critical, High, Medium, Low |

### Category Filters

| Filter | Options |
|--------|---------|
| **Category** | All, Technical, Billing, General, Feature Request |

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Esc` | Close the open modal |

There is no global new-case, search or reply key binding; those are pointer
actions.

---

## AI Resolution Flow

1. **Case Created** - Customer submits support request
2. **AI Analysis** - System analyzes case description
3. **Auto-Categorize** - Priority and category assigned
4. **Suggest Solutions** - AI finds similar resolved cases
5. **Generate Response** - Draft reply created for review
6. **Agent Review** - Support agent approves or modifies
7. **Resolution** - Customer receives response

---

## Integration with CRM

Tickets integrates with your CRM data:

1. **Account Linking** - Cases linked to customer accounts
2. **Contact Association** - Track who reported each issue
3. **History Access** - View customer's previous cases
4. **Activity Sync** - Support activities appear in CRM timeline

---

## Best Practices

### Case Management

1. **Respond quickly** - Acknowledge cases within SLA
2. **Set accurate priority** - Ensure urgent issues get attention
3. **Document thoroughly** - Record all resolution steps
4. **Update status** - Keep case status current

### Using AI Assistance

1. **Review suggestions** - Always verify AI recommendations
2. **Train the model** - Mark good suggestions to improve accuracy
3. **Personalize responses** - Edit AI drafts for customer context
4. **Escalate when needed** - Don't rely on AI for complex issues

### SLA Management

1. **Define SLAs** - Set response and resolution time targets
2. **Triage the queue** - Work breached and at-risk cases first; open one from the SLA queue
3. **Monitor compliance** - Track SLA performance
4. **Escalate proactively** - Flag cases approaching SLA breach

---

## Reports

Available in Analytics:

| Report | Description |
|--------|-------------|
| **Open Cases by Priority** | Distribution of active cases |
| **Resolution Time** | Average time to resolve by category |
| **Cases by Category** | Volume breakdown by issue type |
| **AI Resolution Rate** | Percentage resolved with AI assistance |
| **Agent Performance** | Cases handled per agent |
| **SLA Compliance** | Percentage meeting SLA targets |

---

## Case Categories

| Category | Description |
|----------|-------------|
| **Technical** | Product bugs, errors, technical issues |
| **Billing** | Invoice questions, payment issues |
| **General** | General inquiries, how-to questions |
| **Feature Request** | Suggestions for new features |

---

## Activity Types

Activities logged on cases:

| Activity | Description |
|----------|-------------|
| **Email** | Email sent to/from customer |
| **Phone Call** | Phone conversation logged |
| **Note** | Internal note added |
| **Status Change** | Case status updated |
| **Assignment** | Case reassigned |
| **Resolution** | Solution provided |

---

## See Also

- [CRM](./crm.md) — Link cases to accounts and contacts
- [Chat](./chat.md) — AI assistant for support queries
- [Analytics](./analytics.md) — Support reports and dashboards
- [Tasks](./tasks.md) — Create follow-up tasks from cases
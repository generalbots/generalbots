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
| **Breached** | The deadline has passed |
| **At risk** | The deadline is within four hours |
| **On track** | The deadline is further out |

The filters (`All`, `Breached`, `At risk`, `On track`) hide rows locally and
show the count per state. Opening a row selects the case in the focused pane and
loads its detail. The queue is rendered by `sla_queue.rs` at
`GET /api/ui/tickets/sla/queue`; it falls back to priority defaults
(urgent 1 h/4 h, high 4 h/24 h, medium 8 h/72 h, low 24 h/120 h) when the
branch has no active `ticket_sla_policies` row.

---

## Focused Case Pane

`tickets-pane.js` pins priority, owner, next due and state above the case body.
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

**Resolve** and **Close case** open the resolution checklist. Choose a published
article or write a manual plan. The checklist shows the article revision and
keeps the recorded steps with the attempt. Record outcomes, reasons, evidence
URLs and any customer confirmation. **Review decision** shows the internal
summary and unresolved steps. Confirm the action to record the attempt and
keep the current status, resolve the case or close it.

The internal summary stays in the worksheet. To prepare a customer reply,
select text from **Customer-safe explanation** and choose **Insert selected
text into reply draft**. This adds the selected text to the reply composer for
review. The reply and internal-note composers retain separate drafts while
switching between cases in the open app.

**Previous attempts** preserves the reviewed worksheet when a case reopens. A
failed save keeps the worksheet available. Retrying the same submission uses
the same attempt ID. An unavailable or changed article can be detached while
keeping the steps in a manual plan.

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
| `/api/tickets/:id/resolution-articles` | GET | List published articles and their effective revisions |
| `/api/tickets/:id/resolution-attempts` | GET | Read the case's previous resolution attempts |
| `/api/tickets/:id/resolution-attempts` | POST | Record a reviewed attempt and apply its selected case action |
| `/api/tickets/:id/assign` | PUT | Assign to agent |
| `/api/tickets/:id/activities` | GET | Get case activities |
| `/api/tickets/:id/activities` | POST | Add activity to case |
| `/api/tickets/:id/ai-suggest` | GET | Get AI resolution suggestions |
| `/api/tickets/search` | GET | Search cases |
| `/api/tickets/stats/*` | GET | Get support statistics |
| `/api/tickets/sla` | GET | List active SLA policies |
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

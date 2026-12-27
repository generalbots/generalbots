# CRM 🟡 PREVIEW - Customer Relationship Management

> **Manage your sales pipeline from lead to close**


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/crm-screen.svg" alt="Crm Interface Screen" width="960" height="600"></div></figure>

---

## Overview

CRM is your complete sales management solution following Microsoft Dynamics nomenclature. Track leads through qualification, manage opportunities in a visual pipeline, and convert them to accounts and contacts when deals close.

---

## Key Concepts (Dynamics Nomenclature)

| Entity | Description |
|--------|-------------|
| **Lead** | Unqualified prospect - someone who might become a customer |
| **Opportunity** | Qualified lead in the active sales process |
| **Account** | Company/organization (converted customer) |
| **Contact** | Person at an Account |
| **Activity** | Tasks, calls, emails linked to any entity |

### Entity Flow

```
Lead ──(qualify)──► Opportunity ──(convert)──► Account + Contact
```

---

## Features

### Pipeline View (Kanban)

The default view shows your sales pipeline as a Kanban board with drag-and-drop functionality:

| Stage | Description |
|-------|-------------|
| **Lead** | New unqualified prospects |
| **Qualified** | Leads that meet your criteria |
| **Proposal** | Opportunities with sent proposals |
| **Negotiation** | Active deal discussions |
| **Won** | Successfully closed deals |
| **Lost** | Deals that didn't close |

**Drag a card between columns, or use its *Move to stage* button (mouse, keyboard or touch),** to open the forecast preview. The side panel shows the deal value, the win probability before and after, the expected close, the change to the weighted forecast and any fields the target stage requires, while keeping the account and an eligible contact visible. The move only happens after **Move deal** is confirmed; a rejected move restores the card, the column counts and the selection.

Pipeline columns come from the saved stages for the current pipeline. If a
pipeline has no stages, XRM shows that empty state and lets an authorized user
add a stage. If stages cannot be loaded or the response is invalid, XRM shows
an unavailable message and does not offer fallback columns or stage moves.

### Leads Management

Track and qualify incoming prospects:

- **Name** - Contact name
- **Company** - Organization name
- **Email** - Primary contact email
- **Phone** - Contact phone number
- **Source** - Where the lead came from (web, referral, event, etc.)
- **Status** - New, Contacted, Qualified

### Opportunities

Manage active sales deals:

- **Opportunity Name** - Deal identifier
- **Account** - Associated company
- **Value** - Expected deal amount
- **Stage** - Current pipeline position
- **Probability** - Win likelihood percentage
- **Expected Close** - Target close date
- **Owner** - Sales representative

### Accounts

Company records for your customers:

- **Account Name** - Company name
- **Industry** - Business sector
- **Phone** - Main phone number
- **City** - Location
- **Annual Revenue** - Company size indicator
- **Contacts** - Number of associated contacts

### Contacts

People at your customer accounts:

- **Name** - Full name
- **Account** - Associated company
- **Title** - Job title/role
- **Email** - Contact email
- **Phone** - Direct phone

---

## Pipeline Summary Metrics

Real-time dashboard showing:

| Metric | Description |
|--------|-------------|
| **Total Pipeline Value** | Sum of all active opportunity values |
| **Conversion Rate** | Percentage of leads that convert to wins |
| **Avg Deal Size** | Average value of won opportunities |
| **Won This Month** | Total value of won deals closed in the current calendar month (reporting timezone) |

---

## Navigation Tabs

| Tab | View |
|-----|------|
| **Pipeline** | Kanban board of opportunities |
| **Leads** | Table of all leads |
| **Opportunities** | Table of all opportunities |
| **Accounts** | Table of all accounts |
| **Contacts** | Table of all contacts |

---

## Shared window frame

XRM uses the suite frame that the Assistant renders: destinations sit in a left
rail grouped as Workspace, Sales, Directory and Research, while search, **New**
and **History** stay in the header. The rail is 264px wide, collapses to 48px
and remembers that choice. When the frame is narrower than 900px the same
navigation becomes one select, so two navigation systems are never on screen;
groups, the selected view, deep links and list scroll survive every switch.

---

## Email Tab

The **Email** tab in CRM shows all emails linked to the selected contact. Click any contact row to load their emails via `GET /api/ui/email/list?contact_email=`.

Click **Compose Email** to open the email modal which posts to `POST /api/xrm/email/send`. The email is automatically linked to the contact via `email_crm_links`.

## Enabling XRM (formerly CRM)

Add `xrm` to `apps=` in `botserver/.product`:

```
apps=...,xrm
```

## API Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/xrm/leads` | GET | List leads with filters |
| `/api/xrm/leads` | POST | Create new lead |
| `/api/xrm/leads/:id` | GET | Get lead details |
| `/api/xrm/leads/:id` | PUT | Update lead |
| `/api/xrm/leads/:id/convert` | POST | Qualify lead to opportunity |
| `/api/xrm/opportunities` | GET | List opportunities |
| `/api/xrm/opportunities` | POST | Create opportunity |
| `/api/xrm/opportunities/:id` | PUT | Update opportunity (including stage) |
| `/api/xrm/accounts` | GET | List accounts |
| `/api/xrm/accounts` | POST | Create account |
| `/api/xrm/contacts` | GET | List contacts |
| `/api/xrm/contacts` | POST | Create contact |
| `/api/xrm/pipeline` | GET | Get pipeline data by stage |
| `/api/xrm/count` | GET | Get counts by stage |
| `/api/xrm/stats/*` | GET | Get various statistics |
| `/api/xrm/search` | GET | Search across all XRM entities |
| `/api/xrm/campaigns` | GET, POST | List and create campaigns |
| `/api/xrm/lists` | GET, POST | List and create marketing lists |

Contact list pagination clamps the requested page size and saturates the offset
calculation for extreme page numbers instead of overflowing.

---

## @ Mentions in Chat

Reference CRM entities directly in chat conversations:

| Mention | Example |
|---------|---------|
| `@lead:` | @lead:John Smith |
| `@opportunity:` | @opportunity:Enterprise Deal |
| `@account:` | @account:Acme Corp |
| `@contact:` | @contact:Jane Doe |

Hover over a mention to see entity details. Click to navigate to the record.

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `N` | New lead (when in CRM) |
| `Escape` | Close modal |
| `/` | Focus search |

---

## Filtering Options

### Leads Filter

- All Leads
- New
- Contacted
- Qualified

---

## Best Practices

### Lead Management

1. **Respond quickly** - Follow up on new leads within 24 hours
2. **Qualify early** - Move quality leads to Opportunities promptly
3. **Track source** - Know where your best leads come from

### Pipeline Health

1. **Update stages daily** - Keep pipeline accurate
2. **Set realistic close dates** - Update Expected Close as needed
3. **Review weekly** - Identify stuck opportunities

### Data Quality

1. **Complete profiles** - Fill in all available information
2. **Link contacts to accounts** - Maintain relationships
3. **Log activities** - Track all customer interactions

---

## KYC and compliance review

Every contact drawer carries a **KYC & compliance** panel, loaded from
`GET /api/kyc/contacts/{contact_id}`. It answers the reviewer's questions in one
place:

- **Risk score and reasons** — a deterministic score (0–100) computed from the
  customer's stored facts: legal name, tax id, documents, the newest case status
  and any earlier rejection. Each reason code is listed next to the score.
- **Documents** — the identity documents registered for the customer, with their
  verification status.
- **Checks** — every KYC case of the contact, its status, who decided last and
  why.
- **Decision history** — the append-only trail of approvals and rejections.

### Requesting a check

*Request identity check* sends `POST /api/kyc/contacts/{id}/request` with an
optional document reference. It opens a case in `pending`, writes a "KYC check
requested" entry to the contact timeline and never approves anything. Clicking it
again reuses the open case instead of creating duplicates.

### Recording a decision

A terminal status (`approved`, `rejected`, `expired`) is a compliance decision
and needs two things from the reviewer:

1. an explicit confirmation dialog, and
2. a **reason** when the case is rejected.

The request that records it must carry `confirmed: true`; without it the API
answers `428 Precondition Required`, and a rejection without a reason answers
`400 Bad Request`. The decision stores the reviewer (the verified JWT subject,
never a field from the request body), the transition, the reason and the risk
score the reviewer saw, and it writes an activity on the contact timeline so the
customer's owner reads the outcome as well.

KYC mutations are administrative (`POST`/`PUT` under `/api/kyc/**` require the
Admin or SuperAdmin role); reads are available to any signed-in user of the
branch, and every query is filtered by the caller's branch.

---

## See Also

- [Billing](./billing.md) — Create invoices from won opportunities
- [Products](./products.md) — Add products to quotes and invoices
- [Analytics](./analytics.md) — CRM reports and dashboards
- [Tasks](./tasks.md) — Create follow-up tasks from CRM
- [Admin](./admin.md) — Compliance score, controls and issues (API)

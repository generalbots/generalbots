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

## Selling-organization customer timeline

The XRM workspace mounts a **Customer timeline** panel above the main tab panels for staff with an active selling-organization grant. A **Selling organization** selector lists the granted seller workspaces, a **Customer** selector filters to **All customers** or one linked customer, and **Refresh** reloads the panel using `GET /api/xrm/provider-timeline`. The panel shows event counts (total events, signups, quotes, invoices paid, renewals, refunds), the commercial event list and a **Needs review** block.

Each event renders its lifecycle label (signup, quote requested/accepted/declined, order created/cancelled, payment settled/failed, renewal charged, refund, provisioning started/failed, subscription ended, or a generic commercial event), a status badge when not processed (Pending, Failed, Needs review), the customer name, time, amount and currency, the owner or **Unassigned**, and server-supplied deep links: **Open quote**, **Open invoice** and **View service**. A provider-owned account opened in the record drawer also mounts the same timeline for its stored provider/customer organization pair; the server also exposes an account-scoped `GET /api/xrm/accounts/:id/saas-activity` endpoint that resolves that pair from the account.

Access is derived only from the verified actor and active selling-organization grants; revoked grants and unknown roles carry no access, and the timeline reads seller-owned commercial events, links and review items without reading buyer CRM content. The panel reports refusal honestly: no grant shows **No selling-organization workspace is assigned to your role.**; `401` shows **Sign in to view the selling-organization timeline.**; `403` shows **Your role does not include access to this selling-organization workspace.**; a failed load shows **Could not load the customer timeline. Try again.**; an empty timeline shows **No commercial events recorded yet.** The account drawer uses **You do not have access to this selling-organization timeline.** for a denied account timeline. Responses from an older provider or customer selection are ignored so a slow request cannot overwrite the current selection.

When the server marks synchronization incomplete (open review items, or pending, failed or review events) and the grant includes retry capability, the panel shows an **Audit reason** field and **Retry sync** button. A reason of at least four characters is required. `POST /api/xrm/provider-timeline/retry` records an audited safe projection retry (it does not rerun payments or provisioning), resolves review items whose event is processed, and reloads the panel; success announces **Retry queued for the authorized sync worker.** and failure announces **Retry could not be queued. Try again.** The account drawer exposes the same retry action. The endpoint contract, role scopes and response fields are in the [XRM API reference](../../08-rest-api-tools/crm-api.md#selling-organization-timeline-4238).

## Historical proposals and contracts

The **Historical** tab under **Research** imports past proposals and contracts from a Drive inventory. Paste the inventory JSON or use **Load JSON file**, optionally set the **Drive archive bucket** (default `gbarchive`), and choose **Preview import** or **Import now**. Both actions call `POST /api/xrm/historical/import`; preview refuses to write, and import applies the inventory in one transaction.

An inventory entry is recognized when its normalized Drive path follows `Clients/<account>/Proposals/...` or `Clients/<account>/Contracts/...`; an optional year segment is inferred from the path, and `client`, `year` and `kind` metadata override the path when supplied. Non-matching paths are reported under **Unmatched paths**, repeated normalized paths under **Duplicate paths**, and `restricted`, `confidential`, `private`, `personal` or `secret` documents under **Confidential files** and flagged on the imported record. The report also lists scanned, planned, imported and already-imported counts, errors, and every imported record's account, deal and archive-attachment IDs.

Apply finds or creates the branch account, then creates a deal whose `source` is `historical_import`. The deal keeps the document metadata in `custom_fields` (import key, original and archive paths, archive bucket, client, year, document kind, MIME type, size, author, date, version, confidentiality, summary, amount, currency, services, segment, status and lost reason), maps `won`/`signed`/`accepted`/`approved` to a won deal with a close timestamp, `lost`/`declined`/`rejected` to a lost deal, and everything else to an open proposal. It also writes a `historical_import` activity to the deal timeline using the document date when present, an `xrm_attachments` row pointing at the Drive archive object, and an `xrm_links` row (`deal` → `attachment`, relation `historical_source`).

Deterministic IDs are derived from the branch and normalized path, and existing `historical_import_key` records are counted as already imported, so retrying the same inventory never duplicates accounts, deals, attachments, links or timeline entries. Every read and write is scoped to the caller's branch; an unauthorized branch is refused with `403` and a branch without tenant context with `409`.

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
| `/api/xrm/provider-timeline` | GET | Selling-organization customer timeline, event counts and review items |
| `/api/xrm/provider-timeline/retry` | POST | Queue an audited safe projection retry |
| `/api/xrm/accounts/:id/saas-activity` | GET | Account-scoped customer timeline for a provider-owned account |
| `/api/xrm/historical/import` | POST | Preview or apply a deterministic historical proposal/contract inventory |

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
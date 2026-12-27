# Billing 🟡 PREVIEW - Invoices, Payments & Quotes

> **Manage your financial transactions from quote to payment**


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/billing-screen.svg" alt="Billing Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Billing is your complete invoicing solution following Microsoft Dynamics nomenclature. Create quotes for opportunities, convert them to invoices, and track payments through to completion.

---

## Key Concepts (Dynamics Nomenclature)

| Entity | Description |
|--------|-------------|
| **Quote** | Price quotation sent to prospect/customer |
| **Invoice** | Bill sent to customer for payment |
| **Payment** | Payment received against an invoice |

### Entity Flow

```
Quote ──(accept)──► Invoice ──(pay)──► Payment
```

---

## Features

### Default Dates

The invoice date, payment date and quote date default to today in the billing
time zone; the invoice due date and the quote valid-until date default to 30
calendar days later. The zone is the suite time zone preference
(`gb-timezone`) when the operator selected one, otherwise the browser's local
zone. The forms fill empty inputs only: a date the operator typed is never
rewritten when line items are recalculated.

### Invoices Management

Track all your billing documents:

- **Invoice Number** - Unique identifier
- **Account** - Customer being billed
- **Date** - Invoice creation date
- **Due Date** - Payment deadline
- **Amount** - Total invoice value
- **Status** - Draft, Sent, Paid, Overdue, Cancelled

### Invoice Statuses

| Status | Description |
|--------|-------------|
| **Draft** | Invoice being prepared, not yet sent |
| **Sent** | Invoice delivered to customer |
| **Paid** | Payment received in full |
| **Overdue** | Past due date, unpaid |
| **Cancelled** | Invoice voided |

### Payments

Record and track incoming payments:

- **Payment ID** - Unique identifier
- **Invoice** - Associated invoice
- **Account** - Paying customer
- **Date** - Payment received date
- **Amount** - Payment amount
- **Method** - Payment method used

Recording a payment against an invoice is one transaction on the server: the
invoice row is locked, the payment, allocation and invoice balance move
together, and the response is stored under the submission's operation key. An
identical retry returns the committed receipt; reusing the key or an external
reference with another invoice, amount or currency is refused. Zero, negative,
non-cent, foreign-currency, wrong-branch and voided-invoice requests make no
financial changes, and excess allocations are declined after rereading the
locked balance. Unallocated payments keep their separate workflow.

The balance panel sends the operation key and the invoice revision it showed.
When the server answers with a stale revision, the panel refreshes the balance,
shows the new amount and requires a new confirmation instead of reporting
success. Each applied payment can be reversed from the payment history; the
reversal restores the invoice balance, marks the payment and allocation as
reversed, and keeps a linked `billing_payment_reversals` audit record.

### Payment Methods

| Method | Description |
|--------|-------------|
| **Bank Transfer** | Wire/ACH transfer |
| **Credit Card** | Card payment |
| **PIX** | Brazilian instant payment |
| **Boleto** | Brazilian bank slip |
| **Cash** | Cash payment |

### Imported Bank Credit Review

Opening the invoice balance panel also lists eligible posted incoming credits
from the workspace bank feed in the invoice currency. Each candidate shows the
masked account, booking date, amount and currency, safe payer reference and
remaining amount. Selecting one previews the allocation and the exact
outstanding balance before and after confirmation.

Nothing is applied when the panel opens, when a preview runs, or when the
review is cancelled. Confirmation revalidates the branch, account status,
invoice revision, credit posting status, currency and open balance inside one
transaction and records the reviewer, reason and allocation. A double click or
retried response returns the same allocation through its idempotency key. When
an existing manual or checkout payment already carries the credit reference,
confirmation links that payment as evidence without posting revenue or reducing
the balance again. A later bank correction keeps the allocation and raises a
reviewable discrepancy. Provider setup remains in Integrations → Explore →
Banking.

Rollback of this feature is the `6.10.4-billing-credit-review` down migration:
it removes only the review and discrepancy tables while preserving invoices,
payments, allocations and reversals.

### Plan Entitlements

An organization's plan is resolved from the explicit `plan_key` on its active
or trialing `billing_recurring` contract: `free`, `shared` (also accepted as
`standard`) or `private-cloud` (with its normalized aliases). The contract
description and amount are ignored for plan identity. A missing or unknown key
fails closed and is recorded in `entitlement_plan_review` for review; the
migration backfills only unambiguous descriptions and leaves ambiguous or
unknown rows unset.

Five resource families are governed by the plan catalog limits
(`default_product_config`): bots, users, workspaces, apps and knowledge-base
documents. Workspaces follow the bot/workspace allowance; users count
organization memberships plus pending unexpired invitations; apps count active
generated apps; knowledge-base documents count non-trashed `kb`/`gbkb` drive
files. Creation and invitation paths enforce the limit inside a transaction
holding a per-organization/resource advisory lock, so concurrent last-slot
requests serialize. Directory user creation preflights the limit before
provisioning the external identity.

An over-limit creation returns `402 Payment Required` with an actionable
message naming the plan, limit, current and pending counts and the upgrade path
`/cloud/plans?plan=shared`. A missing or unknown plan key, or a mapping conflict
such as a duplicate pending invitation, returns `409 Conflict`. Existing usage
above a limit is grandfathered in `organization_entitlement_overages`; it is not
deleted, and further growth remains refused because the current count is already
at or above the limit. While the billing feature is enabled, a background job
runs at boot and every 15 minutes, recomputing every organization idempotently:
it upserts grandfathered overages, records unresolved contracts in
`entitlement_plan_review` and clears rows that are no longer over limit or no
longer unresolved. No admin route is required to run it.

### Seller Reconciliation

The **Reconciliation** tab works on the authenticated seller branch. Filters set
**From**, **To** and an optional three-letter **Currency**; **Check
reconciliation** loads the report and queue. The report computes, per seller
branch and currency:

```
opening + invoices - credits - payments + returned payments = closing
```

The opening balance is the ledger total before the selected start, and the end
bound is exclusive. Each currency section shows Opening, Invoices, Credits,
Payments, Returned payments, Closing, a Balanced / Check ledger state, and
counts of invoices, credits, payments, refunds and unmatched events. The ledger
endpoint also returns the individual entries; **Export CSV** and **Ledger PDF**
carry the same balanced totals and sign convention.

Unmatched provider events appear under **Unmatched events**; selecting one shows
its detail, **Audit history** and postings. **Save correction** requires an audit
reason and a target invoice and/or subscription in the same seller branch and
currency (the invoice must not be void) and marks the event `retryable`.
**Hold for review** keeps it in `needs_review`. **Retry posting** is allowed only
for a corrected `retryable` event; it records one reconciliation posting and
audit entry, never a processor charge and never a mutation of
`billing_payments`. Retrying an already applied event creates no second posting;
a stale failure against a settled or refunded invoice is ignored without
changing it; a refund cannot exceed the invoice's net paid amount; wrong seller,
currency or subscription scope is refused. An idempotency key replays the same
result, and reusing it for another event returns `409 Conflict`. Mutation
endpoints require a billing role and a non-empty reason.

Reads and writes are scoped to the authenticated seller branch. Requesting
another seller, merchant, branch or organization returns `403 Forbidden`; an
event outside the branch returns `404`. Period bounds accept `YYYY-MM-DD` or
RFC3339 timestamps and must have the start before the end. The events endpoint
stores a test-mode provider event in `needs_review` with no financial effect,
deduplicated by processor, environment, settlement account and external event
id; the same id in another seller scope is a `409 Conflict`.

### Quotes

Create proposals for potential deals:

- **Quote Number** - Unique identifier
- **Account** - Customer receiving quote
- **Opportunity** - Associated sales opportunity
- **Date** - Quote creation date
- **Valid Until** - Expiration date
- **Amount** - Total quoted value
- **Status** - Draft, Sent, Accepted, Rejected, Expired

---

## Summary Dashboard

Real-time financial metrics:

| Metric | Description |
|--------|-------------|
| **Pending** | Total value of unpaid invoices |
| **Overdue** | Total value past due date |
| **Paid This Month** | Payments received this month |
| **Revenue This Month** | Total revenue for current month |

---

## Navigation Tabs

| Tab | View |
|-----|------|
| **Invoices** | All invoice records |
| **Payments** | Payment history |
| **Quotes** | Price quotations |
| **Reconciliation** | Seller/currency ledger, unmatched event queue, review and exports |

---

## API Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/billing/invoices` | GET | List invoices with filters |
| `/api/billing/invoices` | POST | Create new invoice |
| `/api/billing/invoices/:id` | GET | Get invoice details |
| `/api/billing/invoices/:id` | PUT | Update invoice |
| `/api/billing/invoices/:id/send` | POST | Mark invoice as sent |
| `/api/billing/invoices/:id/cancel` | POST | Cancel invoice |
| `/api/billing/invoices/:id/credit-review` | GET | Preview imported bank credits and receipt trace |
| `/api/billing/invoices/:id/credit-review/preview` | POST | Preview one allocation without writing |
| `/api/billing/invoices/:id/credit-review/confirm` | POST | Atomically confirm an allocation |
| `/api/billing/invoices/:id/credit-review/dismiss` | POST | Dismiss a suggested match |
| `/api/billing/invoices/:id/credit-review/cancel` | POST | Cancel the review without writing |
| `/api/billing/invoices/:id/credit-review/discrepancies/:discrepancy_id/resolve` | POST | Record a correction decision |
| `/api/billing/invoices/export` | GET | Export invoices |
| `/api/billing/payments` | GET | List payments |
| `/api/billing/payments` | POST | Record new payment atomically with an operation key |
| `/api/billing/payments/:id/reverse` | POST | Reverse a payment and restore the invoice balance |
| `/api/billing/quotes` | GET | List quotes |
| `/api/billing/quotes` | POST | Create new quote |
| `/api/billing/quotes/:id/accept` | POST | Convert quote to invoice |
| `/api/billing/search` | GET | Search billing records |
| `/api/billing/stats/*` | GET | Get billing statistics |
| `/api/billing/reconciliation` | GET | Seller/currency reconciliation report (aliases `/summary`, `/saas/reconciliation`, `/saas/reconciliation/summary`, `/saas-reconciliation`) |
| `/api/billing/reconciliation/ledger` | GET | Reconciliation report with individual ledger entries |
| `/api/billing/reconciliation/queue` | GET | List unmatched events in the seller scope (`state`, `currency`, `limit`) |
| `/api/billing/reconciliation/queue/:id` | GET | One event with audit history and postings |
| `/api/billing/reconciliation/queue/:id/review` | POST | Save a correction or hold the event for review |
| `/api/billing/reconciliation/queue/:id/retry` | POST | Idempotent reconciliation posting retry |
| `/api/billing/reconciliation/events` | POST | Record a test-mode unmatched provider event with no financial effect |
| `/api/billing/reconciliation/export` | GET | Export the balanced reconciliation CSV |
| `/api/billing/reconciliation/ledger.pdf` | GET | Export the balanced ledger PDF |

---

## @ Mentions in Chat

Reference billing entities directly in chat:

| Mention | Example |
|---------|---------|
| `@invoice:` | @invoice:INV-2024-001 |

Hover over a mention to see invoice details. Click to navigate to the record.

---

## Filtering Options

### Invoice Filters

| Filter | Options |
|--------|---------|
| **Status** | All, Draft, Sent, Paid, Overdue, Cancelled |
| **Period** | All Time, This Month, This Quarter, This Year |

### Payment Filters

| Filter | Options |
|--------|---------|
| **Method** | All Methods, Bank Transfer, Credit Card, PIX, Boleto, Cash |

### Quote Filters

| Filter | Options |
|--------|---------|
| **Status** | All, Draft, Sent, Accepted, Rejected, Expired |

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `N` | New invoice (when in Billing) |
| `Escape` | Close modal |
| `/` | Focus search |

---

## Integration with CRM

Billing integrates seamlessly with CRM:

1. **Quote from Opportunity** - Create quotes linked to opportunities
2. **Convert on Win** - When opportunity is won, convert quote to invoice
3. **Account Linking** - Invoices automatically linked to customer accounts

---

## Best Practices

### Invoice Management

1. **Send promptly** - Issue invoices immediately after delivery
2. **Set clear terms** - Include payment terms and due dates
3. **Follow up** - Track overdue invoices proactively

### Payment Tracking

1. **Record immediately** - Log payments as soon as received
2. **Match correctly** - Ensure payments match the right invoices
3. **Reconcile regularly** - Review payment records weekly

### Quote Management

1. **Include details** - List all line items with descriptions
2. **Set expiration** - Use reasonable validity periods
3. **Follow up** - Check on pending quotes before expiration

---

## Reports

Available in Analytics:

| Report | Description |
|--------|-------------|
| **Revenue Summary** | Total revenue over time |
| **Aging Report** | Overdue invoices by age |
| **Payment History** | Payments received over time |
| **Monthly Revenue** | Month-over-month comparison |
| **Receipt trace** | Confirmed receipts linked to bank credit review, payment, invoice and ERP projection |

Payments, invoice balances and the receipt trace distinguish received, applied,
outstanding, unresolved and reversed amounts in words. Imported bank deposits,
pending credits and dismissed candidates never count as confirmed collections.
A receipt without a supported ERP mapping stays explicitly unposted; no synthetic
ERP entry is created.

---

## See Also

- [CRM](./crm.md) — Link invoices to accounts and opportunities
- [Products](./products.md) — Add products to invoices and quotes
- [Analytics](./analytics.md) — Billing reports and dashboards
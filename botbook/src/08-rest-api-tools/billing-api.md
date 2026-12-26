# Billing API 🟡 BETA

> **The HTTP contract behind the Billing app.** `botbilling` serves three
> surfaces under one feature: a JSON invoice/quote/payment API, HTML fragments
> for the Billing app, and an admin page API. The route list is generated from
> the routers — [API / billing](./generated/api-billing.md) — and this page
> explains the bodies, the answers, the tenant scope and the handlers that are
> stubs.

The earlier version of this page described a different product: `inv_001` /
`cust_001` string ids, pagination envelopes (`total`, `page`, `limit`), a
`tax_rate_id`/`tax_rate_name` catalogue, `PUT …/send` taking `email` and
`message`, `…/void` taking a `reason`, quote acceptance generating an invoice,
and per-operation rate limits. None of it exists. Billing has no `inv_` prefix:
ids are UUIDs, every list is a bare JSON array, and `send` writes a timestamp
without sending mail.

## Table of Contents

- [Mount and feature](#mount-and-feature)
  - [Default-branch fallback](#default-branch-fallback)
- [Authentication](#authentication)
- [JSON API — 15 routes](#json-api--15-routes)
  - [List parameters](#list-parameters)
  - [`BillingInvoice`](#billinginvoice)
  - [Create an invoice](#create-an-invoice)
  - [Update an invoice](#update-an-invoice)
  - [Send and void](#send-and-void)
  - [Delete](#delete)
  - [Record a payment](#record-a-payment)
  - [Quotes](#quotes)
  - [Stats, tax rates and recurring](#stats-tax-rates-and-recurring)
- [HTML fragments — the Billing app](#html-fragments--the-billing-app)
  - [Subscription lifecycle is HTML/JSON, not a plan engine](#subscription-lifecycle-is-htmljson-not-a-plan-engine)
- [Admin page fragments](#admin-page-fragments)
- [ERP fragments](#erp-fragments)
- [Errors](#errors)
- [Not present](#not-present)

## Mount and feature

| Item | Value | Source |
|---|---|---|
| Cargo feature | `billing` (in `all-apps`, so on by default) | `botserver/Cargo.toml:98,288` |
| Router | `make_billing_router` under `#[cfg(feature = "billing")]` | `botserver/src/main_module/routes/feature_routers/resolve_default_bot_id.rs:280-314` |
| Crate | `botserver/crates/botbilling/` | — |

`make_billing_router` merges four routers: `billing_ui::configure_billing_routes`
(16 HTML/CSV routes), `billing_admin::configure_admin_billing_routes` (16 routes,
mixed HTML/JSON/CSV), `erp_ui::configure_erp_ui_routes` (6 HTML fragments) and
`api::configure_billing_api_routes` (15 JSON routes).

### Default-branch fallback

Every handler resolves the branch from the caller's JWT (`crate::scope::
branch_from_jwt`) and, when the token names no branch, falls back to
`get_bot_context`. The closure passed to `BillingApiState` selects
`bots WHERE is_default_for_branch = TRUE ORDER BY created_at ASC LIMIT 1` and
uses that row's `branch_id`, or the nil UUID when no bot qualifies
(`resolve_default_bot_id.rs:286-310`). All four routers share the same state, so
the fallback is identical across surfaces.

Per-operation limits do not exist; the global governor
(100 req/s) is the only throttle (`botserver/src/main_module/server/
run_axum_server.rs:136-137`).

## Authentication

There is no handler-level auth: the JSON API inherits the session middleware,
and `billing` has no anonymous routes. The RBAC matrix grants reads to every
authenticated tenant user and restricts invoice, payment and quote writes to
`Admin`/`SuperAdmin` (`botsecurity-auth/src/rbac_middleware/routes_user/
rest_routes.rs:118-132`). The earlier page's `admin`/`billing_admin` gate on void
and delete is therefore right in effect, but it comes from the route matrix, not
from the handler.

## JSON API — 15 routes

`botserver/crates/botbilling/src/api/accept_quote.rs:248-264`.

| Method | Path | Handler | Answer |
|---|---|---|---|
| GET | `/api/billing/invoices` | `list_invoices` | `BillingInvoice[]` |
| POST | `/api/billing/invoices` | `create_invoice` | `BillingInvoice` |
| GET | `/api/billing/invoices/overdue` | `list_overdue_invoices` | `BillingInvoice[]` |
| GET | `/api/billing/invoices/:id` | `get_invoice` | `{invoice, items}` |
| PUT | `/api/billing/invoices/:id` | `update_invoice` | `BillingInvoice` |
| DELETE | `/api/billing/invoices/:id` | `delete_invoice` | `204` |
| PUT | `/api/billing/invoices/:id/send` | `send_invoice` | `BillingInvoice` |
| PUT | `/api/billing/invoices/:id/void` | `void_invoice` | `BillingInvoice` |
| GET | `/api/billing/payments` | `list_payments` | `BillingPayment[]` |
| POST | `/api/billing/payments` | `record_payment` | `BillingPayment` |
| GET | `/api/billing/payments/:id` | `get_payment` | `BillingPayment` |
| GET | `/api/billing/quotes` | `list_quotes` | `BillingQuote[]` |
| POST | `/api/billing/quotes` | `create_quote` | `BillingQuote` |
| GET | `/api/billing/quotes/:id` | `get_quote` | `{quote, items}` |
| DELETE | `/api/billing/quotes/:id` | `delete_quote` | `204` |
| PUT | `/api/billing/quotes/:id/accept` | `accept_quote` | `BillingQuote` |
| PUT | `/api/billing/quotes/:id/reject` | `reject_quote` | `BillingQuote` |
| GET | `/api/billing/stats` | `get_billing_stats` | `BillingStats` |
| GET | `/api/billing/tax-rates` | `list_tax_rates` | `BillingTaxRate[]` |
| GET | `/api/billing/recurring` | `list_recurring` | `BillingRecurring[]` |

The generated page lists 65 rows for the same family. It expands every path over
`GET/POST/PUT/DELETE` rather than the verbs each route registers, and it
attributes the admin routers to `billing_admin/bd_to_f64.rs` because that file
builds the router.

### List parameters

All three list handlers take the same `ListQuery`
(`api_models.rs:242-251`):

| Parameter | Type | Used | Source |
|---|---|---|---|
| `search` | string | invoices, quotes (`ilike` on number/customer name) | `create_invoice.rs:146-153`, `record_payment.rs:275-282` |
| `status` | string | yes; `all` means no filter | `create_invoice.rs:136-140` |
| `customer_id` | UUID | invoices only | `create_invoice.rs:142-144` |
| `from_date` | string | **parsed and ignored** | not read by any handler |
| `to_date` | string | **parsed and ignored** | same |
| `limit` | integer | default 50 | `create_invoice.rs:129` |
| `offset` | integer | default 0 | `create_invoice.rs:130` |

There is no envelope and no total count: the response is the array. Payments
accept only `status`, `limit` and `offset`.

### `BillingInvoice`

`api_models.rs:14-46`.

| Field | Type | Note |
|---|---|---|
| `id`, `org_id`, `bot_id`, `branch_id` | UUID | `org_id` carries the **branch** id; the FK is `REFERENCES branches(id)` (`create_invoice.rs:20-24`) |
| `invoice_number` | string | `INV-000001`, from branch row count + 1 (`api_models.rs:280-287`) |
| `customer_id` | UUID? | optional |
| `customer_name` | string | **not optional**; defaults to `""` |
| `customer_email`, `customer_address`, `notes`, `terms`, `footer` | string? | |
| `status` | string | stored values: `draft`, `sent`, `partial`, `paid`, `voided` |
| `issue_date`, `due_date` | date | `YYYY-MM-DD` on the wire |
| `subtotal`, `tax_rate`, `tax_amount`, `discount_percent`, `discount_amount`, `total`, `amount_paid`, `amount_due` | decimal | `tax_rate`/`discount_percent` are percentages |
| `currency` | string | default `USD` (`create_invoice.rs:65`) |
| `paid_at`, `sent_at`, `voided_at` | timestamp? | |
| `created_at`, `updated_at` | timestamp | |

`overdue` is not a stored status: `GET /invoices/overdue` filters
`status <> 'paid' AND status <> 'voided' AND due_date < today`
(`accept_quote.rs:195-202`), and `BillingStats.overdue_count` counts the same
rows (`:126-137`).

### Create an invoice

`POST /api/billing/invoices` body `CreateInvoiceRequest`
(`api_models.rs:177-201`):

| Field | Type | Default |
|---|---|---|
| `customer_name`, `customer_email`, `customer_address` | string | `""` / null |
| `customer_id` | UUID | null |
| `issue_date`, `due_date` | `YYYY-MM-DD` | today / issue+30d (`create_invoice.rs:29-37`) |
| `tax_rate`, `discount_percent` | number (percent) | 0 |
| `currency` | string | `USD` |
| `notes`, `terms` | string | null |
| `items` | `InvoiceItemRequest[]` | empty |

`InvoiceItemRequest`: `description` (string, required), `quantity` (number),
`unit_price` (number), `discount_percent`?, `tax_rate`?, `product_id`?.
Totals: each line `quantity × unit_price` minus its own discount; the header
discount applies to the subtotal, then tax applies to the discounted subtotal
(`create_invoice.rs:42-53`). Items are inserted with `sort_order = index`.

Validation is absent: a negative quantity, a missing `customer_name` or an
unparseable date is accepted, and the date falls back to the default.

### Update an invoice

`PUT /api/billing/invoices/:id` accepts `customer_name`, `customer_email`,
`customer_address`, `due_date`, `tax_rate`, `discount_percent`, `notes`,
`terms` (`api_models.rs:203-213`) but the handler writes only `customer_name`,
`customer_email`, `notes` and `updated_at`
(`create_invoice.rs:191-238`). The other five fields are silently ignored —
including `due_date` and the two amounts, so a corrected total cannot be saved
through this route.

### Send and void

| Route | Effect | Does not |
|---|---|---|
| `PUT …/send` | `status = 'sent'`, `sent_at = now`, returns the row (`create_invoice.rs:239-268`) | send email; accept a recipient or message; require `draft` |
| `PUT …/void` | `status = 'voided'`, `voided_at = now`, returns the row (`:269-298`) | require a reason, or check the current status |

### Delete

`DELETE /api/billing/invoices/:id` and `…/quotes/:id` answer `204 No Content`
unconditionally: the `DELETE` is not row-checked, so an unknown or foreign id
also returns 204 (`create_invoice.rs:299-318`, `accept_quote.rs:75-97`). There
is no "only drafts can be deleted" rule, contrary to the earlier page.

### Record a payment

`POST /api/billing/payments` body `RecordPaymentRequest`
(`api_models.rs:216-242`):

| Field | Type | Note |
|---|---|---|
| `invoice_id` | UUID? | when present, the invoice is locked and re-totalled in one transaction |
| `amount` | number | required, positive, exact to two decimal places |
| `payment_method` | string | default `other` (`method` is accepted as an alias) |
| `payment_reference` | string? | `reference` alias; a reused reference on another invoice is a conflict |
| `currency` | string? | optional; must match the invoice currency when allocating |
| `operation_key` | string? | stable idempotency key (`idempotency_key` alias) |
| `expected_invoice_revision` | string? | optional stale-view revision check |
| `payer_name`, `payer_email`, `notes`, `reason` | string? | audit fields |

The handler resolves the verified branch and posting permission before reading
the invoice. It locks the invoice row, validates eligibility, positive exact
amount, currency and remaining due at commit time, then writes the payment,
allocation audit row, invoice balances/status/paid date and operation receipt in
one transaction. An identical retry returns the committed payment; reusing the
operation key with a different invoice, amount, currency or source is `409`.
Voided invoices, wrong branches, zero/negative or foreign-currency submissions
make no financial changes. `POST /api/billing/payments/:id/reverse` writes a
linked reversal record, restores the invoice outstanding balance and marks the
payment and allocation reversed without deleting the original audit trail.

### Quotes

`BillingQuote` mirrors the invoice header (`quote_number`, `valid_until`,
`accepted_at`, `rejected_at`, `converted_invoice_id`, `sent_at`) —
`api_models.rs:87-117`.

| Route | Effect |
|---|---|
| `POST /api/billing/quotes` | same body as create-invoice with `valid_until`; status `draft` (`record_payment.rs:141-249`) |
| `PUT …/accept` | status `accepted`, `accepted_at = now`; **no invoice is generated** despite `converted_invoice_id` existing (`accept_quote.rs:3-38`) |
| `PUT …/reject` | status `rejected`, `rejected_at = now`; no reason is stored (`accept_quote.rs:39-74`) |

### Stats, tax rates and recurring

`BillingStats` (`api_models.rs:253-266`):

| Field | Meaning |
|---|---|
| `total_revenue` | sum of `paid` invoices' `total` |
| `revenue_this_month` | same, restricted to the current month's `paid_at` |
| `pending_amount` | `amount_due` of every non-paid, non-voided invoice |
| `overdue_amount`, `overdue_count` | the same rows with `due_date < today` |
| `paid_this_month` | completed payments in the current month |
| `invoice_count`, `payment_count` | row counts for the branch |
| `invoiced_total` | every non-voided invoice, paid or not (#3077) |

`GET /tax-rates` returns active rates only, ordered by name, scoped to the
caller's branch (`accept_quote.rs:206-226`). `GET /recurring` returns
`status = 'active'` rows ordered by `next_invoice_date`
(`accept_quote.rs:227-247`). Neither paginates.

## HTML fragments — the Billing app

The app (`botui/ui/suite/billing/`) reads and writes these partials:

| Route | Fragment |
|---|---|
| `GET /api/ui/billing/invoices` | invoice table rows |
| `GET /api/ui/billing/payments` | payment table rows |
| `GET /api/ui/billing/quotes` | quote table rows |
| `GET /api/ui/billing/stats/pending` · `revenue-month` · `paid-month` · `overdue` | stat cards |
| `GET /api/ui/billing/search` | search results |
| `GET /api/ui/billing/dashboard/metrics` | dashboard cards |
| `GET /api/ui/billing/dashboard/spending-chart` | chart markup |
| `GET /api/ui/billing/dashboard/cost-breakdown` | breakdown markup |
| `GET /api/ui/billing/dashboard/quotas` | quota bars |
| `GET /api/ui/billing/invoices/export` | CSV download |
| `POST /api/ui/billing/subscription/upgrade` | plan change |
| `POST /api/ui/billing/subscription/cancel` | cancel |

`botbilling/src/billing_ui/html_escape.rs:20-35` also registers
`PUT /api/admin/billing/quotas` and `PUT /api/admin/billing/alerts`.

`GET /api/billing/invoices/export` (admin router) also returns CSV, with header
`invoice_number,customer,amount,status,issue_date`; the UI variant writes
`Invoice ID,Date,Amount,Status` (`billing_ui/handle_invoices_export.rs:36-53`).
Neither route streams: both build the whole string in memory.

### Subscription lifecycle is HTML/JSON, not a plan engine

| Route | Body | Answer |
|---|---|---|
| `POST /api/billing/subscription/upgrade` | `{plan_id?}` | `{success, plan}` — one `UPDATE billing_recurring SET plan_name, status='active'` (`billing_admin/handle_subscription_upgrade.rs:3-24`) |
| `POST /api/billing/subscription/cancel` | `{reason?}` | `{success:true}`; `reason` is discarded, `cancelled_at` written |
| `POST /api/billing/upgrade` · `pause` · `cancel` · `accept-offer` | form/JSON | redirect or JSON stub on the same `billing_recurring` row |
| `GET /api/billing/invoices/unpaid` | — | `<option>` list for the payment form (`billing_admin/bd_to_f64.rs:29`) |

There is no plan catalogue, proration or Stripe call in this family: Stripe lives
in `botbilling/src/stripe_integration/` and is reached from the cloud router, not
from `/api/billing`.

## Admin page fragments

`botbilling/src/billing_admin/bd_to_f64.rs:15-33`:

| Route | Answer |
|---|---|
| `GET /api/billing/usage` | HTML: messages 30 d, storage GB, API calls 24 h, bot count |
| `GET /api/billing/payment-methods` | HTML: top five methods from `billing_payments` |
| `GET /api/billing/address` | HTML: last `billing_recurring` customer |
| `GET /api/ui/billing/invoices/admin` | HTML rows, 12 newest |
| `GET /api/billing/retention-offers` | static HTML offers |
| `GET /api/ui/billing/dashboard/alerts` · `bot-usage` · `recent-invoices` | dashboard panels |

`handle_usage` and `handle_payment_methods` swallow every SQL error and render
an empty fragment. `handle_address` reads the newest recurring row regardless of
branch.

## ERP fragments

`GET /api/ui/billing/{inventory,gl/accounts,gl/balance-sheet,gl/income-statement,
procurement,procurement/orders}` render from real tables, scoped by `bot_id`
resolved from the caller's branch (`erp_ui.rs:22-58`):

| Fragment | Table |
|---|---|
| inventory | `inventory_items` |
| procurement and orders | `purchase_orders` (`orders` is an alias of `procurement`) |
| GL accounts | `gl_accounts` |
| balance sheet, income statement | `gl_accounts` aggregates |

The earlier page named `erp_inventory`, `erp_procurement` and
`gl_journal_entries`; those tables are not queried by this crate.

## Errors

JSON routes answer `(StatusCode, String)`, so the body is a bare JSON string,
not `{"error": …}` — except the admin subscription handlers, which answer
`{"success":false,"error":…}`. `create_invoice` is the only handler that
sanitises its 500s (`botsecurity_core::error_sanitizer::log_and_sanitize_tuple`);
the rest format the Diesel error into the body.

| Situation | Status |
|---|---|
| List/create/update/send/void/stats | 200 |
| Unknown or foreign id on GET/PUT | 404 `"Invoice not found"` / `"Quote not found"` |
| DELETE (any id) | 204 |
| Pool or SQL failure | 500 with the formatted error |

## Not present

| Claimed by the earlier page | Reality |
|---|---|
| `inv_001`, `cust_001`, `tax_001` string ids | UUIDs |
| `total`, `page`, `limit` envelope | bare array; `limit`/`offset` only |
| `from`/`to` date filters | fields exist in `ListQuery`, never read |
| `tax_rate_id` / `tax_rate_name` on invoices | one numeric `tax_rate` percent on the header |
| `currency` default `BRL` | `USD` |
| `items` with `unit` and computed `total` per line | no `unit`; the line total is `amount`, not `total` |
| `PUT …/send` with `email` and `message` | neither field exists; no mail is sent |
| `PUT …/void` with `reason` | no field; no reason stored |
| `PUT …/accept` with `generate_invoice` | no field; no invoice generated |
| `PUT …/reject` with `reason` | no field; not stored |
| Paginated payments with `invoice_id` filter and `total_amount` | no `invoice_id` filter, no totals |
| `GET /api/billing/stats?period=` | no parameter; fixed month/current-year windows |
| Per-operation quotas (100/h create…) | only the global limiter |
| `201`, `403`, `409` responses | none of these routes return them |
| ERP tables `erp_inventory`, `erp_procurement`, `gl_journal_entries` | `inventory_items`, `purchase_orders`, `gl_accounts` |

## Related

- [API / billing](./generated/api-billing.md) — generated route table (verb-expanded)
- [API / erp](./generated/api-erp.md) — the ERP app's own routes
- [API / products](./generated/api-products.md) — product catalogue and price lists
- [Reports API](./generated/api-reports.md) — `/api/reports/billing/*` revenue, aging and payments
- [Billing app](../07-user-interface/apps/billing.md) — the screens that consume these fragments

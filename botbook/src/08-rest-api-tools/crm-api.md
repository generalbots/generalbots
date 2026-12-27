# XRM API (formerly CRM) 🟡 BETA

> **The HTTP contract behind the XRM (Sales) app.** The route list is generated
> from the router — [API / xrm](./generated/api-xrm.md) — and this page documents
> the bodies, answers and record model. The pre-#3329 `/api/crm/*` prefix is a
> `410 Gone` tombstone that names the canonical `/api/xrm/*` path.

The code is `botserver/crates/botxrm/` (contacts, accounts, leads, deals,
opportunities, activities, pipeline stages, audit), `botserver/crates/botmarketing/`
(campaigns, lists, templates), `botserver/crates/botemail/` (contact lookup) and
`botserver/crates/botsales/` (quotes and orders, mounted under the same prefix).
There is no `botcrm` crate. Every route is mounted by
`configure_all_routes()` in `botserver/crates/botxrm/src/routes.rs` plus the
feature routers merged by
`botserver/src/main_module/routes/feature_merge_office/api_surfaces.rs`.
`/api/sales/*` is retired: it answers `410 Gone` with a `canonical` hint
(`botserver/crates/botxrm/src/routes_sales.rs`).

> **The generated page over-reports methods.** `scripts/gen_api_reference.py`
> reads every verb in the 400 characters after a `.route(` call
> (`scripts/gen_api_reference.py:113-116`), so adjacent registrations lend their
> methods to the path above. The table in `routes.rs` is authoritative.

## Table of Contents

- [Identity and tenant scope](#identity-and-tenant-scope)
- [Record model](#record-model)
- [Response conventions](#response-conventions)
- [Contacts](#contacts)
- [Accounts](#accounts)
- [Leads](#leads)
- [Opportunities and deals](#opportunities-and-deals)
- [Activities](#activities)
- [Pipeline stages](#pipeline-stages)
- [Statistics](#statistics)
- [Dashboard fragments](#dashboard-fragments)
- [Audit trail](#audit-trail)
- [Quotes and orders](#quotes-and-orders)
- [Not mounted](#not-mounted)
- [Revenue attribution (#2548)](#revenue-attribution-2548)
  - [Aggregate report query parameters](#aggregate-report-query-parameters)
  - [Honest-number semantics](#honest-number-semantics)
  - [Data-quality notes](#data-quality-notes)
- [Selling-organization timeline (#4238)](#selling-organization-timeline-4238)
- [See also](#see-also)

## Identity and tenant scope

Every handler resolves the branch from the bearer token
(`crate::scope::branch_from_jwt`) and falls back to the bot context of the
process when no token claim is present. A record from another branch is never
returned: a foreign id answers `404`, not an empty list.

Destructive operations are additionally gated by
`botserver/crates/botcontacts/src/authz.rs:96-117`: an admin (exact admin group
name, or `users.is_admin`) may act on any record of the branch; a plain user may
act only on records they own or on unowned rows (`owner_id IS NULL`); everything
else is `403` with a plain-text body.

## Record model

Leads, deals and opportunities are **the same table**, `crm_deals`. The route
prefix only decides which fields the caller sends and how the row is classified:

| Entity | Table | Routes operate on |
|---|---|---|
| Contact | `crm_contacts` | `/api/xrm/contacts*` |
| Account | `crm_accounts` | `/api/xrm/accounts*` |
| Lead | `crm_deals` (no `lead_id`, a lead stage) | `/api/xrm/leads*` |
| Deal | `crm_deals` | `/api/xrm/deals*` |
| Opportunity | `crm_deals` (advanced stage, or `lead_id` set) | `/api/xrm/opportunities*` |
| Pipeline stage | `crm_pipeline_stages` | `/api/xrm/pipeline/stages*` |
| Activity | `crm_activities` | `/api/xrm/activities*` |
| Audit row | `crm_audit_logs` | `/api/xrm/audit` |

The classification is a fixed list, not a query on `won`:
`LEAD_STAGES = ["new", "lead", "contacted"]` and
`OPPORTUNITY_STAGES = ["qualification", "qualified", "proposal", "negotiation"]`
(`botserver/crates/botcontacts/src/models.rs:361-383`). A deal with no stage
counts as a lead. The `crm_opportunities` Diesel model exists but no handler
reads it; the opportunity routes create and return `CrmDeal` rows.

## Response conventions

| Situation | Answer |
|---|---|
| Read or create a record | The resource JSON itself, no envelope |
| List | A bare array |
| A list that paginates | The same array; contacts, accounts, leads, opportunities and activities also send `X-Total-Count`, while `/api/xrm/deals` honours `limit`/`offset` without the header |
| Successful delete | `204 No Content`, no body |
| Validation failure | `400` and a **plain-text** message (`(StatusCode, String)`), not JSON |
| Record missing in this branch | `404` and a plain-text message |
| Owned by someone else | `403` and a plain-text message |
| Database failure | `500` and a plain-text message |

## Contacts

`botserver/crates/botcontacts/src/handlers/contacts.rs`.

| Method | Path | Body / query | Answer |
|---|---|---|---|
| GET | `/api/xrm/contacts` | `search`, `status`, `limit` (default 50), `offset` | `CrmContact[]` + `X-Total-Count` |
| POST | `/api/xrm/contacts` | `CreateContactRequest` | `CrmContact` |
| GET | `/api/xrm/contacts/:id` | — | `CrmContact` |
| PUT | `/api/xrm/contacts/:id` | `UpdateContactRequest` | `CrmContact` |
| DELETE | `/api/xrm/contacts/:id` | — | `204` |
| POST | `/api/xrm/contacts/bulk` | `{ids[], action, owner_id?}` | `{updated, deleted, failed[]}` |
| GET | `/api/xrm/contacts/export` | — | `text/csv` |
| POST | `/api/xrm/contacts/import` | CSV body, or JSON rows | `CsvImportReport` |

`CreateContactRequest` (`botserver/crates/botcontacts/src/requests.rs:6-20`) is
`first_name`, `last_name`, `email`, `phone`, `mobile`, `company`, `job_title`,
`source`, `tags[]`, `address_line1`, `city`, `state`, `postal_code`, `country`,
`notes` — all optional, and there is no `name` field. Two records cannot share
an e-mail inside a branch: a create whose lower-cased e-mail already exists
returns the existing row and writes an audit row with action
`create_deduplicated` (`handlers/contacts.rs:38-64`).

`UpdateContactRequest` adds `status`, `owner_id`, and the channel-consent flags
`consent_email`, `consent_sms`, `consent_whatsapp`. The flags are merged into
`custom_fields` as `consent_*` booleans; `false` is stored explicitly because it
means an opt-out (`handlers/contacts.rs:226-243`).

`CrmContact` is serialized from the table row
(`botserver/crates/botcontacts/src/models.rs:10-42`): `id`, `org_id`, `bot_id`,
`first_name`, `last_name`, `email`, `phone`, `mobile`, `company`, `job_title`,
`source`, `status`, `tags`, `custom_fields`, `address_line1`, `address_line2`,
`city`, `state`, `postal_code`, `country`, `notes`, `owner_id`, `created_at`,
`updated_at`, `branch_id`, `pass_hash`. There is no nested `activities` array and
no `account_id`: a contact is not linked to an account in this schema.

`POST /contacts/bulk` accepts only `owner` and `delete` and at most 500 ids
(`handlers/bulk_csv.rs:171-200`); `failed[]` lists the ids that matched no row in
the caller's branch.

## Accounts

`botserver/crates/botcontacts/src/handlers/accounts.rs`.

| Method | Path | Body / query | Answer |
|---|---|---|---|
| GET | `/api/xrm/accounts` | `search`, `limit`, `offset` | `CrmAccount[]` + `X-Total-Count` |
| POST | `/api/xrm/accounts` | `CreateAccountRequest` | `CrmAccount` |
| GET | `/api/xrm/accounts/:id` | — | `CrmAccount` |
| PUT | `/api/xrm/accounts/:id` | `UpdateAccountRequest` | `CrmAccount` |
| DELETE | `/api/xrm/accounts/:id` | — | `204`, or `409` while deals reference it |

`CreateAccountRequest` requires `name` and accepts `website`, `industry`,
`employees_count`, `phone`, `email`, `annual_revenue`, `address_line1`,
`address_line2`, `city`, `state`, `postal_code`, `country`, `description`,
`tags[]` (`botserver/crates/botcontacts/src/account_requests.rs:8-25`). There is
no `size` field. Create is idempotent on the display name and, since #3064, on
the website host: both return the existing row instead of inserting a duplicate.

`UpdateAccountRequest` is partial and adds `owner_id`; absent fields are left
untouched. `DELETE` answers `409` with the number of deals that still reference
the account (`handlers/accounts.rs:339-352`).

## Leads

`botserver/crates/botcontacts/src/handlers/deals.rs` and `lifecycle.rs`.

| Method | Path | Body / query | Answer |
|---|---|---|---|
| GET | `/api/xrm/leads` | `stage`, `search`, `source`, `department_id`, `limit`, `offset` | `CrmDeal[]` + `X-Total-Count` |
| POST | `/api/xrm/leads` | `CreateLeadForm` | `CrmDeal` |
| GET | `/api/xrm/leads/:id` | — | `CrmDeal` |
| PUT | `/api/xrm/leads/:id` | `UpdateLeadRequest` | `CrmDeal` |
| DELETE | `/api/xrm/leads/:id` | — | `204`, or `409` while it backs a conversion |
| PUT | `/api/xrm/leads/:id/stage` | **query** `?stage=` | `CrmDeal` |
| POST | `/api/xrm/leads/:id/convert` | no body | the created `CrmDeal` (opportunity) |
| POST | `/api/xrm/leads/bulk` | `{ids[], action, stage?, owner_id?}` | `{updated, deleted, failed[]}` |
| GET | `/api/xrm/leads/export` | same filters as the list | `text/csv`, capped at 50 000 rows |
| POST | `/api/xrm/leads/import` | CSV body, or JSON rows; `?dry_run=true` validates only | `CsvImportReport` |

`CreateLeadForm` contains the person **and** the deal in one payload: `title`,
`first_name`, `last_name`, `email`, `phone`, `company`, `job_title`, `source`,
`value`, `currency`, `description`, `lost_reason`
(`botserver/crates/botcontacts/src/requests.rs:222-243`). There is no `name`,
`score` or `owner` object.

`UpdateLeadRequest` is `title`, `value`, `stage`, `probability`,
`expected_close_date`, `description`, `lost_reason` — but only `title`, `stage`
and `lost_reason` are written field-by-field
(`handlers/lifecycle.rs:186-269`). A lead that already backs a converted
opportunity cannot be deleted: the answer is `409` with the dependent count
(`handlers/lifecycle.rs:51-60`).

`PUT /:id/stage` reads the stage from the **query string**, not the body. It also
stamps `probability` from `stage_probability()` and closes the row
(`closed_at`) for `won`, `lost` and `converted`.

`POST /:id/convert` takes no JSON: it inserts a new opportunity row at
`qualification` with `lead_id` pointing at the lead and returns that row.

The CSV report is `{imported, skipped_duplicates, errors: [[row, reason], …]}`
(`botserver/crates/botcontacts/src/bulk_types.rs:58-62`); the export writes the
header `title,first_name,last_name,email,phone,company,job_title,source,value,currency,stage`
(`handlers/csv_io.rs:66-68`).

## Opportunities and deals

`botserver/crates/botcontacts/src/handlers/opportunities.rs`,
`crm.rs` and `deals_mutate.rs`.

| Method | Path | Body / query | Answer |
|---|---|---|---|
| GET | `/api/xrm/opportunities` | `stage`, `search`, `source`, `department_id`, `limit`, `offset` | `CrmDeal[]` + `X-Total-Count` |
| POST | `/api/xrm/opportunities` | `CreateOpportunityRequest` | `CrmDeal` |
| GET | `/api/xrm/opportunities/:id` | — | `CrmDeal` |
| PUT | `/api/xrm/opportunities/:id` | `UpdateOpportunityRequest` | `CrmDeal` |
| DELETE | `/api/xrm/opportunities/:id` | — | `204` |
| POST | `/api/xrm/opportunities/:id/close` | `{won, actual_close_date?, lost_reason?}` | `CrmDeal` |
| GET | `/api/xrm/opportunities/:id/attachments` | — | `AttachmentRow[]` |
| POST | `/api/xrm/opportunities/:id/attachments` | `{name, path, mime?, size?}` | `AttachmentRow` |
| DELETE | `/api/xrm/opportunities/:id/attachments/:attachment_id` | — | `{"success": true}` |
| GET | `/api/xrm/deals` | `stage`, `search`, `status` (`open`/`closed`/`won`/`lost`), `owner_id`, `department_id`, `source`, `limit`, `offset` | `CrmDeal[]` |
| POST | `/api/xrm/deals` | `CreateDealRequest` | `CrmDeal` |
| GET | `/api/xrm/deals/:id` | — | `CrmDeal` |
| PUT | `/api/xrm/deals/:id` | `UpdateDealRequest` | `CrmDeal` |
| DELETE | `/api/xrm/deals/:id` | — | `204` |

`CreateOpportunityRequest` is `name` (required, non-blank), `lead_id`,
`account_id`, `contact_id`, `value`, `currency`, `stage`, `expected_close_date`
(`YYYY-MM-DD`), `description`. Defaults: stage `qualification`, currency `USD`,
probability from `stage_probability()`.

`CloseOpportunityRequest` is `{won: bool, actual_close_date?, lost_reason?}`.
`won: true` writes stage `won` and probability 100; `won: false` writes `lost`
and 0. The answer is the updated `CrmDeal` — there is no `outcome` enum, no
`actual_value` and no computed `cycle_days`.

`CreateDealRequest` requires `title` **or** `name` (otherwise `400`), and accepts
`contact_id`, `account_id`, `owner_id`, `department_id`, `value`, `currency`,
`stage`, `probability`, `source`, `expected_close_date`, `description`, `notes`,
`tags[]`. A `won`/`lost` stage sets `won` and `closed_at` at creation. Note that
`probability` is overwritten from `stage_probability()`, so a client-supplied
probability is not honoured (`handlers/crm.rs:118-170`).

`CrmDeal` (`botserver/crates/botcontacts/src/models.rs:89-124`) carries every
column of the table: `id`, `org_id`, `bot_id`, `contact_id`, `account_id`,
`am_id`, `owner_id`, `lead_id`, `title`, `name`, `description`, `value`,
`currency`, `stage_id`, `stage`, `probability`, `won`, `source`, `segment_id`,
`expected_close_date`, `actual_close_date`, `period`, `deal_date`, `closed_at`,
`created_at`, `updated_at`, `notes`, `tags`, `custom_fields`, `department_id`,
`lost_reason`, `branch_id`.

Attachments are registry rows, not bytes: a create accepts `path`, a key that
must start with `crm/<deal_id>/`, a `name` of at most 200 characters and a
declared size up to 100 MiB
(`botserver/crates/botcontacts/src/handlers/attachments.rs:20-68,127-195`).

## Activities

| Method | Path | Body / query | Answer |
|---|---|---|---|
| GET | `/api/xrm/activities` | `limit`, `offset` (no type/date filter) | `CrmActivity[]` + `X-Total-Count` |
| POST | `/api/xrm/activities` | `CreateActivityRequest` | `CrmActivity` |

`CreateActivityRequest` is `activity_type` (required string), `subject`,
`description`, `contact_id`, `lead_id`, `opportunity_id`, `account_id`,
`due_date`. There is no `scheduled_at`, `duration_seconds` or `outcome` field on
the request, although `CrmActivity` has `outcome` and `completed_at` columns.

## Pipeline stages

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/xrm/pipeline/stages` | — | `CrmPipelineStage[]` |
| POST | `/api/xrm/pipeline/stages` | `{name, stage_order?, probability?}` | `CrmPipelineStage` |
| PUT | `/api/xrm/pipeline/stages/:id` | partial stage | `CrmPipelineStage` |
| DELETE | `/api/xrm/pipeline/stages/:id` | — | `204`, or `409` while deals use the stage |

A branch starts with six seeded stages — `new` (10 %), `qualified` (25 %),
`proposal` (50 %), `negotiation` (75 %), `won` (100 %), `lost` (0 %) — created
idempotently by `seed_default_stages()` at crate bootstrap
(`botserver/crates/botcontacts/src/stages.rs:34-42,56-`). A stage name must be
1–60 characters, and the list is returned without the `{stages: …}` wrapper.
`color` exists on the row but neither create nor update accepts it, so it stays
null. The mutation routes are described as admin-only, yet `admin_headers()`
only checks that an `Authorization` header is present — the role itself is not
verified there (`stages.rs:130-136`).

## Statistics

`GET /api/xrm/stats` takes no query and answers `CrmStats`
(`botserver/crates/botcontacts/src/requests.rs:206-232`,
`handlers/crm.rs:210-334`):

| Field | Meaning |
|---|---|
| `total_contacts`, `total_accounts`, `total_campaigns` | Row counts in the branch |
| `total_leads` | Open deals (`closed_at IS NULL`) in a lead stage or with no stage |
| `total_opportunities` | Open deals in an advanced stage, or with `lead_id` set |
| `pipeline_value` | Sum of `value` over the same open set when every open deal uses one currency; `null` when currencies are mixed or a row lacks value/currency. `pipeline_value_groups` always lists the per-currency totals (`[{currency, amount}]`) |
| `avg_deal_value` | Open-deal average per currency (`pipeline_value_groups` equivalent in `avg_deal_value_groups`); scalar `null` for mixed/unavailable, never a mixed average |
| `won_this_month`, `won_this_month_value` | Won deals closed from the start of the current calendar month in the reporting timezone up to now, count and money grouped by the won rows' own currencies (`won_this_month_value_groups`); scalar `null` for mixed/unavailable |
| `conversion_rate` | `won_deals / total_deals × 100` over all deals |
| `currency` | Common ISO currency across the available money groups; `null` when metrics span currencies (or `USD` when no money rows exist). Never used to relabel another metric's amount |

There is no `period` or `owner_id` parameter and no nested `contacts`/`leads`/
`opportunities`/`pipeline` objects: the aggregate is flat.

## Dashboard fragments

These paths answer **HTML**, not JSON, and exist for the CRM app's HTMX cards
(`botserver/crates/botcontacts/src/routes.rs:58-89`):

`/api/xrm/count`, `/api/xrm/pipeline`, `/api/xrm/search`,
`/api/xrm/contacts/search`, `/api/xrm/accounts/search`,
`/api/xrm/opportunities/search`, `/api/xrm/contacts/suggestions`,
`/api/xrm/stats/{pipeline-value,conversion-rate,avg-deal,won-month}` and the
`/api/ui/crm/*` twins (grids, record drawer
`/api/ui/crm/records/:entity/:id` for `contact`, `account`, `deal`, `lead` or
`opportunity`, and the forecast/funnel cards).

`/api/xrm/contacts/suggestions` (#3083) is the JSON exception in this group: it
returns visibility-scoped recipients for the Mail composer
(`botserver/crates/botcontacts/src/ui/fragments/recipient_suggestions.rs`).

## Audit trail

`GET /api/xrm/audit?entity=&entity_id=&limit=&offset=` returns newest-first
`CrmAuditLog` rows for the branch
(`botserver/crates/botcontacts/src/handlers/csv_io.rs:385-420`). Every
state-changing handler writes one row; `before`/`after` hold serialized record
snapshots, `detail` holds the diff payload for bulk operations.

## Quotes and orders

Mounted by `botserver/crates/botsales/src/routes.rs:56-82`.

| Method | Path | Body | Answer |
|---|---|---|---|
| GET | `/api/xrm/quotes` | — | `{"items": [Quote, …]}`, at most 500 |
| POST | `/api/xrm/quotes` | `NewQuote` | `{"item": {…}}` |
| POST | `/api/xrm/quotes/:id/approve` | — | `{"item": {…, invoice_id, invoice_number, invoice_total, reused}}` |
| GET | `/api/xrm/orders` | — | `{"items": [Order, …]}` |
| POST | `/api/xrm/orders` | `NewOrder` | `{"item": {…}}` |
| POST | `/api/xrm/orders/:id/approve` | — | same approval envelope |

`NewQuote` is `quote_number`, `title`, `customer`, `amount` (string decimal),
`currency`, `tax_rate`, `product_id`, `valid_until`, `status`, `deal_id`,
`contact_id`, `account_id` (`botserver/crates/botsales/src/documents.rs:39-55`).
Amount, currency and tax fall back to the linked deal or catalog product when the
caller omits them; a `deal_id` from another branch is rejected. `list_quotes`
joins the invoice, so a listed row also carries `product_name`, `invoice_id` and
`invoice_number`.

`POST /:id/approve` moves the document to `approved` and raises exactly one
billing invoice for its deal (#3077). A deal already invoiced for a different
total answers `409` and the document is released back to its previous status
(`botserver/crates/botsales/src/approve.rs:98-152`).

With the `tasks` feature (`botcontacts/tasks`, enabled by `contacts`) the crate
also mounts `/api/tasks/:task_id/contacts*` and `/api/contacts/:contact_id/tasks*`
(`botserver/crates/botcontacts/src/tasks_routes.rs:16-28`), documented in
[Tasks API](./tasks-api.md).

## Not mounted

Two route families exist in the crate but are absent from a normal build:
external sync builds `/sync/accounts*` in
`botserver/crates/botcontacts/src/sync_routes.rs`, but nothing enables
`botcontacts/external_sync` (`botserver/Cargo.toml:163` forwards only
`botcontacts/tasks`), so no `/api/xrm/sync/*` route exists; and
`calendar_routes.rs` builds `/events/*` without the `/api` prefix behind
`botcontacts/calendar`, which is likewise not enabled.

## Revenue attribution (#2548)

The revenue-attribution bridge joins persisted campaign evidence to CRM
contacts, segments and deals. It is implemented in
`botserver/crates/botcontacts/src/revenue/` and mounted from
`botserver/crates/botcontacts/src/routes.rs:41-44`. All four routes are
read-only and branch-scoped: the caller's branch is resolved from the bearer
token, and a record from another branch is never returned. All metrics are
derived from rows that already exist; no new table is required.

| Method | Path | Purpose |
|---|---|---|
| GET | `/api/xrm/revenue/attribution` | Aggregate, reproducible attribution report (JSON) |
| GET | `/api/xrm/revenue/contacts/:id/bridge` | One contact with every touch, segment, suppression and deal, each carrying its source table |
| GET | `/api/xrm/revenue/contacts/:id/timeline` | The same contact's touches, sorted by `occurred_at` |
| GET | `/api/ui/crm/revenue/attribution` | Server-rendered HTML fragment for the CRM revenue card (HTMX) |

The first three routes return JSON; the fourth returns an HTML fragment whose
`#crm-revenue-json` element carries the same typed report for a no-JS fallback
and for the enhancing script in `botui/ui/suite/crm/crm-revenue.js`. An unknown
contact id answers 404, and database details are never returned to the client.

### Aggregate report query parameters

`GET /api/xrm/revenue/attribution` accepts optional filters. Omitting both
yields the whole branch.

| Parameter | Type | Required | Description |
|---|---|---|---|
| `campaign_id` | UUID | No | Restrict evidence to one campaign |
| `segment_id` | UUID | No | Restrict evidence to one segment |

### Honest-number semantics

The report deliberately does not invent a number when the underlying rows
cannot support one. A `null` means "no denominator", never "zero".

| Field | Type | When it is `null` |
|---|---|---|
| `conversion_rate` | number or `null` | No deal is in scope (`no_deal_cohort`). Otherwise it is won / influenced deals in scope × 100 |
| `revenue_influenced` | `{ amount, currency }` or `null` | No won deal, any won deal missing a value/currency, or more than one currency (`incomplete_deal_money`) |
| `roi` | number or `null` | Always `null`. No reconciled budget with a matching currency exists, so dividing revenue by a budget would fabricate an ROI (`roi_not_reconciled`) |

`EventCounts` are **distinct recipients per event kind**, not raw event rows:
one contact that opens three times counts as one open. A touch whose e-mail
never matched a `crm_contacts` row in the branch lands in the **unattributed
bucket** (`unattributed_recipients`). It is reported separately and is never
merged with an attributed recipient, so the two counts are reproducible from
the source rows. Unknown raw event strings are kept as `unknown` rather than
folded into a known bucket.

### Data-quality notes

`data_quality.notes` is a machine-readable list of reasons a metric is `null`
or only partially attributable. Each note is a snake_case code; no translated
prose is stored in the API.

| Note code | Meaning |
|---|---|
| `unattributed_touches` | At least one recipient could not be matched to a CRM contact |
| `unknown_event_types` | At least one raw event type was not recognized |
| `incomplete_deal_money` | At least one won deal lacks a value or a currency |
| `no_deal_cohort` | No deal is in scope, so `conversion_rate` is `null` |
| `roi_not_reconciled` | Always present; no budget with a matching currency was reconciled |

`data_quality` also carries the counts behind those notes:
`unattributed_recipients`, `unknown_event_types` and `deals_without_money`.

**Example response** — two won deals share a currency, so revenue is reported,
but some recipients are unattributed and ROI stays `null`:

```json
{
  "branch_id": "00000000-0000-0000-0000-000000000000",
  "campaign_id": null,
  "segment_id": null,
  "contacts_scanned": 120,
  "recipients_scanned": 300,
  "touches": {
    "send": 300, "delivery": 280, "open": 95, "click": 31,
    "reply": 12, "unsubscribe": 4, "bounce": 6, "complaint": 1,
    "skip": 2, "unknown": 0
  },
  "attributed_recipients": 210,
  "unattributed_recipients": 40,
  "suppressions": 11,
  "segments_seen": 3,
  "deals_influenced": 8,
  "won_deals_influenced": 2,
  "revenue_influenced": { "amount": 45000.0, "currency": "BRL" },
  "conversion_rate": 25.0,
  "roi": null,
  "data_quality": {
    "unattributed_recipients": 40,
    "unknown_event_types": 0,
    "deals_without_money": 0,
    "notes": ["unattributed_touches", "roi_not_reconciled"]
  }
}
```

## Selling-organization timeline (#4238)

The customer timeline lives in `botserver/crates/botxrm/src/provider_timeline/`
and is mounted from `configure_xrm_api_routes()` in
`botserver/crates/botxrm/src/routes.rs` (merged by `configure_all_routes()`).
It summarizes seller-owned commercial activity for a signed-in staff member
with an active selling-organization grant. Access comes from provider workspace
grants; the general timeline endpoint is not branch-scoped through the normal
XRM workspace path, while the account-scoped route also resolves the caller's
XRM workspace before applying the same grant checks. The queries read
`provider_commercial_events`, `provider_commercial_links`,
`provider_review_items` and `provider_workspace_grants`/settings without
reading buyer CRM content.

| Method | Path | Query / body | Answer |
|---|---|---|---|
| GET | `/api/xrm/provider-timeline` | `provider` (UUID), `customer` (UUID), `limit` | Timeline envelope for the selected or first granted provider |
| GET | `/api/xrm/accounts/:id/saas-activity` | — | Same envelope restricted to the account's stored provider/customer pair; `404` when the account is not provider-owned |
| POST | `/api/xrm/provider-timeline/retry` | `{provider_org_id, customer_org_id?, reason}` | `{status: "retried", provider_org_id, customer_org_id, summary: {processed, review, failed}}` |

### Identity, grants and scopes

The actor is resolved from the verified JWT or suite session email; an
unverified client-supplied email header is never trusted. With no verified
actor the API answers `401` `{ "error": "unauthenticated", "message": "Authentication is required." }`.
Grants are the caller's rows in `provider_workspace_grants` with
`revoked_at IS NULL`, matched by lower-cased email or by user id; duplicate
provider rows keep the first one. Scopes come from the grant role combined
with its `extra_scopes` array:

| Role | Base scopes |
|---|---|
| `admin`, `provider_admin`, `support` | `workspace_read`, `billing_read`, `customers_search`, `customers_detail`, `audit_read`, `support_retry`, `sync_retry` |
| `sales`, `finance` | `workspace_read`, `billing_read`, `customers_search`, `customers_detail`, `audit_read` |
| `catalog_editor`, `catalog` | `workspace_read`, `customers_search`, `customers_detail`, `audit_read` |
| any other role | none from the role; only valid `extra_scopes` entries apply (a grant with no scopes is omitted) |

A `provider` id that is not in the caller's grants answers `403` `forbidden`.
The selected provider must allow `customers_detail` or the API answers `403`
`scope_denied`; the customers list is returned only when `customers_search` is
allowed. A caller with no grants receives `200` with `access: "none"`,
`providers: []`, `selected_provider: null`, zero counts and empty lists.
Handler-produced errors are JSON `{ "error": code, "message": text }`; database
failures log details and answer a sanitized `500`. Malformed query or body
UUIDs are rejected by Axum request extraction.

The account-scoped route first resolves the caller's XRM workspace, then
requires an `xrm_accounts` row in that branch whose `custom_fields` carry
`commercial_owner = "provider"` plus valid `provider_org_id` and
`customer_org_id` UUIDs; otherwise it answers `404` (`Provider account not
found.`). It then applies the same provider grant and scope checks and fixes
the query to that provider, customer and a limit of 200.

### Query, deduplication and limits

`limit` defaults to 200 and is clamped to 1–500. Events are read newest first
(`occurred_at DESC, id DESC`) under that SQL limit and then deduplicated by
`source_event_id` (or event id when the source id is blank), keeping the newest
occurrence. Event counts, currency totals and sync health are computed over the
deduplicated events returned. The customer list returns at most 200 linked
accounts, and open review items (status `open`, optionally narrowed to the
selected customer) return at most 100. `provider`, `customer` and retry ids are
deserialized as UUIDs.

### Response envelope

| Field | Meaning |
|---|---|
| `providers` | Granted providers: `provider_org_id`, `provider_name`, `role`, `scopes`, `operating_branch_id`, `default_currency`, `timezone` |
| `selected_provider` | The provider whose timeline is returned |
| `selected_customer_org_id`, `default_currency` | Customer filter (or `null`) and provider currency (or `USD`) |
| `customers` | Linked accounts: `customer_org_id`, `xrm_account_id`, `name`, `owner`, `created_at` |
| `timeline` | Event rows, newest first |
| `counts` | Exact event-type counts and compact aliases over the returned events |
| `amounts_by_currency` | Per-currency `new_business`, `renewal`, `refunded`, `net` |
| `review_items` | Open review rows: `id`, `kind`, `summary`, `customer_org_id`, `created_at` |
| `sync_health` | Counts of events in `pending`, `failed`, `review` and `processed` status |
| `incomplete_sync` | `true` when open review items exist or any returned event is pending, failed or under review |
| `can_retry`, `permissions` | Retry capability and `quote_links`, `invoice_links`, `service_links`, `retry` flags |
| `access` | `"granted"` for a provider response, `"none"` when the caller has no grant |

Each timeline event carries `id`, `kind`, `source`, `source_event_id`,
`customer_org_id`, `customer_name`, `customer_email`, `occurred_at`, `status`,
`last_error`, `processed_at`, `purchase_intent_key`, `offer_revision`,
`amount`, `currency`, `order_id`, `owner` (`{id, email, label}` or `null`) and
`links` (`{quote, invoice, service}`, each URL or `null`). Known event kinds are
`signup`, `quote_requested`, `quote_accepted`, `quote_declined`,
`order_created`, `payment_settled`, `payment_failed`, `renewal_charged`,
`refunded`, `order_cancelled`, `provisioning_started`,
`provisioning_failed` and `subscription_ended`; other kinds count under
`other`. `counts` exposes `total`, `signup`/`signups`, `quote`/`quotes`
(sum of the three quote kinds), the individual quote counts,
`invoice`/`invoices` (`payment_settled`), `invoice_events`
(`payment_settled` + `payment_failed`), `payment_settled`, `payment_failed`,
`renewal`/`renewals`/`renewal_charged`, `refund`/`refunds`/`refunded`,
`order_created`, `order_cancelled`, `provisioning_started`,
`provisioning_failed`, `subscription_ended` and `other`.

`amounts_by_currency` groups amounts by the event currency (falling back to
`default_currency`) and rounds to two decimals: `new_business` sums
`payment_settled`, `renewal` sums `renewal_charged` separately, `refunded`
sums the absolute value of `refunded` events, and `net` is
`new_business - refunded` (renewal is never mixed into net).

Deep links are built on the server as same-origin Suite paths carrying the
provider slug and organization id: quote and invoice links require
`billing_read`; service links require `workspace_read` and a configured
`operating_branch_id`. Links the grant cannot open are returned as `null`
rather than redacted client-side.

### Safe retry workflow

`POST /api/xrm/provider-timeline/retry` requires a grant for
`provider_org_id` (`403 forbidden` otherwise) and either `support_retry` or
`sync_retry` (otherwise `403 scope_denied`). A trimmed `reason` shorter than 4
characters answers `400 invalid_input`. When `customer_org_id` is supplied it
must have an account link in `provider_commercial_links` for that provider
(`404` otherwise). The handler writes a `provider_audit_log` row with action
`sync_retry`, entity `provider_customer`, the actor, reason and details
`{safe_retry: true, payment_rerun: false, source: "xrm_provider_timeline"}`,
then calls `botcloud::integration::retry_provider_events` for the provider (and
optional customer). It marks open `provider_review_items` as resolved when the
item has no event or its event is now `processed`, and returns the retry
summary. The retry only queues safe projection work; it never reruns payments
or touches provisioning. Database failures answer a sanitized `500`.

## See also

- [API / xrm](./generated/api-xrm.md) — generated route inventory
- [People API](./people-api.md) — directory contacts served from the same table
- [Products API](./products-api.md) — catalog used by quote and order drafts

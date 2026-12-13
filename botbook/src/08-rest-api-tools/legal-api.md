# Legal / LGPD API 🟡 BETA

> **The HTTP contract behind the Legal pages.** `botlegal` stores cookie
> consent, versioned legal documents and data-subject requests, and hosts the
> `/suite/legal` pages. The route list is generated from the router —
> [API / legal](./generated/api-legal.md) — and this page explains the bodies,
> the answers, the single-tenant branch fallback and the handlers that are stubs.

The earlier version of this page documented a wider service than the one in the
crate: `usr_001` string ids, a consent record per purpose
(`analytics`/`marketing`/`third_party_sharing`/`profiling`) with `ip_address`
and `revocation_reason`, `GET /api/legal/consent/session` returning a
`consents[]` envelope, documents keyed by `slug`+`version` with
`published`/`effective_date` fields, a GDPR request queue answering `202` with
an `estimated_completion`, and an admin/`data_officer` role gate. Consent is one
row per session with **five categories**, documents have no language or publish
flag, and both GDPR routes complete synchronously.

## Mount and feature

| Item | Value | Source |
|---|---|---|
| Cargo feature | `legal` (in `all-apps`, on by default) | `botserver/Cargo.toml:165,296` |
| Router merge | `merge_governance` under `#[cfg(feature = "legal")]` | `botserver/src/main_module/routes/feature_merge_platform/governance.rs:8-17` |
| Crate | `botserver/crates/botlegal/` | — |

The router merges `configure_legal_routes` (12 JSON routes) and
`configure_legal_ui_routes` (3 standalone HTML pages under `/suite/legal`).
There is **no `legal` app in the registry** (`apps/registry/entries.rs`), so the
pages are reached by URL only.

### Branch resolution is a stub

`get_branch_id` runs one `SELECT EXISTS(branches WHERE id = nil)`, discards the
result and returns `Uuid::nil()` (`handle_request_data_deletion.rs:135-141`).
Every consent, document, deletion and export row is therefore written to and
read from the nil branch. `org_and_bot` then picks the first bot of that branch,
or nil when none exists (`db_legal_document.rs:187-193`). The earlier page's
tenant isolation does not exist here; consent and documents are process-wide.

## Authentication and roles

The RBAC registry declares `GET` and `POST` on `/api/legal/**` with no role
list, meaning any authenticated session (`routes_admin.rs:165-166`). The two
`PUT` routes (`consent/:id`, `documents/:slug`) have **no row** in the registry,
so they are not granted by that block. There is no `admin`/`data_officer` check
in any handler, contrary to the earlier page.

Errors come from `LegalError` → `(status, {"error": message})` and are **not**
sanitised (`cookie_info.rs:115-138`). A database message is forwarded as-is.

## Routes — 12 JSON

`handle_request_data_deletion.rs:123-134`.

| Method | Path | Answer |
|---|---|---|
| POST | `/api/legal/consent` | `CookieConsentResponse` |
| GET | `/api/legal/consent/:consent_id` | `CookieConsent` or `null` |
| PUT | `/api/legal/consent/:consent_id` | `CookieConsent` |
| GET | `/api/legal/consent/session?session_id=` | `CookieConsent` or `null` |
| GET | `/api/legal/cookies/policy` | `CookiePolicy` |
| GET | `/api/legal/documents` | `LegalDocument[]` |
| POST | `/api/legal/documents` | `LegalDocument` |
| GET | `/api/legal/documents/:slug` | `LegalDocument` or `null` |
| PUT | `/api/legal/documents/:slug` | `LegalDocument` |
| POST | `/api/legal/gdpr/delete/:user_id` | `DataDeletionResult` |
| POST | `/api/legal/gdpr/export/:user_id` | `UserDataExport` |
| POST | `/api/legal/approvals/:document_id/transition` | `EsignTransitionResponse` |

The generated page lists 21 rows for the same family because it expands each
path over `GET/POST/PUT` instead of the verbs the router registers.

## Consent

### Record — `POST /api/legal/consent`

Body `CookieConsentRequest` (`db_legal_document.rs:158-163`):

| Field | Type | Note |
|---|---|---|
| `session_id` | string? | the only identifier stored; `user_id` is always `NULL` |
| `consents` | map `CookieCategory → bool` | keys `necessary`, `analytics`, `marketing`, `preferences`, `functional` |
| `user_agent` | string? | |

`necessary` is forced to `true`; unknown keys are ignored; missing categories
default to `false` (`cookie_info.rs:236-253`). Row values that are not in the
request: `ip_address = NULL`, `country_code = NULL`, `consent_version =
"1.0.0"` (hardcoded), `consent_withdrawn_at = NULL`.

Answer `CookieConsentResponse` (`:164-170`): `id`, `consents`, `consent_given_at`,
`consent_version`. No IP, no user id — the earlier page's `consent_id` string
and `ip_address` are absent.

### Read — `GET /api/legal/consent/:consent_id`

Returns `CookieConsent` or `null` with status **200**: a missing id is not a
404 (`handle_get_consent.rs:3-22`). Fields: `id`, `user_id?`, `session_id?`,
`ip_address?`, `consents`, `consent_given_at`, `consent_updated_at`,
`consent_version`, `user_agent?`, `country_code?` (`db_legal_document.rs:145-157`).

### Read by session — `GET /api/legal/consent/session`

`session_id` is a **required query parameter**; omitting it fails extraction with
400 (`.rs:23-26`). The newest row for that session is returned, or `null`. There
is no `purpose` filter and no list envelope.

### Update — `PUT /api/legal/consent/:consent_id`

Takes the same body as create and returns the updated `CookieConsent`. Each
category is overwritten with the request's value (defaulting to `false`),
`necessary` is forced `true`, `consent_updated_at` is set, and a
`consent_history` row records the previous and new values with
`action = "update"` (`handle_get_consent.rs:48-115`). There is no
`revocation_reason` field and no `revoked_at`; withdrawal is expressed by
setting the category to `false`.

## Cookie policy

`GET /api/legal/cookies/policy` returns a static default built at request time
(`cookie_info.rs:174-226`): `version = "1.0.0"`, `effective_date` and
`last_updated` both `now`, and five categories in this order — Necessary,
Analytics, Marketing, Preferences, Functional. Only Necessary
(`is_required: true`) carries a cookie entry: `session_id`, provider
`General Bots`, expiry `Session`, `cookie_type: session`. The other four are
empty lists.

`CookieCategoryInfo`: `category`, `name`, `description`, `is_required`,
`cookies[{name, provider, purpose, expiry, cookie_type}]`. `cookie_type` is one
of `session`, `persistent`, `first_party`, `third_party`. There is no
`consent_required[]`, `privacy_policy_url`, `contact_email` or Google Analytics
cookie in the payload — the earlier page invented all four.

## Documents

`LegalDocument` (`cookie_info.rs:19-29`): `id` (string UUID), `title`, `slug`,
`content`, `version`, `effective_date`, `last_updated`, `document_type`.

`document_type` is a fixed set of seven snake_case values: `privacy_policy`,
`terms_of_service`, `cookie_policy`, `acceptable_use_policy`,
`data_processing_agreement`, `gdpr_compliance`, `ccpa_compliance`
(`:30-70`). An unknown value in the table falls back to `privacy_policy` on read
(`db_legal_document.rs:160-173`).

### List — `GET /api/legal/documents`

Query (`cookie_info.rs:85-89`): `document_type` (exact match) and `active_only`
(default `true`). Returns a bare array ordered by `created_at DESC`
(`handle_get_consent.rs:121-153`). No `lang`, no pagination, no `published`
filter.

### Create — `POST /api/legal/documents`

Body (`cookie_info.rs:90-98`): `slug`, `title`, `content` (required),
`document_type` (required, one of the seven values), `version?` (default
`"1.0.0"`), `requires_acceptance?` (default `false`). The handler sets
`effective_date = now` and `is_active = true`; the earlier page's `language`,
`effective_date` and `published` are not accepted (`handle_get_consent.rs:177-217`).
Returns the created `LegalDocument`.

### Read one — `GET /api/legal/documents/:slug`

Filters by slug **and `is_active = true`**, returns the row or `null` with 200.
There is no `version` parameter; the version returned is whatever the row holds.

### Update — `PUT /api/legal/documents/:slug`

Body (`:99-105`): `title?`, `content?`, `is_active?`, `requires_acceptance?`.
When `content` changes, the **old** content and version are copied into
`legal_document_versions` before the row is updated — the version string is not
incremented (`handle_get_consent.rs:218-273`). Returns the updated document. A
missing slug is 404 `{"error":"Document not found"}`.

There is no delete route. The detail page's `DELETE /api/legal/documents/{id}`
and `GET /api/legal/documents/{id}/pdf` calls are unmounted (see “The Legal
pages” below).

## Data-subject requests

### Delete — `POST /api/legal/gdpr/delete/:user_id`

Body `DataDeletionRequest` (`cookie_info.rs:106-109`): `reason?` only. There is
no `confirm` field.

The handler (`handle_request_data_deletion.rs:3-56`) inserts a
`data_deletion_requests` row with `request_type = "full"`, `status = "pending"`,
`scheduled_for = now + 30 days`, a fresh `confirmation_token`, then deletes that
user's `cookie_consents` rows and counts them.

Answer `DataDeletionResult` (`cookie_info.rs:71-77`): `user_id`,
`consents_deleted`, `deleted_at`, `confirmation_token`. Status 200, not 202. No
background job consumes the request; nothing else is anonymised.

### Export — `POST /api/legal/gdpr/export/:user_id`

Body `DataExportRequest` (`:110-114`): `format?` (default `"json"`),
`sections?` (default `["all"]`).

The handler inserts a `data_export_requests` row already marked
`status = "completed"`, `started_at`/`completed_at` now, `file_url = NULL`,
`expires_at = now + 7 days`, then returns the user's consent rows
(`handle_request_data_deletion.rs:57-111`).

Answer `UserDataExport` (`cookie_info.rs:78-84`): `user_id`, `exported_at`,
`consents[]`, `format`. `format` is echoed only — no CSV or ZIP is produced, and
no download URL exists.

## Approval / e-signature transitions

`POST /api/legal/approvals/:document_id/transition` is persistence-free: the
caller sends the whole workflow snapshot plus one command, and receives the
updated snapshot (`handle_esign.rs:18-84`).

| Command (`action`) | Fields | Produces |
|---|---|---|
| `status` | `current_digest?` | `stale: bool` |
| `decide` | `step_id`, `decision`, `at_epoch` | `event` |
| `sweep_sla` | `now_epoch` | `events[]` |
| `sign` | `signer`, `digest`, `at_epoch`, `reason?` | `signature` |
| `export` | — | `record` |

Response: `action`, `document_id`, `state`, `active_step_ids[]`, `stale`,
`workflow`, `event`, `events[]`, `signature`, `record`. A mismatch between the
path id and `workflow.document_id` is 400 `document_id_mismatch`; core refusals
map to a stable code such as `step_out_of_order` or `digest_mismatch` — the
core's message is not forwarded (`handle_esign.rs:86-110`).

## The Legal pages

`GET /suite/legal`, `/suite/legal/new`, `/suite/legal/:id` render standalone
HTML from the crate (`handle_legal_new_page.rs:204-207`), not a suite app.

They call the API directly, and three of those calls have no route:

| Page call | Reality |
|---|---|
| `GET /api/legal/documents` | mounted |
| `GET /api/legal/documents/{id}` | path is `:slug`; a UUID works because it is looked up as a slug, but a slug is required in practice |
| `POST /api/legal/documents` | mounted |
| `GET /api/legal/documents/{id}/pdf` | **not mounted** (`handle_legal_detail_page.rs:106`) |
| `DELETE /api/legal/documents/{id}` | **not mounted** (`:117`) |
| `/suite/legal/{id}/edit` | **no route** (`:95`) |

The list and detail pages also read `doc.status` and `doc.updated_at`; the API
returns `last_updated` and no `status`, so both render `draft`/`Never`.

## Dead code in the crate

`botlegal/src/account_deletion/` defines an in-memory `AccountDeletionService`
and `DataExportService` with a 30-day grace period, confirmation tokens and
per-category deletion reports. Neither service has a route or a caller outside
its own module (`grep` over `botserver/src` and `crates/` finds none), and the
mounted GDPR handlers implement a simpler flow inline. It is not documented as a
feature here.

## Errors

| Situation | Status | Body |
|---|---|---|
| Success | 200 | the type above |
| Unknown consent on `PUT` | 404 | `{"error":"Consent not found"}` |
| Unknown document on `PUT` | 404 | `{"error":"Document not found"}` |
| Unknown id/slug on `GET` | 200 | `null` |
| Missing `session_id` on `/consent/session` | 400 | extractor error |
| E-signature refusal | 400 | `{"error":"<code>"}` |
| Database or task-join failure | 500 | `{"error":"<raw message>"}` |

## Not present

| Claimed by the earlier page | Reality |
|---|---|
| `usr_001`, `cns_abc`, `gdpr_del_001` string ids | UUIDs |
| Consent per `purpose`, with `granted`, `consent_version` from the client | one row per session with five boolean categories; version hardcoded `1.0.0` |
| `ip_address` auto-detected and returned | column exists, always `NULL` |
| `revocation_reason`, `revoked_at` | no such fields; withdrawal = category `false` |
| `GET /consent/session` with `purpose` filter and `consents[]` list | requires `session_id`, returns one record or `null` |
| Documents with `language`, `published`, `effective_date` input | none accepted; `effective_date = now`, `is_active` only |
| `GET /documents/:slug?version=` | no `version` parameter |
| `PUT` creating a new version number | old content archived under the same version |
| GDPR delete with `confirm:true` and a pending/async queue | `reason` only; row inserted `pending`, consents deleted synchronously, 200 |
| GDPR export `202`, `download_url`, `size_bytes`, `expires_at` | synchronous `UserDataExport` with consents; no file, no URL |
| `admin` / `data_officer` role requirement | no handler-level role check; `PUT` isn't even in the RBAC registry |
| Duplicate-consent `409` | no unique constraint check |
| `consent_required[]`, `privacy_policy_url`, `contact_email`, `_ga` cookie | none of these fields exist |
| `23`-route surface with `/api/legal/documents/{id}/pdf`, `DELETE` | neither route is mounted |
| `AccountDeletionService` with grace period and reports | dead code, no route |

## Related

- [API / legal](./generated/api-legal.md) — generated verb-expanded route table
- [Compliance API](./compliance-api.md) — ISO 27001 controls and audit evidence
- [User Security API](./user-security.md) — sign-in, sessions and access control
- [Multi-tenant isolation](../09-security/multi-tenant-isolation.md) — the branch scoping this crate does not apply
- Compliance controls and evidence remain server API surfaces; the Compliance launcher app was removed (#3432)

# Compliance API 🟡 BETA

> **Compliance records: checks, issues, the audit trail, training, risks, the
> aggregate report, frameworks/controls/evidence, dashboard fragments, a scan
> trigger and a CSV export. The standalone Compliance app was retired; the
> records and the API remain for the server features that use them.**

The crate is `botserver/crates/botcompliance/`. There are three route tables,
all mounted together by the `compliance` feature
(`botserver/src/main_module/routes/feature_merge_platform/governance.rs:19-34`):

| Surface | Route table |
|---|---|
| JSON API | `botcompliance/src/lib.rs:93-137` (28 route entries, 47 method/path pairs) |
| Dashboard fragments, scan, export | `botcompliance/src/dashboard/mod.rs:36-45` (7 routes) |
| Legacy `/suite/compliance` page redirect | `botcompliance/src/ui/handle_compliance_dashboard_page.rs` |

## Table of Contents

- [Generated reference](#generated-reference)
- [Access and tenant scope](#access-and-tenant-scope)
- [Checks — `/api/compliance/checks`](#checks--apicompliancechecks)
- [Issues — `/api/compliance/issues`](#issues--apicomplianceissues)
- [Audit trail — `/api/compliance/audit` and `/audit-log`](#audit-trail--apicomplianceaudit-and-audit-log)
- [Training — `/api/compliance/training`](#training--apicompliancetraining)
- [ISO readiness — `/api/compliance/iso/*`](#iso-readiness--apicomplianceiso)
- [Risks — `/api/compliance/risks`](#risks--apicompliancerisks)
- [Report — `/api/compliance/report`](#report--apicompliancereport)
- [Evidence — `/api/compliance/evidence`](#evidence--apicomplianceevidence)
- [Frameworks, controls and coverage](#frameworks-controls-and-coverage)
- [Dashboard fragments, scan and export](#dashboard-fragments-scan-and-export)
- [Status vocabularies do not agree](#status-vocabularies-do-not-agree)
- [What the Compliance app calls](#what-the-compliance-app-calls)
- [Not present](#not-present)
- [See also](#see-also)

## Generated reference

[api-compliance](./generated/api-compliance.md) has 47 rows for the 28 route
entries of the JSON API. The generator enumerates GET/POST/PUT/DELETE for every
path it finds
and adds the `:param` spelling for path segments, so most rows do not exist as
routes (there is no `PUT /api/compliance/checks` and no `DELETE /api/compliance/controls`,
for example). The `Inventory: yes` rows and the tables below are the real
surface; the dashboard and page routes are not in that page at all.

## Access and tenant scope

`rbac_middleware/routes_admin.rs:118-126` registers `/api/compliance/**` for all
four verbs with an **empty role list**, so any authenticated user passes; a
regression test pins that non-admin reads stay allowed
(`rbac_middleware/tests.rs:132-165`). Handlers add their own checks where the
data is sensitive: `POST /api/compliance/audit` refuses everyone except admins,
super admins, service and bot principals
(`handlers/handle_list_audit_logs.rs:49-51,144-148`), and the ISO audit, review
and readiness routes are admin-only (`handlers/iso.rs`).

Every table is branch-scoped. Reads and writes resolve the branch from the
server-minted JWT claims and fall back to the default bot's branch when the
request carries none (`branch_scope.rs:17-25`). A caller cannot pass a branch:
there is no `branch_id`/`org_id` request field anywhere.

Two scopes are weaker than that:

- The audit-log reader narrows to the caller's branch **and** org, and only an
  admin who sets `?all_tenants=true` drops both filters
  (`handle_list_audit_logs.rs:16-33,69-97`).
- The seven dashboard/scan/export routes use `branch_id_for(&pool)` — the
  default bot's branch, not the caller's claims (`dashboard/mod.rs:21-35`). On
  a multi-tenant server they read and write the default tenant's rows whoever
  asks.

## Checks — `/api/compliance/checks`

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | `/api/compliance/checks` | `check_type`, `status`, `limit` (default 200, clamped 1–200), `offset` | Array of `ComplianceCheckResult` |
| POST | `/api/compliance/checks` | `RunCheckRequest` | Array of the rows just written |
| GET | `/api/compliance/checks/:check_id` | UUID | One result, or `null` |
| POST | `/api/compliance/checks/:check_id/run` | — | One result |

`ComplianceCheckResult` (`types/mod.rs:115-128`):

| Field | Type | Note |
|---|---|---|
| `id` | UUID | Row id, or a deterministic id for a derived KYC control. |
| `framework` | enum | `gdpr`, `soc2`, `iso27001`, `hipaa`, `pci_dss`, `kyc`. |
| `control_id` | string | From the row's `result` JSON (`storage.rs:169-182`). |
| `control_name` | string | Same source; empty when the row has no `result`. |
| `status` | enum | `compliant`, `partial_compliance`, `non_compliant`, `in_progress`, `not_applicable`. |
| `score` | number | From `result.score`, `0.0` when absent. |
| `checked_at` | timestamp | Falls back to `created_at`. |
| `checked_by` | UUID \| null | |
| `issues` | array | Always empty; no handler joins issues into a check. |
| `evidence` | string[] | Always empty for stored rows; `kyc_case:<uuid>` for a derived one. |
| `notes` | string \| null | Only derived KYC controls fill it. |

`POST` accepts `RunCheckRequest {framework, control_ids?}` and **ignores
`control_ids`**. It inserts a fixed list per framework — three rows for GDPR,
one each for SOC 2, ISO 27001, HIPAA and PCI DSS — with hard-coded names and
scores, `status: "compliant"` and a per-framework `score` of 85–100
(`handlers/handle_list_checks.rs:85-133`). `framework: "kyc"` answers `400`:
KYC controls are derived from the customer record, not stored
(`handle_list_checks.rs:95-102`).

`GET /checks` also merges derived KYC controls ahead of the stored rows whenever
the `check_type` filter is absent or `kyc` (`handle_list_checks.rs:46-64`,
`kyc_controls.rs:17-24`); the sample is capped at 200 rows in total.

`GET /checks/:id` answers HTTP `200` with the body `null` for an unknown id —
including another tenant's id, because the lookup filters on the branch
(`handle_list_checks.rs:142-173`).

`POST /checks/:id/run` does not evaluate anything: it sets `checked_at = now`
and `status = "in_progress"` and returns the row
(`handle_list_audit_logs.rs:313-354`). For a derived KYC id it re-reads the
derived control instead.

## Issues — `/api/compliance/issues`

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | `/api/compliance/issues` | `severity`, `status`, `assigned_to` (UUID), `limit` (default 200), `offset` | Array of `ComplianceIssueResult` |
| POST | `/api/compliance/issues` | `CreateIssueRequest` | The created result |
| PUT | `/api/compliance/issues/:issue_id` | `UpdateIssueRequest` | The updated result |

`ComplianceIssueResult` is `{id, severity, title, description, remediation,
due_date, assigned_to, status}` (`types/mod.rs:130-140`). `severity` is
`low`/`medium`/`high`/`critical`; `assigned_to` is a user **UUID**, not an email.

`POST` requires `title`, `severity` and `description`; `check_id`, `remediation`,
`due_date` and `assigned_to` are optional. The row is always created with
`status: "open"` and `org_id`/`bot_id` nil (`handle_list_checks.rs:221-264`).

`PUT` accepts `severity`, `title`, `description`, `remediation`, `due_date`,
`assigned_to` and `status`. Setting `status: "resolved"` or `"closed"` writes
`resolved_at`, binds `resolved_by` to the authenticated principal and stores the
request's `resolution_notes`; the request cannot choose the verifier. The ISO
10.2 gate rejects a closure without non-empty resolution notes and rejects a
verifier who is the issue's assignee (`400`), so an issue cannot be closed by the
person who owns it. An id from another branch answers `404`
(`handle_list_checks.rs:271-341`).

## Audit trail — `/api/compliance/audit` and `/audit-log`

The two paths are the same handler pair (`lib.rs:93-94`).

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | either | `action`, `actor_id` (UUID), `target_type`, `from_date`, `to_date`, `limit` (default 100, clamped 1–500), `offset`, `all_tenants` | Array of `AuditLogEntry` |
| POST | either | `CreateAuditLogRequest` | The created entry |

`AuditLogEntry` is `{id, timestamp, event_type, user_id, resource_type,
resource_id, action, result, ip_address, user_agent, metadata}`
(`types/mod.rs:142-155`). `event_type` is `access`, `modification`, `deletion`,
`security`, `admin`, `authentication` or `authorization`; `result` is `success`,
`failure`, `denied` or `error`; `metadata` is a string-to-string map, so a
nested object fails deserialization.

`POST` requires `event_type`, `resource_type`, `target_type`, `resource_id`,
`action` and `result`; `ip_address`, `user_agent`, `metadata` and `target_id`
are optional. The actor is bound from the authenticated principal and the
timestamp from the server clock — the request cannot set either
(`handle_list_audit_logs.rs:59-61,150-178`). The insert stores `target_type` as
`resource_type`, so a body that sets both keeps only `target_type`; `target_id`
is dropped and `resource_id` is what persists
(`handle_list_audit_logs.rs:163-178`).

Framework and evidence mutations write this trail themselves
(`framework_handlers/audit.rs:3-31`), with `org_id`/`bot_id` nil and
`result: "success"`; those nil-org rows are only visible to an admin's
`all_tenants` read.

## Training — `/api/compliance/training`

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | `/api/compliance/training` | — | Array of `TrainingRecord` |
| POST | `/api/compliance/training` | `CreateTrainingRequest` | The created record |

`TrainingRecord` is `{id, user_id, training_type, training_name, provider,
score, passed, completion_date, valid_until, certificate_url}`
(`types/mod.rs:189-201`). `training_type` is `security_awareness`,
`data_protection`, `incident_response`, `compliance_overview` or
`role_specific`.

`POST` requires `user_id` (UUID), `training_type`, `training_name` and `passed`;
`provider`, `score`, `valid_until` and `certificate_url` are optional.
`completion_date` is always the server clock — there is no `completed_at` input
(`handle_list_audit_logs.rs:192-244`). There is no update or delete route, and
no link from a record to a course, an enrollment or an assignee email.

## ISO readiness — `/api/compliance/iso/*`

The ISO records reuse the existing tables instead of adding a disconnected
store: internal audits and management reviews are `compliance_checks` rows with
`check_type = iso_internal_audit` or `iso_management_review`, and corrective
actions are the `compliance_issues` rows. The branch scope and the audit trail
therefore stay identical to the rest of the compliance API.

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | `/api/compliance/iso/audits` | — | Array of `InternalAudit` |
| POST | `/api/compliance/iso/audits` | `{title, scope, auditor_id, auditee_owner_id, planned_date}` | The created audit |
| POST | `/api/compliance/iso/audits/:audit_id/complete` | `{conclusion, performed_at?}` | The completed audit |
| GET | `/api/compliance/iso/reviews` | — | Array of `ManagementReview` |
| POST | `/api/compliance/iso/reviews` | `{planned_date, chair_id}` | The planned review |
| POST | `/api/compliance/iso/reviews/:review_id/complete` | `{inputs, decisions, held_at?}` | The completed review |
| GET | `/api/compliance/iso/readiness` | — | `ReadinessReport` |
| GET | `/api/compliance/iso/competence/:user_id` | UUID | `CompetenceReport` |
| POST | `/api/compliance/iso/handover/check` | `HandoverRequest` | `HandoverDecision` |

An audit completes only when the auditor is not the owner of the audited area
and a conclusion is supplied. A management review completes only with a chair,
all five ISO 9.3 inputs (`audit_results`, `corrective_action_status`,
`risk_status`, `objectives`, `interested_parties`) and at least one decision.
Reading the audit/review lists and the readiness report, and creating audit or
review records, is restricted to administrators; completion is also allowed for
the named auditor or chair.

`GET /readiness` aggregates the recorded audits, reviews and corrective actions:
overdue audits and reviews, open findings, overdue actions and actions still
waiting for verification become `blockers`, so an empty programme is reported as
not ready rather than as 100%.

`GET /competence/:user_id` resolves the user's **real RBAC roles** from
`rbac_user_roles` plus the roles inherited through `rbac_user_groups` →
`rbac_group_roles` → `rbac_roles`, then compares the seeded role matrix against
the branch's `compliance_training_records`. A user may read only their own
report; administrators may read anyone's. Custom roles receive the baseline
awareness plus role-specific requirement instead of being treated as
`standard_user`.

`POST /handover/check` is a check, not a stored handover: the role must exist in
`rbac_roles`, both people must hold it, the incoming owner must accept
(`accepted_by`), every handover item must be done (access, credential rotation,
open actions, pending corrective actions, documentation, contacts) and both
people must be current for the role. The response lists the blocking items and
missing training; authorized callers are the two people involved or an
administrator.

## Risks — `/api/compliance/risks`

`GET` only, no filters, no create route. It returns `compliance_risk_assessments`
rows as `{id, title, assessor_id, methodology, overall_risk_score, status,
started_at, completed_at, next_review_date, notes}` (`storage.rs:315-328`).
The per-risk `Risk` objects described by the Rust type (`types/mod.rs:172-187`)
are never stored or returned — the table holds the assessment header only.

## Report — `/api/compliance/report`

`GET`, same query struct as the checks list, but **only `check_type` is read**;
`status`, `limit` and `offset` are ignored and the stored sample is fixed at the
first 200 checks by `updated_at` (`handlers/handle_get_report.rs:15-29`).

`ComplianceReport` (`types/mod.rs:226-238`):

| Field | Type | Computation |
|---|---|---|
| `generated_at` | timestamp | Request time. |
| `overall_score` | number | Mean of the per-check `score` values; `0.0` for an empty sample (`storage.rs:184-190`). |
| `total_controls_checked` | integer | Sample size, including derived KYC controls. |
| `compliant_controls` | integer | Rows whose parsed status is `compliant`. |
| `total_issues` | integer | Every issue row of the branch; not filtered by date or status. |
| `critical_issues`, `high_issues`, `medium_issues`, `low_issues` | integer | Issue counts by severity, summed to `total_issues`. |
| `results` | array | The same `ComplianceCheckResult` objects the checks list returns. |

There is no period, format or evidence parameter, no per-domain breakdown and
no training coverage.

## Evidence — `/api/compliance/evidence`

| Method | Path | Input | Answer |
|---|---|---|---|
| POST | `/api/compliance/evidence` | multipart: `file`, `category` | `{success, evidence_id, file_name, category, file_size, uploaded_at}` |
| POST | `/api/compliance/evidence/attach` | `AttachEvidenceRequest` | Evidence row |
| POST | `/api/compliance/evidence/:evidence_id/approve` | `{approved_by?: uuid}` | Evidence row |
| DELETE | `/api/compliance/evidence/:evidence_id` | — | `{ok, id}` |

The multipart route validates the upload before buffering it — declared length,
extension, declared type and magic bytes against `UploadClass::Evidence`
(`handlers/handle_get_report.rs:106-157`) — and then returns a generated id
**without storing anything**. It is a validation endpoint, not a collection.

Real evidence rows come from `attach`: `{control_id, file_path, description?,
evidence_type?, owner_id?}`. The control is looked up by id only (no branch
predicate), the row is stored with `status: "draft"` and
`evidence_type` defaulting to `artifact`, and the mutation is audited
(`framework_handlers/handle_get_framework.rs:208-261`).

`approve` sets `status: "approved"`, `approved_by` and `approved_at`, scoped to
the caller's branch; `approved_by` is an optional UUID string in the body
(`handle_get_framework.rs:262-312`). `DELETE` deletes by id **and** branch and
answers `404` when no row matched (`handle_delete_evidence.rs:1-32`).

## Frameworks, controls and coverage

| Method | Path | Input | Answer |
|---|---|---|---|
| GET | `/api/compliance/frameworks` | `status`, `limit` (default 100) | Array of framework objects with `controls_count` |
| POST | `/api/compliance/frameworks` | `{name, version?, description?, framework_key?, created_by?}` | Framework object |
| GET | `/api/compliance/frameworks/:framework_id` | UUID | Framework + controls + coverage |
| PUT | `/api/compliance/frameworks/:framework_id` | `{name?, version?, description?, status?}` | Framework object |
| POST | `/api/compliance/frameworks/:framework_id/archive` | — | `{ok, id}` |
| GET | `/api/compliance/frameworks/:framework_id/export.csv` | — | CSV attachment |
| POST | `/api/compliance/controls` | `{framework_id, control_id, title, description?, category?, is_mandatory?, created_by?}` | Control object |
| PUT | `/api/compliance/controls/:control_id` | `{title?, description?, category?, is_mandatory?, status?}` | Control object |
| GET | `/api/ui/compliance/framework/:name` | name or framework_key | Full HTML page |

A framework object is `{id, name, version, description, framework_key, status,
created_by, created_at, updated_at}`; `name` is required, `version` defaults to
`1.0.0`, `framework_key` to the lower-cased name with spaces replaced by
underscores, and `status` to `active` (`framework_handlers/audit.rs:117-166`).
`PUT` only accepts `active` or `archived` as a status.

The detail answer adds `controls[]` (each with its `evidence[]` and
`has_evidence`), `total_controls`, `controls_with_evidence` and
`coverage_percent`, where coverage counts **approved** evidence only
(`handle_get_framework.rs:42-74`). `GET` by id and the CSV export look the
framework up by primary key without a branch predicate; every mutation is
branch-scoped (`framework_handlers/scope.rs:1-38`).

A control object is `{id, framework_id, control_id, title, description, category,
is_mandatory, version, status, created_at}`. `POST` requires `control_id` and
`title`, rejects a duplicate `control_id` inside the same framework with `400`,
and always stores `version: "1.0.0"`, `status: "active"`
(`handle_get_framework.rs:82-149`).

The CSV export has a three-line scorecard header and
`control_id,title,category,mandatory,evidence_count,approved,status` rows, then
total, covered and coverage lines; the filename is
`compliance-<framework_key>-<version>.csv`
(`handle_delete_evidence.rs:37-145`).

## Dashboard fragments, scan and export

| Method | Path | Answer |
|---|---|---|
| GET | `/api/compliance/dashboard/overview` | HTML cards: score ring, controls passing, evidence items, audit mode |
| GET | `/api/compliance/dashboard/tsc` | HTML grid of four TSC categories |
| GET | `/api/compliance/dashboard/failing-controls` | HTML list, at most 25 checks with `status = 'fail'` or null |
| GET | `/api/compliance/dashboard/evidence` | HTML list from `compliance_evidence`, at most 25 |
| GET | `/api/compliance/dashboard/audit-log` | HTML list from `compliance_audit_log`, at most 25 |
| POST | `/api/compliance/scan` | `{ok, checks_run, message}` |
| GET | `/api/compliance/export` | `compliance-report.csv`, up to 1000 checks |

`scan` runs no scanner. It inserts five rows with fixed types (`vulnerability`,
`encryption`, `access-control`, `backup`, `patching`) and fixed statuses — the
first three `pass`, the last two `fail` — and answers the count it attempted
(`dashboard/actions.rs:3-48`).

`tsc` computes one passing ratio over the branch's checks and prints it on all
four cards, so Security, Availability, Confidentiality and Integrity always show
the same numbers (`dashboard/tsc.rs:3-61`). `overview` reports `91` when the
branch has no checks (`dashboard/overview.rs:52-55`).

## Status vocabularies do not agree

This is the most consequential detail in the family:

| Writer | Stored `status` |
|---|---|
| `POST /api/compliance/checks` | `compliant` |
| `POST /api/compliance/checks/:id/run` | `in_progress` |
| `POST /api/compliance/scan` | `pass` / `fail` |
| `GET /dashboard/*` counts | counts `pass` / `fail` |
| `ComplianceStatus` parser | knows `compliant`, `partial_compliance`, `non_compliant`, `in_progress`, `not_applicable` only |

A scanned row therefore cannot be read back as its stored value:
`db_check_to_result` falls back to `in_progress` for `pass` and `fail`
(`storage.rs:200-207`). The dashboard can show `3 / 5` passing while the report
and the checks tab see five `in_progress` rows.

## What the Compliance app calls

`botui/ui/suite/compliance/compliance.js` reads
`/api/compliance/checks?limit=200`, `/frameworks`, `/frameworks/:id`,
`/issues`, `/audit-log`, `/risks`, `/training`, and posts `/checks/:id/run`,
`/issues`, `/issues/:id`, `/training`, `/frameworks`, `/scan`. Four of those
calls do not match the request structs:

| Call | Mismatch |
|---|---|
| `POST /issues` sends `assignee` (free text) and `status` | `CreateIssueRequest` has no `assignee`; assignment needs `assigned_to` as a UUID. The unknown fields are ignored, so the issue is created unassigned. |
| `POST /training` sends `{title, assignee, due_date, status}` | The required `user_id`, `training_type`, `training_name` and `passed` are missing, so axum rejects the body before the handler runs. |
| `PUT /issues/:id` sends `{status}` | Accepted; `resolution_notes` is never sent and would be dropped. |
| Framework detail opened from the dashboard cards | The cards call `openFramework('iso27001')` etc.; the HTML route resolves by `name` or `framework_key`, so a framework created as "ISO 27001" (key `iso_27001`) does not match `iso27001`. |

## Not present

| Capability | Status |
|---|---|
| ISO 27001 / SOC 2 control catalogues, seeded controls, clause text | No seed and no table of clauses; a framework starts empty. |
| Per-domain or per-control scoring, maturity levels, `compliance_admin` role | Not implemented; access is any authenticated user, with the audit-log POST as the only role check. |
| Check scheduling, frequencies, due dates, owners | Audits and reviews have planned dates and are flagged overdue, but nothing runs a scheduler. |
| Issue comments, attachments, SLA timers | No storage; resolution notes are stored and enforced by the closure gate. |
| Training enrollment, assignment, completion webhooks | None; only record creation and listing. |
| Evidence upload storage, file download, retention | The multipart route stores nothing; `file_path` is a string the caller supplies. |
| PDF report, CSV report of issues/audit, scheduled reports | The report is JSON; the only CSV is the checks export and the framework scorecard. |
| Cross-tenant dashboard scoping | The seven dashboard/scan/export routes use the default bot's branch. |

## See also

- [Generated REST reference — compliance](./generated/api-compliance.md) — every path the generator found
- [Legal / LGPD API](./legal-api.md) — data protection and consent
- [User Security API](./user-security.md) — sign-in, sessions and access control
- [Admin routes](./generated/api-admin.md) — system-wide audit trails

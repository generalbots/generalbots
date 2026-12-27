# Migration 🟡 PREVIEW

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/migration-screen.svg" alt="Migration Interface Screen" width="960" height="600"></div></figure>

> **Preview application.** Usable today, not yet part of the supported surface.

Migration is the admin console for moving data into an installation. It has
three surfaces that are easy to confuse: the inventory/mapping/dry-run console,
whose job engine is not installed in the current build; the bundle importer that
is; and the **Documents** tab, which runs the legacy document-ingestion pipeline
on its own `/api/migration/documents/*` routes.

## The console

| Tab | What it shows |
|---|---|
| **Inventory** | A source snapshot, filterable by item status and surface, with a folder tree and item list |
| **Mapping** | Unmatched source users, an identity map, CSV import, and the save/export actions |
| **Dry run** | An estimate, blocking conflicts and warnings, with a downloadable report |
| **Documents** | Legacy document inventory, dry run, redaction audit and apply controls (see [Legacy documents](#legacy-documents)) |

Every live call from the inventory, mapping and dry-run console goes to
`/api/migrations/**`, which maps to migration job handlers. The job engine is
still an open item (`00_preview.js` and `07_exec_preview.js` say it has not
landed; `02_api.js` maps a 404/405/410 answer to *engine unavailable*), so the
console reports *engine unavailable* rather than inventing counts. The
`00_preview.js` fixture is selected only when `GB_MIGRATION_PREVIEW` is set by a
review rig; the shipped shell never sets it. The Documents tab does not use a
migration job and does not depend on that engine.

## The importer that is live

`/api/migration/**` (singular) is a different, working surface: it uploads an
external assistant export bundle, returns a dry-run plan, then applies the plan.

| Step | Route |
|---|---|
| Inventory | `GET /api/migration/inventory` |
| Upload and dry run | `POST /api/migration/import` |
| Apply | `POST /api/migration/import/:id/apply` |
| Report | `GET /api/migration/import/:id/report` |
| Audit | `GET /api/migration/import/:id/audit` |
| History | `GET /api/migration/imports` |
| Fixture | `POST /api/migration/fixture` |

Uploads pass the shared upload policy (size, filename, magic bytes, archive
structure and malware scan) before the bundle is parsed. Apply is idempotent, so
a repeated apply creates no duplicates, and the verification report records what
was actually written.

In the **Run** tab, **Upload and review** uploads the ZIP as a resumable job.
**Dry run export bundle** uploads it through the direct importer and shows the
dry-run counts with **Apply import**, **View report** and **View audit** actions.
Applying writes the verification report and the append-only audit trail; the
report shows spot checks and the tenant-isolation result, and the audit list is
oldest first. **Load sample bundle** and **Load sample ZIP job** call
`POST /api/migration/fixture`, which creates one synthetic export bundle per
org/branch/bot scope and mode under a deterministic import id. Re-running the
fixture returns that import without duplicating its bundle, report or audit
event, and the two modes keep the direct import and resumable job separate.

## Legacy documents

The **Documents** tab in the migration shell ingests legacy `.docx`, `.xlsx`,
`.xls`, `.xlsb`, `.ods`, `.md` and `.markdown` files from the bot's Drive tree
or from browser-selected files. A `POST /api/migration/import` whose filename
has one of those extensions also routes to the same single-document dry run and
answers with `document_ingestion: true`. Every route resolves the caller's
tenant and bot scope first and stores its state under that bot's
`migration-import/documents/` Drive tree.

| Step | Route | Effect |
|---|---|---|
| Inventory | `GET /api/migration/documents/inventory?prefix=` | Classify a Drive prefix up to 200 supported files; answers the dry-run-style report with `snapshot_id` and `source: "drive-inventory"`; writes no shared index |
| Dry run | `POST /api/migration/documents/dry-run` | Accepts inline `files[{path, content_base64? \| text?}]` or `source_prefix`/`prefix`; stores `reports/<import_id>-dry-run.json` and answers `{import_id, phase: "dry-run", dry_run, job_id}` |
| Apply | `POST /api/migration/documents/:import_id/apply` | Applies the stored plan idempotently and answers `{import_id, phase: "verification", verification, report_key, audit_key}` |
| Resume | `POST /api/migration/documents/:import_id/resume` | Runs the same idempotent apply over the stored plan after an interruption; already applied unchanged files are skipped |
| Report | `GET /api/migration/documents/:import_id/report` | Returns the stored verification JSON (citations, redaction audit, dry run, verification) with private cache headers; `404` before an apply |

The shared `/api/migration/import/:id/apply` and `/api/migration/import/:id/report`
routes detect a stored document dry run and delegate to this implementation; the
shared report falls back to the dry-run report when no verification report has
been written yet.

**Limits and identity.** One document may be at most 16 MiB and an inline batch
at most 32 MiB (the dry-run route body limit is 46 MiB). The document id is
deterministic per source path (`UUIDv5` with the `ingest-` prefix), and the
persisted manifest `documents/index.json` maps `source_path` to SHA-256, version,
destination, document id, import id and apply time. An unchanged hash is skipped,
a changed hash increments the version, and an identical hash seen earlier in
the same batch is marked duplicate and skipped. Artifacts and reports are written
under `migration-import/documents/artifacts/{document_id}/v{version}/` and
`reports/`.

**Classification and destinations.** Priority is secret filename or detected
secret → `vault`; contract filename → `archive`; restricted filename or detected
PII → `archive`; FAQ file/heading/content → `kb`; policy/handbook → `docs` (also
projected to KB); procedure/playbook → `app` (`skill`); spreadsheet data → `app`
(`people`, `products`, `campaigns` or `xrm`); research/market analysis →
`research`; everything else → `kb`. Unsupported formats become restricted
`archive` stubs. A `docs` artifact stores `document.html`, `document.md` and
`metadata.json`; `kb` stores `kb.json`; `research` stores `research.json`; `app`
stores normalized rows in `app-<app>.json`; `archive` marks the payload
`restricted` and drops `html`, `text` and `markdown` when blocked from shared
retrieval.

**Redaction audit, secrets and citations.** Secrets (private keys, secret
markers, API/AWS/GitHub tokens, credential assignments) and PII (email, CPF,
payment card, phone) are replaced before classification, storage or KB
projection. The audit records category, rule, count and location but never the
matched value. Any secret or PII finding sets `blocked_from_shared`; only
unblocked `docs` and KB documents are written to `kb_documents` and the Docs
cited-chunk index. A `vault` artifact is only `vault-audit.json` with source
path, SHA-256, version and redaction audit — never the secret content. FAQ/Q&A
extraction supports spreadsheet Question/Answer headers, `Q:`/`A:` row pairs and
Markdown/plain-text `Q:`/`A:` blocks with sheet+row or section+line or line
citations; those entries carry the citation labels returned by cited KB search.
The Documents tab mirrors these counts (destinations, files, blocked, PII,
secrets, duplicates, FAQ entries), renders the redaction audit and classified
list, and enables Apply/Resume/Report only after a dry run.

## Opening it

Migration is a **preview** application and admin-only. Turn on the **Preview**
switch in the left sidebar, then open **Migration** from the app menu.

## Limits

- The console's job engine is not in this build; the bundle importer and legacy
  document ingestion are live.
- Admin and SuperAdmin roles are never assigned automatically by an import.
- The UI does not write to the source workspace.
- Legacy document format coverage is `.docx`, `.xlsx`, `.xls`, `.xlsb`, `.ods`
  and Markdown; other formats are archived as restricted stubs, not indexed.

## See Also

- [API / migration](../../08-rest-api-tools/generated/api-migration.md) - The live importer routes (legacy document routes are above)
- [Docs API](../../08-rest-api-tools/docs-api.md) - Citation search and DOCX revision endpoints
- [Incus migration](../../12-ecosystem-reference/incus-migration.md) - Moving BotServer itself
- [Knowledge Base Migration](../../12-ecosystem-reference/kb-migration.md) - Moving a knowledge base
- [Apps overview](./) - Stability classification for the whole suite


### Pause and resume a ZIP bundle job

In the Run tab, choose a migration ZIP and select **Upload and review**.
Alternatively, **Load sample ZIP job** creates the deterministic sample job for
the current bot. The app shows the dry-run counts and selects the new job.
Review the counts before selecting **Start job**. An API client can use
`POST /api/migration/import` with `resumable` set to `true`, then start the
returned `job_id` through `POST /api/migrations/{job_id}/start`.
Use the same bot when opening or controlling the job.

Pause waits for the current item to finish. Resume Review shows confirmed,
unresolved, untouched and skipped items with their last saved checkpoint. The
resume request carries the checkpoint and plan revisions from that review.
Changes to the stored ZIP require a fresh upload. A second operator cannot
reuse a revision after the first operator has resumed the job.

**Retry failed** checks the reviewed plan and checkpoint versions, then adds
up to ten eligible conversation or memory failures to
the next resume review. Each item can be queued once. Confirming the reviewed
checkpoint is still required to start writes.

The worker never automatically repeats a write with an unconfirmed outcome.
If a process stops during a write and the journal cannot confirm the outcome,
investigate that item before creating a replacement import. Other provider
migrations use their own execution paths.

### Read-only rollback ledgers

Rollback Review can compare coordinated PostgreSQL snapshots from both sides of
a cutover. Configure the Vault fields `rollback_source_dsn` and
`rollback_destination_dsn` at `gbo/migration/xrm` using restricted read-only
accounts. Use the source's ledger replica or export database. This view does
not reopen the frozen migration source.

Install `ops/migration-rollback-ledger.sql` in each ledger database. It provides
private append-only tables for the publisher and two views for the review
reader. Grant the publisher `USAGE` on the private schema, `SELECT` and
`INSERT` on its three tables, and permission to use temporary tables. Grant the
review reader `SELECT` on the two public views.

Both views are scoped by `job_id`, `org_id`,
`branch_id` (UUIDs), `cutover_at` (timestamptz), `cutover_revision` (text), and a
coordinated `observation_id` (UUID). Use the review's `ledger_revision` as
`cutover_revision` when publishing. It stays fixed when verification changes
the version used to confirm rollback. For cutovers recorded before that field
existed, its value is the original switch timestamp.

Publish observations on both sides with the same ID and `observed_at`. On each
side insert the observation, surface headers and versions in one transaction.
A missing or unconfirmed export must use an incomplete header or remain
unpublished.

| View | Fields in addition to the scope |
| --- | --- |
| `public.gb_migration_rollback_snapshots` | `surface` (text), `observed_at` (timestamptz), `expected_rows` (bigint), `complete` (boolean) |
| `public.gb_migration_rollback_versions` | `surface`, `record_key`, `baseline_digest`, and `current_digest` (text) |

Publish one complete header per surface only after the version rows are ready.
Use a stable opaque SHA-256 key shared by both sides, plus lowercase SHA-256
versions for each side's baseline and current content. A null digest means the
record was absent at that point. Include deletions. Publish no names, row
values, or credentials.

`scripts/publish_rollback_ledgers.py` reads the approved capture from each
ledger database using distinct PostgreSQL service entries. It deliberately uses
the source export database and never needs the frozen source's credentials.
Run `ops/migration-rollback-bind-exports.sql` in each ledger database to bind
the migration-approved export projections in their dedicated schema. Set the
psql variables `export_schema`, `export_headers`, `export_records`,
`ledger_side` and `publisher_role`. Set `ledger_side` to `source` on the
approved source export database and `destination` on the destination ledger
database. The binder creates the two read-only views and a side marker the
publisher verifies before it writes. The approved projections are regular
or materialized PostgreSQL views maintained by each deployment.

| Export view | Required fields |
| --- | --- |
| `public.gb_migration_rollback_export_headers` | Scope, `captured_at` (timestamptz), `expected_rows` (bigint), `complete` (boolean) |
| `public.gb_migration_rollback_export_records` | Scope, `record_key` and `digest` (lowercase SHA-256 text from the approved projection) |

Both exports use `job_id`, `org_id`, `branch_id`, and `capture_id` (UUIDs),
`side` (`source` or `destination`), and `surface` (text) as scope. Export
every present record under its mapped opaque key. An export is complete only
when it has a reconciled count, including an explicit zero for an empty
surface. Use the same capture UUIDs and timestamps on both sides. Keep the
baseline immutable and use a new observation UUID for each fresh capture.

Pass a scope JSON containing `job_id`, `org_id`, `branch_id`, `cutover_at`,
`cutover_revision` (the API's `ledger_revision`), `surfaces`,
`baseline_id` and `observation_id` to the publisher with
`--source-service` and `--destination-service`. Each service supplies its
credentials independently through libpq. Publication verifies both exports
before writing, derives additions and deletions from the two captures, and
writes each side in a transaction. If a connection drops after one side
commits, rerun the exact scope while the capture is fresh. The same ID can
only retry identical data. Begin a fresh coordinated capture if it expires.

The review compares the latest observation from each ledger. Coverage is
unknown while the publishers disagree or either observation is unavailable,
incomplete, inconsistent, or more than five minutes old. The review returns
aggregate counts only. Refresh before confirmation if either side publishes
a new observation.

The rollback review renders that aggregate report in place: routing and SSO are
listed separately from the records that stay at the destination, the conflicts
that need a reviewer, source-only changes and unchanged records. Destination
edits are never reversed automatically. Each unresolved group shows its owner
and review state, with the migration administrator as the default owner when
the engine reports none.

The report names the observation time and scope, and keeps the read-only
contract: opening, refreshing or closing the review never changes routing or
data. A report older than five minutes asks for a refresh, and a changed cutover
revision marks the previous assessment obsolete and blocks the rollback button
until the review is refreshed. Only the report identity is kept in memory;
record keys and digests never reach the browser.

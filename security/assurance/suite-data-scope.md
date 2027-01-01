# Suite data scope inventory

Source review for [#3664](https://github.com/generalbots/generalbots/issues/3664)
in the `ci-fast` worktree, starting at `af662714390ca98c2dd178a6d546d5821c0916f3`.
App IDs join
to the [#3655 role matrix](https://github.com/generalbots/generalbots/issues/3655).
This continuation reviewed base revision `702941789287496ba8a268c16bb2ecfa27f69c05`.
The latest source pass reviewed `origin/ci-fast` at `30c687e6eb449f3b3423f2dddb87bc9aab2c66a5`,
which includes the Vision branch checks from `f2158e60095629e9af7948ee1ded096a25395b77`.
The classified rows below were rechecked on `fd34395c1a` for the offline #3664 lane.
Roles decide which operations a caller may perform. Data scope decides which
records those operations may touch. Runtime and browser results are tracked separately.
The isolated offline fixture contract is recorded in
[Scope boundaries](#scope-boundaries-and-the-isolated-fixture-contract).

Issue #4163 records the QA ownership baseline and synthetic-fixture tracking without
turning source review into a runtime claim. Every resource group now carries a
stable ID and an operation category (`` `resource-id` · category · editable
description ``); the human description can be reworded without changing the
ID. The reviewed baseline lives in
[`security/assurance/suite-data-scope.toml`](suite-data-scope.toml), which
also holds the fixture-state inventory and any reviewed split/merge/rename
mappings. The owning team is read from the registry ownership table, and the
app set is reconciled against both the registry and
[`issues/app-contracts/apps.toml`](../../issues/app-contracts/apps.toml).
The guard emits sorted JSON on standard output with `--json` and sends
warnings to standard error. The `dynamic_tiles` section tracks Store tiles
outside the built-in app count. Each executed Rust fixture identifies its
40-character revision and test function. Browser checks remain separate.

## QA ownership baseline and fixture states

The pinned baseline at `88ca23168` has 71 registered apps: 22 with all listed
resource groups decided, 23 with a mix of decided and pending groups, and 26
with only pending groups. The inventory contains 114 resource groups: 65
decided (36 branch, 10 user, 6 local, 6 shared catalog, 4 bot and 3
organization rows) and 49 acknowledged pending groups, each with an owning
team and tracking issue `#4163`. Classification describes intended ownership;
it is not evidence of a disclosure or a successful runtime test.

The current inventory has 68 decided groups and 46 pending groups. Three
synthetic app fixtures passed, eleven await execution and 57 await authoring.
Keep retired IDs in the baseline when recording replacements in `[mappings]`.
The report includes their IDs on each replacement under `previous_ids`.

The baseline compares resource IDs. A new registry app
without a contract or inventory entry, a duplicate resource ID, a missing
source, a previously decided group reverting to `unclassified`, an
unexplained deletion, or a pending group changing state without updating the
reviewed baseline fails the guard. A reviewed split, merge or rename must
record its mapping in the manifest, which retains the old ID's attribution;
a wording-only description edit keeps the same ID. The guard also emits a
sorted JSON report with app ID, resource ID, operation category, scope,
decision status, owning team, evidence type, opaque source reference and
tracking issue. The JSON fixture summary separates `authored`,
`source_checked`, `executed_pass`, `executed_fail`, `skipped` and
`browser_pending`; an executed result is rejected unless it carries its
revision and matching fixture reference.

## Access policy

- Resolve the caller and branch from verified server context. The shared
  [resolver](../../botserver/crates/botsecurity-core/src/scope.rs) prefers a
  verified branch claim, then resolves verified JWT or cached session email
  through the contact and user binding. Review current membership separately
  for branch selection and delegated access.
- Apply the same owner predicate to JSON and rendered fragments, including
  detail, counts, pagination, suggestions, exports, writes and attachment
  references. For tenant data, unresolved required scope should deny the
  operation or return an empty scoped result. Default and nil fallbacks in
  the inventory describe current behavior and require review.
- An organization-wide resource requires verified organization context. The
  [shared access policy](../../botserver/crates/botsecurity-auth/src/access_policy.rs)
  also checks branch for branch-owned resources. Explicitly shared catalog
  records and recipient grants have their own visibility predicates.
- Retain the intended resource owner when queuing work and recheck current
  permissions when it runs. Classic schedules verify the stored trigger's
  branch against the owning bot and reject incomplete tenant scope. This
  proves the source-level bot binding for that path. User permission
  revalidation after branch switching remains unverified.

## Scope boundaries and the isolated fixture contract

The offline Rust port
[`scope_contract.rs`](../../scripts/botcheck/src/bin/ui_tests_batch_35/scope_contract.rs)
and its synthetic fixture
[`scope_fixture.rs`](../../scripts/botcheck/src/bin/ui_tests_batch_35/scope_fixture.rs)
drive synthetic rows through the same boundary the inventory names. It is a
source and documentation contract, not a runtime or browser verdict.

| Boundary | Visible when | Mutation destination | Missing context |
| --- | --- | --- | --- |
| `user` | The record owner equals the verified user id. Cross-owner reads need a grant. | The verified owner namespace only. | Deny (`401`); no shared or default owner. |
| `bot` | The record's bot belongs to the verified organization and branch. | The owning bot, never a process-global default. | Deny or an empty scoped result. |
| `branch` | The record branch is in the caller's approved branch set and equals the selected branch for that request. | The selected branch from verified context. A body or query branch may only confirm it. | Deny; never broaden to every authorized branch. |
| `organization` | The record organization equals the verified organization. | The verified organization. | Deny; a nil organization is not a wildcard. |
| `shared catalog` | The record is an explicitly public/shared catalog row. | Read-only; writes still use the owning service scope. | Public read stays public; a private write is denied. |
| `local` | The browser profile owns the state. | Browser storage only. | No server request is made. |
| `unclassified` | Nothing is asserted. | Nothing is asserted. | Treat as deny until a row is classified. |

The fixture set covers two branches of one organization, a second
organization, one shared catalog row and a user with approved access to both
branches. It checks filtered rows, counts, a second page, the write
destination, a delayed job re-authorized after a branch switch, and an
unclassified resource that must not become visible by accident. Personal
records are varied by owner id so a second user in the same branch sees
nothing.

The CI guard
[`suite_data_scope_check`](../../scripts/botcheck/src/bin/suite_tools/suite_data_scope.rs)
(run through `suite-tools suite_data_scope_check`) also requires a classified
row to cite a source that names its boundary token
(`branch`, `org`, `user`/`owner`, `bot`, or `catalog`/`public`/`nil`/`shared`).
Its built-in fixtures prove the gate fails on an invalid label, a foreign app,
a duplicate resource, a missing source, a source that does not carry the
declared scope, a new unowned ID, a classification loss and an unreviewed
deletion, while a reviewed mapping is accepted. `unclassified` rows are
reported by name with their owner and tracking issue; they remain the work
queue and do not fail the build.

## Registry inventory

Owner scope describes the cited resource. `unclassified` means the resource
has a source lead and still needs an ownership decision or additional tracing.
Each resource cell starts with a stable ID and operation category
(`read`, `read_write`, `execute`, `background` or `local`) followed by the
editable description. The CI guard checks registry, app contract and inventory
membership (71 apps), duplicate resource IDs, scope labels, source file
references, that a classified row cites a source naming its boundary token,
and the reviewed baseline/mapping sets in `suite-data-scope.toml`. It reports
each unclassified row at its inventory line, with its owner and `#4163` issue,
as a warning annotation in GitHub Actions. Its built-in fixtures prove the
gate fails on an invalid label, a foreign app, a duplicate resource, a missing
source and a source that does not carry the declared scope, plus baseline
loss, deletion and unreviewed add cases. Each row records source observations
or gaps, and source review alone provides no runtime verdict.

| App ID | Resource and operations | Owner scope | Source files | Observed behavior or gap |
| --- | --- | --- | --- | --- |
| about | `product-metadata` · read · Product metadata and OS update surface | unclassified | `botui/ui/suite/about/about.html` | Resolve the metadata and update scopes independently. |
| analytics | `reports-document-analytics` · read · Reports and document analytics | unclassified | `botui/ui/suite/analytics/analytics.html` | Resolve report and export ownership. |
| approvals | `requests-references-sla` · read_write · Approval requests, document references and SLA sweep | unclassified | `botui/ui/suite/approvals/approvals.html` | Trace grants and delayed sweep scope. |
| attendant | `roster-list` · read · Attendance agent roster list | branch | `botserver/crates/botattendance/src/routes.rs`, `botserver/crates/botattendance/src/queue_handlers/agents.rs` | The roster query filters agent status by the branch returned by the configured default-bot resolver. Verify caller branch selection separately. |
| attendant | `queue-actions-streams` · read_write · Attendance queue, agent joins and assignments, transfers and streams | unclassified | `botserver/crates/botattendance/src/routes.rs`, `botserver/crates/botattendance/src/queue_handlers/list_queue.rs`, `botui/ui/suite/attendant/index.html` | The queue list applies a branch predicate only when default-bot resolution returns a non-nil branch. Trace queue actions, messages, LLM assistance and WebSocket scope. |
| automations | `classic-trigger-execution` · execute · Classic scheduled trigger and script execution | bot | `botserver/crates/botcore/src/automation/mod.rs` | Execution looks up the owning bot in the stored branch and rejects missing or inconsistent tenant IDs. User permission revalidation is unverified. |
| automations | `schedule-management-history` · read_write · Schedule management, run history, retries and conversation autotasks | branch | `botserver/crates/botautomation/src/api.rs`, `botserver/crates/botautomation/src/engine/mod.rs`, `botserver/crates/botautomation/src/scheduler.rs`, `botui/ui/suite/automations/automations.html` | Management takes organization, branch and owner from verified claims. Delayed user work persists owner, org and branch and is re-authorized at fire time. The targeted retry endpoint locks the parent run and reuses one parent_run_id child per parent while only replaying failed non-delivery steps. Run history and autotask UI reuse that server scope; the inactive sample fixture seeds skipped delivery outcomes only. |
| banking | `accounts-statements` · read_write · Account listing, account writes, statement list and download | branch | `botserver/crates/botbanking/src/branch_scope.rs`, `botserver/crates/botbanking/src/accounts_pix/default_account_type.rs`, `botserver/crates/botbanking/src/accounts_pix/default_statement_format.rs` | Account changes and statement reads bind branch ownership; a statement download checks both its ID and branch. |
| banking | `reconciliation-refresh-reports` · background · Reconciliation, background refresh and financial report provenance | unclassified | `botui/ui/suite/banking/banking.html` | Trace reconciliation inputs, downstream work and report scope separately. |
| billing | `statistics-quotes` · read_write · Invoice and payment statistics, quote changes | branch | `botserver/crates/botbilling/src/api/accept_quote.rs` | Queries filter by branch. These paths fall back to default bot context when the resolver returns no branch. |
| billing | `detail-fragments-mutations` · read_write · Invoice and payment detail, fragments and other mutations | unclassified | `botserver/crates/botbilling/src/erp_ui.rs`, `botui/ui/suite/billing/billing.html` | Trace API and rendered results independently of the statistics queries. |
| browser | `sessions-vm-memory` · read_write · Browser sessions, VM and Vibe browser memory | unclassified | `botui/ui/suite/browser/browser.html` | Trace session owner across browser and VM services. |
| calculator | `state-preferences` · local · Calculator state and preferences | local | `botui/ui/suite/calculator/modules/01_state.js` | Stored in browser local storage. |
| calendar | `calendars-events` · read_write · Calendars and events | bot | `botserver/crates/botcalendar/src/scope.rs`, `botserver/crates/botcalendar/src/handlers/events.rs`, `botserver/crates/botcalendar/src/handlers/calendars.rs` | Reads use org and bot. Writes store branch too and the calendar reference guard checks all three. The resolver retains nil fallbacks. |
| calendar | `import-availability-notifications` · read_write · Import, availability, notifications and rendered fragments | unclassified | `botui/ui/suite/calendar/calendar.html`, `botserver/crates/botcalendar/src/handlers/notify.rs` | Verify parity with calendar and event scope, including cross-service contact lookups. |
| campaigns | `campaign-list-create` · read_write · Marketing campaign list and create | branch | `botserver/crates/botmarketing/src/campaigns.rs`, `botserver/crates/botmarketing/src/routes.rs` | List filters on branch and create stores it. Both can fall back to default scope. |
| campaigns | `recipients-delivery-history` · read_write · Recipients, publication, delivery and event history | unclassified | `botserver/crates/botmarketing/src/routes.rs` | Trace these operations and worker permission rechecks separately. |
| canvas | `canvases-collaborators-files` · read_write · Canvases, collaborators and file operations | unclassified | `botui/ui/suite/canvas/canvas.html` | Trace canvas ACLs and underlying file scope separately. |
| chat | `conversations-settings-attachments` · read_write · Conversations, model settings and attachments | unclassified | `botui/ui/suite/partials/chat.html`, `botserver/crates/botsampledata/src/db/seed_chat.rs`, `botserver/src/llm/sample_chat_fixture.rs` | Trace history, WebSocket identity, files and linked agent services. Sample boot seeding adds two deterministic localized sample-branch conversations (one with attachment metadata) and the sample bot fixture config; the gated fixture provider answers only the configured sample bot without network or paid model calls. History and ownership remain server-scoped. |
| clock | `state-preferences` · local · Clock state and preferences | local | `botui/ui/suite/clock/clock-modes.js`, `botui/ui/suite/clock/clock-compare.js` | Clock state lives in the browser. Clock Compare consults the auth endpoint for identity. |
| database | `connections-schema-rows` · read_write · Database connections, schema and rows | unclassified | `botui/ui/suite/database/database.html` | Trace connection, database and row ownership. |
| designer | `artifacts-file-reads-saves` · read_write · Designer artifacts and file reads or saves | unclassified | `botui/ui/suite/designer.html` | Trace designer data, generated artifacts and file access. |
| desktop | `connections-sessions` · read_write · Remote desktop connections and sessions | unclassified | `botui/ui/suite/desktop/vdi.html` | Trace managed connections and delegated VM session identity. |
| docs | `documents-sharing-autosave-translation` · read_write · Documents, shared records, autosave and translation | user | `botserver/src/docs/user_middleware.rs`, `botserver/src/security/office_owner.rs`, `botui/ui/suite/docs/docs.html` | Objects live under `users/{verified owner}/docs`. Sharing is an explicit grant inside the organization ACL, never a shared fallback owner. An unverified request is denied. Translation output follows the same owner. |
| drive | `personal-file-reads` · read · Personal file reads and recipient grants | user | `botserver/crates/botdrive/src/drive_handlers/read_scope.rs` | Owner-scoped reads resolve the owner namespace. Cross-owner reads require a grant in the traced personal read path. |
| drive | `bot-storage-location` · read · Bot file storage location | bot | `botserver/crates/botdrive/src/drive_handlers/bucket_scope.rs` | Resolves canonical storage using bot, branch and organization records. Listing and mutation authorization require separate evidence. |
| drive | `lists-versions-connectors` · read_write · File lists, versions, mutations, attachments and connectors | unclassified | `botui/ui/suite/drive/drive.html` | Trace each storage surface and operation separately from personal file reads. |
| editor | `buffers-projects-writes` · read_write · Editor buffers, Vibe projects and file writes | unclassified | `botui/ui/suite/editor.html` | Trace editor and file service authorization. |
| events | `dead-letters-publish-replay` · read_write · Office dead letters, publish, replay and stream scope | branch | `botserver/src/main_module/routes/feature_merge_platform/events_scope.rs`, `botserver/src/main_module/routes/feature_merge_platform/commerce.rs`, `botserver/src/main_module/routes/feature_merge_platform/events_stream.rs` | Uses an organization and branch pair from verified context. Missing scope stops scoped operations. Delayed delivery and revocation behavior remain unverified. |
| fraud | `alerts-rules` · read_write · Alerts and fraud rules | branch | `botserver/crates/botfraud/src/engine.rs`, `botui/ui/suite/fraud/fraud.html` | Rule, block and velocity reads and writes carry the branch. Alert projections reuse the same engine. UI text and status filters do not widen the server scope. |
| goals | `org-units` · read · Organization-unit list, detail and memberships | branch | `botserver/crates/botanalytics/src/goals/org_unit_store.rs` | Queries filter on both organization and branch. |
| goals | `business-plan-versions` · read_write · Company business plan versioning | organization | `botserver/crates/botanalytics/src/business_plan.rs`, `botui/ui/suite/goals/modules/16_business_plan.js` | Current version is keyed by organization and language. Reads also filter by branch. Review the default bot context and the read/write difference. |
| goals | `objectives-export` · read · Objective list, detail and export | branch | `botserver/crates/botanalytics/src/goals/list_objectives.rs`, `botserver/crates/botanalytics/src/goals/export.rs`, `botserver/crates/botanalytics/src/goals/export_scope.rs` | These paths filter on organization and branch. Organization visibility and the admin export mode both stay within the selected branch. Verify the injected context and rendered results. |
| goals | `key-results-reports-suggestions` · read_write · Key result changes, reports and suggestions | unclassified | `botserver/crates/botanalytics/src/goals/routes.rs`, `botui/ui/suite/goals/goals.html` | Trace changes, side effects and secondary result sets independently of the export predicate. |
| handoff | `queues-transfers-transcripts` · read_write · Queues, transfers, transcripts and analytics | branch | `botserver/crates/bothandoff/src/storage.rs`, `botserver/crates/bothandoff/src/auth.rs`, `botui/ui/suite/handoff/handoff.html` | Queue, transfer and transcript rows carry the caller branch; authorization resolves through the same helper. Linked downstream records still need their own trace. |
| hr | `employees-directory` · read · Employees and People directory | branch | `botserver/crates/bothr/src/dashboard.rs`, `botserver/crates/bothr/src/storage.rs`, `botui/ui/suite/hr/hr.html` | Dashboard and employee queries carry the branch. The dashboard response publishes its org and branch and the UI drops a snapshot when they change. Payroll and linked People lookups still need an independent trace. |
| integrations | `transfers-mcp-tokens` · read_write · External drive transfers, MCP sources and integration metadata | branch | `botserver/crates/botintegrations/src/storage.rs`, `botserver/crates/botintegrations/src/token_refresh.rs`, `botui/ui/suite/integrations/integrations.html` | Configured integrations, transfer rows and token refresh carry the branch. Integrations connectors and ETL jobs are shared by branch and bot. Opt-in debug startup seeds inert examples only for the verified sample tenant, organization, branch and bot. The primary sample user owns the personal examples. The personal API keys, webhooks and delivery history in the same UI are scoped to the signed-in owner across bots (see `botserver/src/apps/integration_catalog/access_keys.rs` and `webhooks.rs`). MCP source metadata that is meant to be catalog-wide still needs its own row rather than inheriting this one. |
| jukebox | `audio-jobs` · execute · Generated audio and jobs | unclassified | `botui/ui/suite/jukebox/jukebox.html` | Trace artifact ownership and queued generation. |
| kyc | `verifications-signatures-certificates` · read_write · Verifications, signatures and certificates | branch | `botserver/crates/botkyc/src/decisions.rs`, `botserver/crates/botkyc/src/timeline.rs`, `botui/ui/suite/kyc/kyc.html` | Verification, signature and decision rows carry the branch, including by-id reads. Certificate and artifact ownership still need a separate trace. |
| learn | `courses-progress-certifications` · read_write · Courses, progress and certifications | unclassified | `botui/ui/suite/learn/learn-app.html` | Catalog and paths use the verified branch. Enrollment, attempts, badges and certificates belong to the signed-in learner. Certification requires lessons and passing scores. |
| lists | `crud-segment-previews` · read_write · Marketing list CRUD and segment previews | branch | `botserver/crates/botmarketing/src/lists.rs`, `botserver/crates/botmarketing/src/routes.rs` | List lookups and segment queries use a branch. The caller resolver retains the default branch fallback. |
| lists | `members-search-refresh` · read_write · List members, contact search and scheduled refresh | unclassified | `botserver/crates/botmarketing/src/routes.rs` | Trace membership, suggestions and any deferred refresh separately. |
| mail | `account-list` · read · Active email account list | user | `botserver/crates/botemail/src/handlers/account_list.rs` | Requires session identity and filters active accounts by user ID. |
| mail | `messages-accounts-drafts-attachments` · read_write · Messages, account changes, drafts, attachments, rules, signatures and fixture seed | user | `botserver/crates/botemail/src/handlers/messages/list_messages.rs`, `botserver/crates/botemail/src/draft_handler.rs`, `botserver/crates/botemail/src/fixture.rs`, `botserver/crates/botemail/src/fixture_seed.rs`, `botserver/crates/botemail/src/signature_list.rs`, `botui/ui/suite/mail/mail.html` | Every mailbox read, send, draft, attachment, rule and signature query binds the verified session `user_id` or owner account; the release-safe `POST /api/ui/email/fixture` seeds deterministic owner/branch-scoped local rows only for the caller and never contacts SMTP/IMAP. The demo mailbox accepts sends into its own Sent store without outbound delivery; cleanup deletes by owned row and rule deletion checks `user_id`. |
| meet | `conversations-trunks-moderation` · read_write · Conversations, trunks, moderation, rooms, polls, chat and transcripts | branch | `botserver/crates/botmeet/src/conversation_access.rs`, `botserver/crates/botmeet/src/recording_routes.rs`, `botserver/crates/botmeet/src/recording_transcript_routes.rs`, `botserver/crates/botmeet/src/voice_start.rs`, `botserver/crates/botmeet/src/join_membership.rs`, `botserver/crates/botmeet/src/polls.rs`, `botserver/crates/botmeet/src/room_chat.rs`, `botui/ui/suite/meet/meet.html` | Rooms, conversations, recordings, polls, room chat and saved transcripts carry organization and branch scope with verified membership or host checks; the #4754 fixture seeds synthetic metadata-only rows only. Participant identity, provider credentials and moderation grants remain unverified. |
| memory | `owned-items-import-export` · read_write · Owned items, list and detail, changes, import and export | user | `botserver/crates/botmemory/src/api.rs`, `botserver/crates/botmemory/src/store.rs`, `botserver/crates/botmemory/src/import.rs` | The caller user ID binds changes, imported ownership and export counts. Import checks the caller's branch. A peer may see a shared item without being able to change or export it. Denied and missing item writes share a localized error. |
| memory | `branch-shared-visibility` · read · Branch-shared item visibility in list and detail | branch | `botserver/crates/botmemory/src/api.rs`, `botserver/crates/botmemory/src/store.rs` | Cross-owner visibility requires a branch-shared row and matching branch before list pagination. The middleware identity path supplies no branch. The verified Bearer fallback can supply one. |
| memory | `delegated-chat-attachments` · read_write · Delegated Chat attachment and recall | unclassified | `botui/ui/suite/memory/memory-review.js`, `botserver/crates/botmemory/src/store.rs` | Trace the branch passed by Chat recall and the owner context where the attached content lands. |
| migration | `jobs-source-data` · execute · Migration jobs and cross-service source data | unclassified | `botui/ui/suite/migration/migration.html` | Trace owner context across queued jobs and referenced services. |
| minutes | `lists-rendered-views` · read · Meeting, transcript, document, signature and attendance lists and their rendered views | branch | `botserver/crates/botminutes/src/handlers.rs`, `botserver/crates/botuifragments/src/ui_fragments/minutes_app.rs` | List handlers bind the claimed branch with a nil fallback, and the cited views call those handlers. The upcoming count comes from the returned list. Legacy Meet transcripts can use the room branch. Signature parent joins need separate review. |
| minutes | `forms-updates-templates` · read_write · Form creates, document and meeting updates, and template-created documents | branch | `botserver/crates/botminutes/src/forms.rs`, `botserver/crates/botminutes/src/handlers.rs`, `botserver/crates/botuifragments/src/ui_fragments/minutes_app_forms.rs` | Form inserts store the resolved branch and direct document and meeting updates filter by ID and branch. Template application stores the claimed branch with a nil fallback. |
| minutes | `template-gallery` · read · Built-in template gallery | shared catalog | `botserver/crates/botuifragments/src/ui_fragments/minutes_app.rs` | The gallery renders fixed template cards without a tenant lookup. |
| minutes | `parent-references-export` · read_write · Parent references, meeting start, action completion, detail and export | unclassified | `botserver/crates/botminutes/src/handlers.rs`, `botserver/crates/botminutes/src/forms.rs`, `botserver/crates/botuifragments/src/ui_fragments/minutes_app_forms.rs` | Review linked meetings and documents, the meeting-start upsert, other fragment mutations and export independently of the branch on newly written rows. |
| monitoring | `metrics-resources-alerts-exports` · read · Live metrics, resources, alerts and exports | unclassified | `botserver/crates/botmonitoring/src/fixture_activity.rs`, `botserver/crates/botsecurity-auth/src/rbac_middleware/routes_admin.rs` | Live host readings require an administrator. Only the synthetic activity is scoped by organization and active branch. Administrator actions on the sample timeline stay in process memory and reset on restart. |
| notepad | `content-recovery-export` · local · Note content, recovery and text export | local | `botui/ui/suite/notepad/notepad.js`, `botui/ui/suite/notepad/modules/30_recovery.js`, `botui/ui/suite/notepad/modules/26_export.js` | Uses browser storage and a local download. Browser profile and legacy local state need fixture review. |
| notes | `sticky-notes` · read_write · Sticky notes, reminders, groups and board settings | user | `botserver/src/main_module/routes/notes_routes.rs`, `botserver/migrations/7.0.3-app-notes-state/up.sql` | PostgreSQL stores note content and revisions, plus per-user reminders, pins, group membership, and board preferences. Owners and editors can mutate notes; viewers can read; only owners can delete. Migration 7.0.7 scopes notes and personal state to the authenticated account, organization and branch. Grants only apply within that scope. Note responses omit the owner identifier. Legacy browser state imports once per user and browser client. |
| o365 | `connectors-calendar-drives-sync` · read_write · Office connectors, calendar, drives and sync | unclassified | `botui/ui/suite/o365/o365.html` | Trace provider identity and deferred sync permissions. |
| paper | `documents-search-export` · read_write · Document list, search, detail, history, save, import, autosave, restore, fixture seed, delete and export | user | `botserver/src/paper/user_middleware.rs`, `botserver/crates/botpaper/src/handlers.rs`, `botserver/crates/botpaper/src/fixture.rs`, `botserver/crates/botpaper/src/history_handlers.rs`, `botserver/crates/botpaper/src/storage.rs`, `botserver/crates/botpaper/src/export.rs` | Every document, history, fixture and export action uses the verified `PaperUser` owner prefix; dynamic routes use Axum 0.7 `:id` parameters and the export copy stays under that owner's export prefix. The release-safe `POST /api/ui/paper/fixture` seeds only under the verified caller owner with a branch/owner-scoped deterministic id and is idempotent; the sample boot fixture is tenant, branch and owner scoped. |
| paper | `bot-bucket-ai-actions` · read_write · Bot bucket binding, version restore and AI writing actions | user | `botserver/src/main_module/routes/feature_routers/resolve_default_bot_id.rs`, `botserver/crates/botpaper/src/auth.rs`, `botserver/crates/botpaper/src/ai_handlers.rs`, `botserver/crates/botpaper/src/history_handlers.rs` | Paper binds storage to the configured bot bucket while every handler, including version restore and AI actions, requires the verified `PaperUser` owner id. AI actions send only the user-selected text to the configured provider; no shared fallback owner exists. |
| people | `records-directory-export` · read · People records, directory counts and CSV or ZIP export | branch | `botserver/crates/botpeople/src/list_people.rs`, `botserver/crates/botpeople/src/request_scope.rs`, `botserver/crates/botpeople/src/export.rs` | The directory and exports use the active branch. People management and bulk exports require administrator access. Contact imports use the verified branch for branch_id and the legacy xrm_contacts.org_id branch foreign key. |
| people | `hr-xrm-lookups-fragments` · read · HR and XRM lookups, related records and fragments | unclassified | `botui/ui/suite/people/people.html`, `botserver/crates/botpeople/src/list_time_off.rs` | Trace secondary operations and service boundaries independently. |
| photos | `drive-photos-shares` · read_write · Drive photos, uploads, downloads and shares | user | `botserver/crates/botdrive/src/drive_handlers/read_scope.rs`, `botui/ui/suite/photos/photos.html` | Personal media reads resolve the owner namespace; a cross-owner read is served only through a matching Drive grant. A mixed or unknown owner is refused. Albums belong to one account and browser profile. Changing accounts clears pending edits. |
| plan | `plans-tasks-content` · read_write · Plans, tasks and generated planning content | branch | `botserver/crates/botplan/src/auth.rs`, `botui/ui/suite/plan/plan.html` | A plan is visible to its owner or a member and is bound to the verified branch. The socket refuses a missing or foreign identity; branchless suite sessions see only branchless plans. |
| player | `playlists-playback-media` · read_write · Playlists, playbacks and Drive media | unclassified | `botui/ui/suite/player/player.html` | Personal Drive authorizes file reads. Private playlists are owner-filtered, shared playlists expose references within a branch. Playback events record user, media path and optional playlist item. |
| plugins | `fragments-management` · read_write · Plugin fragments and management state | unclassified | `botui/ui/suite/plugins/plugins.html` | Administrators manage signed manifests under plugins/ in the configured bot bucket. Installation and activation are separate from runtime registration. The sample action preserves existing objects. |
| pos | `orders-products` · read_write · Orders and products | branch | `botserver/crates/botpos/src/branch_scope.rs`, `botserver/crates/botpos/src/handlers.rs`, `botui/ui/suite/pos/pos.html` | Orders, stock and product lookups use the caller branch. The shared Products catalog remains a separate row. |
| preview | `file-preview-save` · read_write · File preview and save to Drive | unclassified | `botui/ui/suite/partials/preview.html` | Generated artifacts use the conversation and path. Sample reads require the owner, branch membership or administrator access. Share checks session ownership, Save writes to personal Drive, and recent entries are scoped to the account and workspace. |
| products | `product-core-changes` · read_write · Product list, detail and core item changes | branch | `botserver/crates/botproducts/src/create_product.rs`, `botserver/crates/botproducts/src/write_scope.rs`, `botserver/crates/botproducts/src/handle_products_items.rs` | Core writes require verified branch scope. List and rendered items have different fallback behavior, including credential transport differences. |
| products | `public-storefront-catalog` · read · Public storefront item catalog | shared catalog | `botserver/crates/botproducts/src/create_product.rs` | The no-Bearer list selects active public nil-branch rows. Verify that unresolved credentials and the cookie-only desktop path preserve the intended public predicate. |
| products | `services-inventory-prices` · read · Services, inventory, prices, counts and suggestions | unclassified | `botserver/crates/botproducts/src/list_price_lists.rs`, `botserver/crates/botproducts/src/handle_product_detail_view.rs`, `botserver/crates/botproducts/src/routes.rs` | Trace each operation and fragment, including auxiliary stock and POS paths. |
| project | `projects-tasks-imports` · read_write · Projects, tasks, fragments and imports | unclassified | `botui/ui/suite/project/project.html` | Trace project and task access and import destination. |
| recycle | `drive-trash-restore` · read_write · Drive trash, restore and deletion | user | `botserver/crates/botdrive/src/drive_handlers/list_trash.rs`, `botserver/crates/botdrive/src/drive_handlers/trash_preview.rs`, `botserver/crates/botdrive/src/drive_handlers/trash_empty.rs` | Listing and mutations use the effective owner. Only platform admins may override it. Restore uses the saved trash destination. |
| research | `collections-saved-answers` · read_write · Collection list, detail, creation, source counts and saved-answer shares | bot | `botserver/crates/botresearch/src/bot_scope_clause.rs`, `botserver/crates/botresearch/src/share.rs` | The resolver selects the default bot for the verified branch. Collection reads and source counts use the bot predicate. Saved-answer creation and reopening require resolved bot scope. |
| research | `recent-searches-trending` · read · Recent searches and trending counts | branch | `botserver/crates/botresearch/src/handle_search.rs` | Search history records a branch and both history fragments query by branch. Review their nil fallback and parity with the search resolver. |
| research | `search-export-paper` · read_write · Search results, citation export and linked Paper actions | unclassified | `botserver/crates/botresearch/src/handle_search.rs`, `botserver/crates/botresearch/src/lib.rs`, `botui/ui/suite/research/research.html` | Verify scope consistently covers every search result and trace export and delegated Paper access. |
| retail | `branches-stock-promotions` · read_write · Branches, stock, promotions and suppliers | branch | `botserver/crates/botretail/src/mutations.rs`, `botserver/crates/botretail/src/stock_tests.rs`, `botui/ui/suite/retail/retail.html` | Branch, stock and promotion writes store the verified caller branch. The app lists only authorized branches and filters the all-branches view client-side over that list. Supplier ownership still needs its own trace. |
| settings | `account-model-system-protection` · read_write · Account, model, system and protection settings | unclassified | `botui/ui/suite/settings/index.html` | Profile, preferences, memory and subscription status use the signed-in identity. User and group administration require an administrator session. Disconnected providers expose no credentials. |
| sheet | `workbooks-worksheets-drive-imports` · read_write · Workbooks, worksheets and Drive imports | unclassified | `botui/ui/suite/sheet/sheet.html` | Trace workbook owner and delegated Drive operations. |
| slides | `presentations-media-generated` · read_write · Presentations, media and generated slides | user | `botserver/src/slides/user_middleware.rs`, `botserver/src/security/office_owner.rs`, `botserver/crates/botslides/src/handlers/fixture.rs`, `botui/ui/suite/slides/slides.html` | Presentations live under `users/{verified owner}/presentations`; the legacy shared prefix is quarantined. Loads verify the stored owner, and an unverified request is denied. The release-safe `POST /api/slides/fixture` writes only into the verified caller owner namespace with a branch/owner-scoped deterministic id. |
| social | `posts-feeds-communities` · read_write · Posts, feeds and communities | unclassified | `botui/ui/suite/social/social.html` | Communities and posts use the signed-in organization, bot and branch. Visibility and membership also govern replies, reactions and analytics. |
| store | `built-in-metadata` · read · Built-in app metadata | shared catalog | `botserver/src/apps/catalog_handler.rs`, `botserver/src/apps/registry/mod.rs` | Registry metadata is shared. Product and launch visibility affect the catalog projection. |
| store | `installed-browser-list` · local · Installed app list in the browser | local | `botui/ui/suite/store/store.js` | Fresh profiles restore available installations from the principal's server snapshot. Existing browser choices take precedence. Pins share the desktop launcher's ordered gb-pinned-launcher list. Initial Chat and Drive memberships belong only to the primary demo account in the sample organization and branch. |
| store | `install-popularity-tiles` · read · Install popularity and dynamic tiles | unclassified | `botserver/src/apps/store_state.rs`, `botserver/src/apps/install_handler.rs`, `botserver/src/apps/catalog_handler.rs` | In-memory popularity counts use organization and branch IDs, with nil fallback for missing scope fields. Dynamic tile ownership still needs review. |
| tasks | `tasks-autotasks-goal-links` · read_write · Tasks, autotasks, directory suggestions and goal links | branch | `botserver/crates/bottasks/src/task_api/handlers.rs`, `botserver/crates/bottasks/src/task_api/engine.rs`, `botui/ui/suite/tasks/tasks.html` | List, counts, detail, dependencies, writes and assignee candidates all constrain the branch; a by-id read outside it is a not-found. A missing claim falls back to the configured default branch, never to another tenant. Task edits include the cumulative `actual_hours` total under the same branch and revision checks. |
| tax | `fiscal-documents-calculations` · read_write · Fiscal document lists and creates, NF-e authorization, SPED period list and calculation history | branch | `botserver/crates/bottax/src/routes.rs`, `botserver/crates/bottax/src/handlers.rs`, `botserver/crates/bottax/src/branch_scope.rs` | Lists and persisted calculations bind the branch. NF-e authorization binds record ID and branch. The resolver requires a verified JWT and uses nil when its branch claim is absent. |
| tax | `active-branch-rates` · read · Active branch billing rates used for calculations | branch | `botserver/crates/bottax/src/storage.rs`, `botserver/crates/bottax/src/handlers.rs` | The loader selects the requested branch, or the oldest default-bot branch for nil scope, and includes active shared rates. |
| tax | `shared-billing-rates` · read · Shared billing rates and built-in rate defaults | shared catalog | `botserver/crates/bottax/src/storage.rs`, `botserver/crates/bottax/src/handlers.rs` | The loader includes active null-branch rate rows for either branch path. The calculation handler uses built-in defaults when the loader yields no rates. |
| tax | `referenced-services-chat` · read_write · Referenced services and delegated chat calculations | unclassified | `botserver/crates/bottax/src/handlers.rs` | Trace linked service ownership and the chat calculation caller independently. The cited Tax router exposes a SPED period list. |
| terminal | `sessions-projects` · execute · Terminal and Vibe project sessions | unclassified | `botui/ui/suite/partials/terminal.html` | Trace execution session ownership and project binding. |
| tickets | `api-cards-detail-counts` · read · Support ticket API, cards, detail and counts | branch | `botserver/crates/bottickets/src/get_bot_context.rs`, `botserver/crates/bottickets/src/request_scope.rs`, `botserver/crates/bottickets/src/ui/handle_tickets_cards.rs`, `botserver/crates/bottickets/src/ui/handle_stats_by_status.rs` | The traced API and UI queries use branch scope. The resolver retains a default-bot fallback. |
| tickets | `side-effects-attachments-slas` · read_write · Ticket side effects, comments, attachments, SLAs and ITSM | unclassified | `botserver/crates/bottickets/src/list_categories.rs`, `botserver/crates/bottickets/src/itsm/configure_itsm_routes.rs` | Trace linked records, attachment access and background processing. |
| timeclock | `entries-hr-lookup` · read_write · Timeclock entries and HR employee lookup | branch | `botserver/crates/bottimeclock/src/handlers.rs`, `botserver/crates/bottimeclock/src/reconcile.rs`, `botui/ui/suite/timeclock/timeclock.html` | Entries and reconciliation filter the caller branch. The linked HR employee lookup still needs an independent trace. |
| timer | `state-routines-preferences` · local · Timer state, routines and preferences | local | `botui/ui/suite/timer/modules/10_storage.js` | Browser-local countdown, routines and Chat opt-in keyed by workspace, branch and user. Unscoped standalone keys stay separate. Fresh scopes get 25/5/1 minute presets once (#4783). |
| translation | `picker-metadata` · read · Strategy and language picker metadata | shared catalog | `botserver/src/main_module/translation/handlers/read.rs` | The picker projects static strategy and language definitions without a caller-specific query. |
| translation | `drafts-glossaries-results` · read_write · Drafts, versions, glossaries, spend, execution and results | user | `botserver/src/main_module/translation/handlers.rs`, `botserver/src/main_module/translation/handlers/read.rs`, `botserver/src/main_module/translation/handlers/jobs.rs`, `botserver/src/main_module/translation/handlers/glossary.rs`, `botserver/src/main_module/translation/handlers/run.rs`, `botserver/src/main_module/translation/handlers/stream.rs` | The handlers derive the owner key from the authenticated user ID and pass it into storage lookups and writes. Verify permission rechecks during long-running work. |
| translation | `linked-source-destinations` · read_write · Linked source documents, chat turns and attachment destinations | unclassified | `botserver/src/main_module/translation/handlers/jobs.rs`, `botui/ui/suite/translation/translation.html` | Trace delegated source and destination permissions separately from draft ownership. |
| vault | `credential-metadata-import` · read_write · Credential metadata list, search, pagination, detail, writes and import | organization | `botserver/src/vault/handlers_items.rs`, `botserver/src/vault/handlers_import.rs`, `botserver/src/vault/acl.rs`, `botserver/src/vault/models.rs` | Queries bind caller organization, with a nil fallback. Within that organization, reads use owner, recipient grant or admin access, and management uses owner or admin access. Admin import matches and updates metadata within the organization. |
| vault | `reveal-rotation` · read_write · Credential reveal and rotation | organization | `botserver/src/vault/handlers_secrets.rs`, `botserver/src/vault/acl.rs` | Both start with an item lookup by ID and caller organization and require step-up. Reveal checks owner, revealer grant or admin, and rotation checks owner or admin. |
| vault | `share-recipient-binding` · read_write · Share recipient eligibility and secret backend binding | unclassified | `botserver/src/vault/handlers_items.rs`, `botserver/src/vault/handlers_secrets.rs` | Trace recipient organization eligibility and backing secret namespace independently of the item lookup. |
| vibe | `projects-runs-sessions` · execute · Projects, runs, database and browser sessions | unclassified | `botui/ui/suite/partials/vibe.html` | Trace owner context across delegated services and jobs. |
| video | `jobs-exports-cameras` · execute · Video jobs, exports and camera resources | unclassified | `botui/ui/suite/video/video.html` | Trace artifact, device and queued work ownership separately. |
| vision | `analysis-history-images` · read_write · Image analysis, history, individual recorded runs and original images | branch | `botserver/crates/botvision/src/handlers.rs` | Image records and layout jobs use verified branch claims or the active branch resolved from the session organization. Missing or nil scope returns 403. Individual lookups bind the branch and record ID. |
| vision | `queued-layout-runs` · read_write · Queued layout submission, list, status and results | branch | `botserver/crates/botvision/src/layout_handlers.rs`, `botserver/crates/botvision/src/queue.rs` | At `f2158e600`, these handlers require a verified nonnil branch. Submission stores that branch, list filters on it, and detail matches it with the job ID. Worker updates retain the submitted branch. |
| vision | `immediate-layout-parsing` · execute · Immediate layout parsing | branch | `botserver/crates/botvision/src/layout_handlers.rs` | At `f2158e600`, the handler requires a verified nonnil branch before invoking the parser on the submitted bytes and returns the result directly. |
| vision | `ocr-provider-rechecks` · execute · OCR provider destination and queued permission rechecks | unclassified | `botserver/crates/botvision/src/handlers.rs`, `botserver/crates/botvision/src/layout_handlers.rs`, `botserver/crates/botvision/src/queue.rs` | Trace provider-side scope and current membership checks independently of the HTTP branch gate and job binding. |
| weather | `public-forecast` · read · Public forecast and location lookup | shared catalog | `botserver/src/weather.rs`, `botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs` | The anonymous-readable route selects provider results by city or coordinates and forecast options. |
| weather | `profile-location` · read_write · Saved location in the user profile | user | `botui/ui/suite/weather/weather.js`, `botserver/crates/botsettings/src/settings_profile.rs`, `botserver/crates/botsettings/src/settings_api/saas_jwt_secret.rs` | Weather reads and writes the profile location through Settings. The preference access uses the user ID resolved from the session credential. |
| weather | `browser-cache-preferences` · local · Browser forecast cache, city, saved places and units | local | `botui/ui/suite/weather/weather.js` | Explicit fixture mode isolates the city, forecast and saved places in separate browser keys, skips profile writes and uses sample coordinates. Normal searches can mirror the city to Settings. Units are shared. |
| workspace | `list-create-selection` · read_write · Workspace list, creation, count and current workspace selection | branch | `botserver/crates/botworkspaces/src/handlers.rs`, `botserver/crates/botworkspaces/src/lib.rs`, `botserver/crates/botworkspaces/src/ui_current.rs`, `botserver/crates/botworkspaces/src/ui_views.rs` | The traced API and UI paths key on branch. Their shared resolver selects the oldest default-bot row and takes no caller context. |
| workspace | `detail-members-pages` · read_write · Workspace detail, member changes, pages, search and rendered fragments | unclassified | `botserver/crates/botworkspaces/src/handlers_pages.rs`, `botserver/crates/botworkspaces/src/ui_views.rs`, `botserver/crates/botworkspaces/src/ui_current.rs` | Member changes require workspace sharing permission. Comment resolution checks page permission. The sample editor requires an existing demo organization membership or the fixture uses its owner. API and fragment parity still require review. |
| xrm | `contacts-attachments` · read_write · Contacts, contact CSV and opportunity attachment records | branch | `botserver/crates/botxrm/src/handlers/contacts.rs`, `botserver/crates/botxrm/src/handlers/contacts_csv.rs`, `botserver/crates/botxrm/src/handlers/attachments.rs` | Traced queries use branch, including attachment parent records. Some paths use default bot context. File-byte access and linked changes remain unverified. |
| xrm | `deal-counts-fragments` · read · Deal counts and pipeline fragments | branch | `botserver/crates/botxrm/src/ui/fragments/stats.rs`, `botserver/crates/botxrm/src/ui/fragments/mod.rs` | Both filter by branch and may use default bot context when branch resolution fails. |
| xrm | `recipient-suggestions` · read · Recipient suggestions | branch | `botserver/crates/botxrm/src/ui/fragments/recipient_suggestions.rs` | Branch and viewer visibility constrain results. The resolver can select the default branch when it resolves neither a branch nor a viewer user ID. |
| xrm | `accounts-exports-changes` · read_write · Accounts, other deal paths, exports, fragments and changes | unclassified | `botserver/crates/botxrm/src/routes.rs` | Trace filters and side effects separately across JSON, rendered fragments and jobs. |

## QA ownership and fixture state by app

All 71 registry apps are listed here, including the browser-local-only
apps. Owning teams come from the registry ownership table; decision state
is `decided`, `mixed` or `pending` over that app's resource groups.
Fixture state distinguishes authored source from execution: `pending`
means no synthetic data-scope fixture is authored yet, and `authored,
awaiting execution` names a source fixture whose runtime result is not
recorded. Browser evidence is pending for every app. The authoritative
machine-readable copy is `security/assurance/suite-data-scope.toml`; the
guard rejects drift between the two.

| App ID | Owning team | Decision state | Resource groups | Fixture state | Fixture evidence | Fixture issue |
| --- | --- | --- | --- | --- | --- | --- |
| about | platform | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| analytics | business | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| approvals | office | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| attendant | business | mixed | 1 decided, 1 pending | pending (not authored) | none | #4163 |
| automations | chat-ai | decided | 2 decided, 0 pending | authored, awaiting execution | `botserver/crates/botsampledata/src/fixtures/tests.rs` | #4725 |
| banking | business | mixed | 1 decided, 1 pending | pending (not authored) | none | #4163 |
| billing | business | mixed | 1 decided, 1 pending | pending (not authored) | none | #4163 |
| browser | platform | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| calculator | desktop | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| calendar | office | mixed | 1 decided, 1 pending | pending (not authored) | none | #4163 |
| campaigns | business | mixed | 1 decided, 1 pending | pending (not authored) | none | #4163 |
| canvas | office | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| chat | chat-ai | pending | 0 decided, 1 pending | authored, awaiting execution | `botserver/crates/botsampledata/src/db/seed_chat.rs` | #4734 |
| clock | desktop | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| database | platform | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| designer | office | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| desktop | platform | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| docs | office | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| drive | desktop | mixed | 2 decided, 1 pending | pending (not authored) | none | #4163 |
| editor | platform | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| events | office | decided | 1 decided, 0 pending | passed at `cece4f1152` | `botserver/crates/botevents/src/office/runtime_tenant_tests.rs` | #4162 |
| fraud | business | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| goals | office | mixed | 3 decided, 1 pending | passed at `cece4f1152` | `botserver/crates/botanalytics/src/goals/export_tests.rs` | #4162 |
| handoff | business | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| hr | business | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| integrations | platform | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| jukebox | desktop | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| kyc | business | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| learn | chat-ai | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| lists | business | mixed | 1 decided, 1 pending | pending (not authored) | none | #4163 |
| mail | office | decided | 2 decided, 0 pending | authored, awaiting execution | `botserver/crates/botemail/src/fixture_tests.rs` | #4752 |
| meet | office | decided | 1 decided, 0 pending | authored, awaiting execution | `botserver/crates/botsampledata/src/fixtures/tests.rs` | #4754 |
| memory | chat-ai | mixed | 2 decided, 1 pending | pending (not authored) | none | #4163 |
| migration | platform | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| minutes | office | mixed | 3 decided, 1 pending | pending (not authored) | none | #4163 |
| monitoring | platform | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| notepad | office | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| notes | desktop | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| o365 | office | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| paper | office | decided | 2 decided, 0 pending | authored, awaiting execution | `botserver/crates/botpaper/src/seed_tests.rs` | #4761 |
| people | business | mixed | 1 decided, 1 pending | pending (not authored) | none | #4163 |
| photos | desktop | decided | 1 decided, 0 pending | authored, awaiting execution | `botui/ui/suite/tests/issue_4763_photos_fixture_offline.js` | #4763 |
| plan | office | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| player | desktop | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| plugins | platform | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| pos | business | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| preview | office | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| products | business | mixed | 2 decided, 1 pending | authored, awaiting execution | `botserver/crates/botproducts/src/fixtures_tests.rs` | #4769 |
| project | office | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| recycle | desktop | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| research | chat-ai | mixed | 2 decided, 1 pending | pending (not authored) | none | #4163 |
| retail | business | decided | 1 decided, 0 pending | authored, awaiting execution | `botserver/crates/botretail/src/fixtures_tests.rs` | #4772 |
| settings | platform | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| sheet | office | pending | 0 decided, 1 pending | authored, awaiting execution | `botserver/crates/botsheet/src/fixture_tests.rs` | #4774 |
| slides | office | decided | 1 decided, 0 pending | authored, awaiting execution | `botserver/crates/botslides/src/mvp_fixture_tests.rs` | #4776 |
| social | business | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| store | desktop | mixed | 2 decided, 1 pending | pending (not authored) | none | #4163 |
| tasks | office | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| tax | business | mixed | 3 decided, 1 pending | pending (not authored) | none | #4163 |
| terminal | platform | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| tickets | business | mixed | 1 decided, 1 pending | pending (not authored) | none | #4163 |
| timeclock | office | decided | 1 decided, 0 pending | authored, awaiting execution | `botserver/crates/bottimeclock/src/fixture/tests.rs` | #4782 |
| timer | desktop | decided | 1 decided, 0 pending | pending (not authored) | none | #4163 |
| translation | office | mixed | 2 decided, 1 pending | authored, awaiting execution | `botui/ui/suite/tests/issue_4785_translation_fixture_offline.js` | #4785 |
| vault | platform | mixed | 2 decided, 1 pending | pending (not authored) | none | #4163 |
| vibe | chat-ai | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| video | chat-ai | pending | 0 decided, 1 pending | pending (not authored) | none | #4163 |
| vision | chat-ai | mixed | 3 decided, 1 pending | pending (not authored) | none | #4163 |
| weather | desktop | decided | 3 decided, 0 pending | pending (not authored) | none | #4163 |
| workspace | office | mixed | 1 decided, 1 pending | pending (not authored) | none | #4163 |
| xrm | business | mixed | 3 decided, 1 pending | pending (not authored) | none | #4163 |

## Isolated fixture evidence

The fixtures use synthetic records. App IDs join to the data-scope column of
the #3655 coverage matrix. Fixture state is tracked per app in
`suite-data-scope.toml`: primary state `pending` (not authored), `authored`
(test code exists, awaiting execution), `executed_pass`, `executed_fail` or
`skipped`, plus the separate `source_checked` dimension (source review
confirmed the authored assertions). An executed record must name its matching
revision and fixture reference. `browser_pending` remains a separate
dimension; no app has recorded browser evidence yet. The shared
`scope_contract.rs` and `scope_fixture.rs` Rust contract is authored and wired into CI,
but its execution results are not recorded here as runtime or browser passes.

| App ID | Fixture source | Assertions | Result |
| --- | --- | --- | --- |
| chat | `botserver/crates/botsampledata/src/db/seed_chat.rs` | The sample branch boot seed inserts two deterministic localized conversations with attachment metadata using UUIDv5 ids and conflict-guarded SQL plus the sample bot chat-fixture configuration; the attachment seed writes sample-chat-notes.txt and its encrypted owner marker into the sample bot Drive inbox; the gated no-paid-LLM provider returns deterministic delayed chunks, fixture tool follow-ups, localized suggestion chips, attachment acknowledgements and classified errors only for the configured sample bot; offline runtime tests drive send/stream, suggestion/tool/attachment and resume/two-conversation retry flows without network or paid model calls. | Authored and source-checked, awaiting execution; browser evidence pending |
| events | `botserver/crates/botevents/src/office/runtime_tenant_tests.rs` | Two branches of one organization and one branch of another each see their own stream IDs, cursor pages and dead-letter counts. The same actor publishes in both branches of the first organization. Delayed replay stays in the issuing branch and leaves the other queues intact. | Passed `branch_cursors_and_delayed_replay_stay_with_the_issuing_scope` at `cece4f1152`. Browser evidence pending |
| goals | `botserver/crates/botanalytics/src/goals/export_tests.rs` | The export predicate and assembler produce exact IDs and counts for the same user in two fixture scopes. A private objective stays in its issuing branch and a foreign organization is excluded. | Passed `same_viewer_exports_only_the_selected_branch_and_organization` at `cece4f1152`. Browser evidence pending |
| mail | `botserver/crates/botemail/src/fixture_tests.rs` | The release-safe authenticated POST /api/ui/email/fixture seeds the deterministic local demo@generalbots.local mailbox for the verified caller and branch with four inbox messages and eight total messages across folders, categories, a draft, an archived newsletter rule and a default signature; rerunning is idempotent, a foreign owner is isolated, and unauthenticated callers receive 401. Offline tests cover localized copy, local Sent delivery without SMTP, signature JSON/HTMX parity, rule deletion and the DELETE /api/ui/email cleanup permission. | Authored and source-checked, awaiting execution; browser evidence pending |
| paper | `botserver/crates/botpaper/src/seed_tests.rs` | The release-safe authenticated POST /api/ui/paper/fixture seeds two current documents plus one named copy with metadata and two history versions under the verified caller owner and branch, uses localized copy, lists and opens them, preserves history, isolates a foreign owner, refuses unauthenticated callers with 401, and a rerun creates no duplicate objects; boot sample seeding keeps the same tenant/branch/owner scope. Route, AI and export regressions cover the dynamic Paper endpoints and localized UI states. | Authored and source-checked, awaiting execution; browser evidence pending |
| sheet | `botserver/crates/botsheet/src/fixture_tests.rs` | The deterministic Q3 Sales workbook seeds once per user into Drive, reruns leave the stored JSON and listing unchanged, another user gets a distinct id and namespace, formulas/chart/table/filter/validation are present, localized copy keeps invariant formulas and recalculates cached values. | Authored and source-checked, awaiting execution; browser evidence pending |
| slides | `botserver/crates/botslides/src/mvp_fixture_tests.rs` | The release-safe authenticated POST /api/slides/fixture seeds the deterministic four-slide localized sample deck once per branch and owner, reruns leave stored bytes unchanged, a foreign owner cannot read it, its title/bullets/image/table plus speaker notes round-trip through native PPTX export and import, and the real PPTX-BOARD-01 fixture preserves presentation order with non-contiguous sections; offline UI tests cover boot-race cancellation, localized title/notes/media copy, media URL refusal and the rich safe shared reader. | Authored and source-checked, awaiting execution; browser evidence pending |
| photos | `botui/ui/suite/tests/issue_4763_photos_fixture_offline.js` | Checks three sample photos, owner-specific object keys, branch-specific row IDs and conflict-safe inserts. | Authored and source-checked, awaiting execution. Browser evidence pending. |
| products | `botserver/crates/botproducts/src/fixtures_tests.rs` | Checks catalog categories, services and price lists with distinct branch-scoped identifiers. | Authored and source-checked, awaiting execution. Browser evidence pending. |
| retail | `botserver/crates/botretail/src/fixtures_tests.rs` | Checks deterministic branch stock, a low-stock row and idempotent sample seeding. | Authored and source-checked, awaiting execution. Browser evidence pending. |
| timeclock | `botserver/crates/bottimeclock/src/fixture/tests.rs` | Checks branch-scoped deterministic time records and open work durations. | Authored and source-checked, awaiting execution. Browser evidence pending. |
| translation | `botui/ui/suite/tests/issue_4785_translation_fixture_offline.js` | Checks the glossary and translation review seed without calling a provider. | Authored and source-checked, awaiting execution. Browser evidence pending. |

The Events fixture calls the in-memory runtime with preselected scopes and its
built-in demo transport. It checks replay and queue destinations. The Goals
fixture passes synthetic rows to the production export predicate and assembler.
Both branches have a private objective owned by the same viewer. An explicitly shared
catalog and actual multi-branch grant resolution still need fixture coverage.
The 58 other apps remain `pending` for an isolated synthetic data-scope
fixture; each still needs the required outcomes (owner, approved collaborator,
different branch, different organization, revoked grant, list/detail/pagination
and export where applicable, denied edit leaving every fixture unchanged, and
delayed-task branch change).

## Remaining acceptance evidence

- The isolated offline fixture in
  `scripts/botcheck/src/bin/ui_tests_batch_35/scope_fixture.rs` (with its
  `scope_contract.rs` inventory guard) covers two branches in one organization, a second organization, an explicitly
  shared catalog row, a second personal owner and an approved multi-branch
  identity. It asserts filtered rows, counts, a later page, write destination,
  missing-context denial, an unclassified resource and a delayed job after a
  branch switch. It is a contract test, not a server or browser run.
- Still needed: isolated synthetic database fixtures that compare list and
  detail results, counts, pagination, suggestions and exports across those
  identities, and that verify database write destinations and grant revocation
  against a running server.
- Compare API responses with rendered fragments after branch selection. Review
  missing-context behavior, attachment bytes and current permission checks when
  a delayed worker runs after a branch switch.
- Static built-in registry IDs are the coverage denominator. Dynamic bot and
  published-app tiles, route-level completeness, and the relevant desktop
  flow in a browser remain outside the recorded evidence.

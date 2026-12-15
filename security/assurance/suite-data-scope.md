# Suite data scope inventory

Source review for [#3664](https://github.com/generalbots/generalbots/issues/3664)
in the `dev2` worktree, starting at `af662714390ca98c2dd178a6d546d5821c0916f3`.
App IDs join
to the [#3655 role matrix](https://github.com/generalbots/generalbots/issues/3655).
This continuation reviewed base revision `702941789287496ba8a268c16bb2ecfa27f69c05`.
The latest source pass reviewed `origin/dev2` at `30c687e6eb449f3b3423f2dddb87bc9aab2c66a5`,
which includes the Vision branch checks from `f2158e60095629e9af7948ee1ded096a25395b77`.
Roles decide which operations a caller may perform. Data scope decides which
records those operations may touch.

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

## Registry inventory

Owner scope describes the cited resource. `unclassified` means the resource
has a source lead and still needs an ownership decision or additional tracing.
The CI guard checks registry membership, duplicate resource rows, scope labels
and source file references. It reports each unclassified row at its inventory
line, as a warning annotation in GitHub Actions. Each row
records source observations or gaps, and source review alone provides no
runtime verdict.

| App ID | Resource and operations | Owner scope | Source files | Observed behavior or gap |
| --- | --- | --- | --- | --- |
| about | Product metadata and OS update surface | unclassified | `botui/ui/suite/about/about.html` | Resolve the metadata and update scopes independently. |
| analytics | Reports and document analytics | unclassified | `botui/ui/suite/analytics/analytics.html` | Resolve report and export ownership. |
| approvals | Approval requests, document references and SLA sweep | unclassified | `botui/ui/suite/approvals/approvals.html` | Trace grants and delayed sweep scope. |
| attendant | Attendance agent roster list | branch | `botserver/crates/botattendance/src/routes.rs`, `botserver/crates/botattendance/src/queue_handlers/agents.rs` | The roster query filters agent status by the branch returned by the configured default-bot resolver. Verify caller branch selection separately. |
| attendant | Attendance queue, agent joins and assignments, transfers and streams | unclassified | `botserver/crates/botattendance/src/routes.rs`, `botserver/crates/botattendance/src/queue_handlers/list_queue.rs`, `botui/ui/suite/attendant/index.html` | The queue list applies a branch predicate only when default-bot resolution returns a non-nil branch. Trace queue actions, messages, LLM assistance and WebSocket scope. |
| automations | Classic scheduled trigger and script execution | bot | `botserver/crates/botcore/src/automation/mod.rs` | Execution looks up the owning bot in the stored branch and rejects missing or inconsistent tenant IDs. User permission revalidation is unverified. |
| automations | Schedule management, run history and conversation autotasks | unclassified | `botserver/crates/botautomation/src/api.rs`, `botui/ui/suite/automations/automations.html` | Management and delayed user work need an independent scope trace. |
| banking | Account listing, account writes, statement list and download | branch | `botserver/crates/botbanking/src/branch_scope.rs`, `botserver/crates/botbanking/src/accounts_pix/default_account_type.rs`, `botserver/crates/botbanking/src/accounts_pix/default_statement_format.rs` | Account changes and statement reads bind branch ownership; a statement download checks both its ID and branch. |
| banking | Reconciliation, background refresh and financial report provenance | unclassified | `botui/ui/suite/banking/banking.html` | Trace reconciliation inputs, downstream work and report scope separately. |
| billing | Invoice and payment statistics, quote changes | branch | `botserver/crates/botbilling/src/api/accept_quote.rs` | Queries filter by branch. These paths fall back to default bot context when the resolver returns no branch. |
| billing | Invoice and payment detail, fragments and other mutations | unclassified | `botserver/crates/botbilling/src/erp_ui.rs`, `botui/ui/suite/billing/billing.html` | Trace API and rendered results independently of the statistics queries. |
| browser | Browser sessions, VM and Vibe browser memory | unclassified | `botui/ui/suite/browser/browser.html` | Trace session owner across browser and VM services. |
| calculator | Calculator state and preferences | local | `botui/ui/suite/calculator/modules/01_state.js` | Stored in browser local storage. |
| calendar | Calendars and events | bot | `botserver/crates/botcalendar/src/scope.rs`, `botserver/crates/botcalendar/src/handlers/events.rs`, `botserver/crates/botcalendar/src/handlers/calendars.rs` | Reads use org and bot. Writes store branch too and the calendar reference guard checks all three. The resolver retains nil fallbacks. |
| calendar | Import, availability, notifications and rendered fragments | unclassified | `botui/ui/suite/calendar/calendar.html`, `botserver/crates/botcalendar/src/handlers/notify.rs` | Verify parity with calendar and event scope, including cross-service contact lookups. |
| campaigns | Marketing campaign list and create | branch | `botserver/crates/botmarketing/src/campaigns.rs`, `botserver/crates/botmarketing/src/routes.rs` | List filters on branch and create stores it. Both can fall back to default scope. |
| campaigns | Recipients, publication, delivery and event history | unclassified | `botserver/crates/botmarketing/src/routes.rs` | Trace these operations and worker permission rechecks separately. |
| canvas | Canvases, collaborators and file operations | unclassified | `botui/ui/suite/canvas/canvas.html` | Trace canvas ACLs and underlying file scope separately. |
| chat | Conversations, model settings and attachments | unclassified | `botui/ui/suite/partials/chat.html` | Trace history, WebSocket identity, files and linked agent services. |
| clock | Clock state and preferences | local | `botui/ui/suite/clock/clock-modes.js`, `botui/ui/suite/clock/clock-compare.js` | Clock state lives in the browser. Clock Compare consults the auth endpoint for identity. |
| database | Database connections, schema and rows | unclassified | `botui/ui/suite/database/database.html` | Trace connection, database and row ownership. |
| designer | Designer artifacts and file reads or saves | unclassified | `botui/ui/suite/designer.html` | Trace designer data, generated artifacts and file access. |
| desktop | Remote desktop connections and sessions | unclassified | `botui/ui/suite/desktop/vdi.html` | Trace managed connections and delegated VM session identity. |
| docs | Documents, shared records, autosave and translation | unclassified | `botui/ui/suite/docs/docs.html` | Trace ownership and grants across document and translation services. |
| drive | Personal file reads and recipient grants | user | `botserver/crates/botdrive/src/drive_handlers/read_scope.rs` | Owner-scoped reads resolve the owner namespace. Cross-owner reads require a grant in the traced personal read path. |
| drive | Bot file storage location | bot | `botserver/crates/botdrive/src/drive_handlers/bucket_scope.rs` | Resolves canonical storage using bot, branch and organization records. Listing and mutation authorization require separate evidence. |
| drive | File lists, versions, mutations, attachments and connectors | unclassified | `botui/ui/suite/drive/drive.html` | Trace each storage surface and operation separately from personal file reads. |
| editor | Editor buffers, Vibe projects and file writes | unclassified | `botui/ui/suite/editor.html` | Trace editor and file service authorization. |
| events | Office dead letters, publish, replay and stream scope | branch | `botserver/src/main_module/routes/feature_merge_platform/events_scope.rs`, `botserver/src/main_module/routes/feature_merge_platform/commerce.rs`, `botserver/src/main_module/routes/feature_merge_platform/events_stream.rs` | Uses an organization and branch pair from verified context. Missing scope stops scoped operations. Delayed delivery and revocation behavior remain unverified. |
| fraud | Alerts and fraud rules | unclassified | `botui/ui/suite/fraud/fraud.html` | Trace independent rule and alert ownership. |
| goals | Organization-unit list, detail and memberships | branch | `botserver/crates/botanalytics/src/goals/org_unit_store.rs` | Queries filter on both organization and branch. |
| goals | Company business plan versioning | organization | `botserver/crates/botanalytics/src/business_plan.rs`, `botui/ui/suite/goals/modules/16_business_plan.js` | Current version is keyed by organization and language. Reads also filter by branch. Review the default bot context and the read/write difference. |
| goals | Objective list, detail and export | branch | `botserver/crates/botanalytics/src/goals/list_objectives.rs`, `botserver/crates/botanalytics/src/goals/export.rs`, `botserver/crates/botanalytics/src/goals/export_scope.rs` | These paths filter on organization and branch. Organization visibility and the admin export mode both stay within the selected branch. Verify the injected context and rendered results. |
| goals | Key result changes, reports and suggestions | unclassified | `botserver/crates/botanalytics/src/goals/routes.rs`, `botui/ui/suite/goals/goals.html` | Trace changes, side effects and secondary result sets independently of the export predicate. |
| handoff | Queues, transfers, transcripts and analytics | unclassified | `botui/ui/suite/handoff/handoff.html` | Trace owner and downstream handoff actions. |
| hr | Employees and People directory | unclassified | `botui/ui/suite/hr/hr.html` | Trace HR handlers and linked People lookup independently. |
| integrations | External drive transfers, MCP sources and integration metadata | unclassified | `botui/ui/suite/integrations/integrations.html` | Trace configured credentials, transfer ownership and shared metadata independently. |
| jukebox | Generated audio and jobs | unclassified | `botui/ui/suite/jukebox/jukebox.html` | Trace artifact ownership and queued generation. |
| kyc | Verifications, signatures and certificates | unclassified | `botui/ui/suite/kyc/kyc.html` | Trace service and artifact ownership. |
| learn | Courses, progress and certifications | unclassified | `botui/ui/suite/learn/learn-app.html` | Trace shared content, learner records and completion changes separately. |
| lists | Marketing list CRUD and segment previews | branch | `botserver/crates/botmarketing/src/lists.rs`, `botserver/crates/botmarketing/src/routes.rs` | List lookups and segment queries use a branch. The caller resolver retains the default branch fallback. |
| lists | List members, contact search and scheduled refresh | unclassified | `botserver/crates/botmarketing/src/routes.rs` | Trace membership, suggestions and any deferred refresh separately. |
| mail | Active email account list | user | `botserver/crates/botemail/src/handlers/account_list.rs` | Requires session identity and filters active accounts by user ID. |
| mail | Messages, account changes, drafts and attachments | unclassified | `botui/ui/suite/mail/mail.html` | Trace mailbox owner, search, downloads, sending and scheduled delivery. |
| meet | Conversations, trunks and moderation | unclassified | `botui/ui/suite/meet/meet.html` | Trace participant, provider and meeting ownership. |
| memory | Owned items, list and detail, changes, import and export | user | `botserver/crates/botmemory/src/api.rs`, `botserver/crates/botmemory/src/store.rs`, `botserver/crates/botmemory/src/import.rs` | The caller user ID binds owned reads, update and delete, new and imported item ownership, and export with its count. Import candidate selection also uses the caller's branch context. |
| memory | Branch-shared item visibility in list and detail | branch | `botserver/crates/botmemory/src/api.rs`, `botserver/crates/botmemory/src/store.rs` | Cross-owner visibility requires a branch-shared row and matching branch before list pagination. The middleware identity path supplies no branch. The verified Bearer fallback can supply one. |
| memory | Delegated Chat attachment and recall | unclassified | `botui/ui/suite/memory/memory-review.js`, `botserver/crates/botmemory/src/store.rs` | Trace the branch passed by Chat recall and the owner context where the attached content lands. |
| migration | Migration jobs and cross-service source data | unclassified | `botui/ui/suite/migration/migration.html` | Trace owner context across queued jobs and referenced services. |
| minutes | Meeting, transcript, document, signature and attendance lists and their rendered views | branch | `botserver/crates/botminutes/src/handlers.rs`, `botserver/crates/botuifragments/src/ui_fragments/minutes_app.rs` | List handlers bind the claimed branch with a nil fallback, and the cited views call those handlers. The upcoming count comes from the returned list. Legacy Meet transcripts can use the room branch. Signature parent joins need separate review. |
| minutes | Form creates, document and meeting updates, and template-created documents | branch | `botserver/crates/botminutes/src/forms.rs`, `botserver/crates/botminutes/src/handlers.rs`, `botserver/crates/botuifragments/src/ui_fragments/minutes_app_forms.rs` | Form inserts store the resolved branch and direct document and meeting updates filter by ID and branch. Template application stores the claimed branch with a nil fallback. |
| minutes | Built-in template gallery | shared catalog | `botserver/crates/botuifragments/src/ui_fragments/minutes_app.rs` | The gallery renders fixed template cards without a tenant lookup. |
| minutes | Parent references, meeting start, action completion, detail and export | unclassified | `botserver/crates/botminutes/src/handlers.rs`, `botserver/crates/botminutes/src/forms.rs`, `botserver/crates/botuifragments/src/ui_fragments/minutes_app_forms.rs` | Review linked meetings and documents, the meeting-start upsert, other fragment mutations and export independently of the branch on newly written rows. |
| monitoring | Live metrics, resources, alerts and exports | unclassified | `botui/ui/suite/monitoring/monitoring.html` | Trace deployment and tenant visibility independently. |
| notepad | Note content, recovery and text export | local | `botui/ui/suite/notepad/notepad.js`, `botui/ui/suite/notepad/modules/30_recovery.js`, `botui/ui/suite/notepad/modules/26_export.js` | Uses browser storage and a local download. Browser profile and legacy local state need fixture review. |
| notes | Sticky note list, create, edit and delete | user | `botserver/src/main_module/routes/notes_routes.rs` | Uses authenticated owner identity with matching grants on listing and editing. Delete requires ownership. |
| o365 | Office connectors, calendar, drives and sync | unclassified | `botui/ui/suite/o365/o365.html` | Trace provider identity and deferred sync permissions. |
| paper | Document list, search, detail, save, import, autosave, delete and export | user | `botserver/src/paper/user_middleware.rs`, `botserver/crates/botpaper/src/handlers.rs`, `botserver/crates/botpaper/src/storage.rs`, `botserver/crates/botpaper/src/export.rs` | The verified user selects the Drive prefix for each action and the export copy goes under that owner's export prefix. Verify the deployment bucket binding independently. |
| paper | Bot bucket binding and AI actions | unclassified | `botserver/src/main_module/routes/feature_routers/resolve_default_bot_id.rs`, `botserver/crates/botpaper/src/ai_handlers.rs` | The storage adapter takes the app state's bucket. Trace its selection and the provider context for submitted content. |
| people | People records, directory counts and CSV or ZIP export | branch | `botserver/crates/botpeople/src/list_people.rs`, `botserver/crates/botpeople/src/request_scope.rs`, `botserver/crates/botpeople/src/export.rs` | Record queries and export use a branch. The resolver retains a default-bot fallback. Compare directory pages and exports against the same fixture. |
| people | HR and XRM lookups, related records and fragments | unclassified | `botui/ui/suite/people/people.html`, `botserver/crates/botpeople/src/list_time_off.rs` | Trace secondary operations and service boundaries independently. |
| photos | Drive photos, uploads, downloads and shares | unclassified | `botui/ui/suite/photos/photos.html` | Trace the Drive media paths and grants used by Photos. |
| plan | Plans, tasks and generated planning content | unclassified | `botui/ui/suite/plan/plan.html` | Trace plan and task owner independently. |
| player | Playlists, playbacks and Drive media | unclassified | `botui/ui/suite/player/player.html` | Trace playback state and underlying file authorization. |
| plugins | Plugin fragments and management state | unclassified | `botui/ui/suite/plugins/plugins.html` | Trace catalog and installed scope independently. |
| pos | Orders and products | unclassified | `botui/ui/suite/pos/pos.html` | Trace POS orders and stock mutations alongside Products routes. |
| preview | File preview and save to Drive | unclassified | `botui/ui/suite/partials/preview.html` | Trace delegated file owner and destination context. |
| products | Product list, detail and core item changes | branch | `botserver/crates/botproducts/src/create_product.rs`, `botserver/crates/botproducts/src/write_scope.rs`, `botserver/crates/botproducts/src/handle_products_items.rs` | Core writes require verified branch scope. List and rendered items have different fallback behavior, including credential transport differences. |
| products | Public storefront item catalog | shared catalog | `botserver/crates/botproducts/src/create_product.rs` | The no-Bearer list selects active public nil-branch rows. Verify that unresolved credentials and the cookie-only desktop path preserve the intended public predicate. |
| products | Services, inventory, prices, counts and suggestions | unclassified | `botserver/crates/botproducts/src/list_price_lists.rs`, `botserver/crates/botproducts/src/handle_product_detail_view.rs`, `botserver/crates/botproducts/src/routes.rs` | Trace each operation and fragment, including auxiliary stock and POS paths. |
| project | Projects, tasks, fragments and imports | unclassified | `botui/ui/suite/project/project.html` | Trace project and task access and import destination. |
| recycle | Drive trash, restore and deletion | unclassified | `botui/ui/suite/recycle/recycle.html` | Trace owner for listing and mutation destinations. |
| research | Collection list, detail, creation, source counts and saved-answer shares | bot | `botserver/crates/botresearch/src/bot_scope_clause.rs`, `botserver/crates/botresearch/src/share.rs` | The resolver selects the default bot for the verified branch. Collection reads and source counts use the bot predicate. Saved-answer creation and reopening require resolved bot scope. |
| research | Recent searches and trending counts | branch | `botserver/crates/botresearch/src/handle_search.rs` | Search history records a branch and both history fragments query by branch. Review their nil fallback and parity with the search resolver. |
| research | Search results, citation export and linked Paper actions | unclassified | `botserver/crates/botresearch/src/handle_search.rs`, `botserver/crates/botresearch/src/lib.rs`, `botui/ui/suite/research/research.html` | Verify scope consistently covers every search result and trace export and delegated Paper access. |
| retail | Branches, stock, promotions and suppliers | unclassified | `botui/ui/suite/retail/retail.html` | Trace authorized branch selection and organization-wide candidates. |
| settings | Account, model, system and protection settings | unclassified | `botui/ui/suite/settings/index.html` | Trace settings per resource and provider. |
| sheet | Workbooks, worksheets and Drive imports | unclassified | `botui/ui/suite/sheet/sheet.html` | Trace workbook owner and delegated Drive operations. |
| slides | Presentations, media and generated slides | unclassified | `botui/ui/suite/slides/slides.html` | Trace owner of saved presentations, media and generation work. |
| social | Posts, feeds and communities | unclassified | `botui/ui/suite/social/social.html` | Trace membership, visibility and post destinations. |
| store | Built-in app metadata | shared catalog | `botserver/src/apps/catalog_handler.rs`, `botserver/src/apps/registry/mod.rs` | Registry metadata is shared. Product and launch visibility affect the catalog projection. |
| store | Installed app list in the browser | local | `botui/ui/suite/store/store.js` | Install and uninstall update browser storage. The server install endpoint also records a popularity count. |
| store | Install popularity and dynamic tiles | unclassified | `botserver/src/apps/installs.rs`, `botserver/src/apps/install_handler.rs`, `botserver/src/apps/catalog_handler.rs` | Popularity counts are process-wide and keyed by built-in app ID. Confirm the intended visibility of those aggregates and trace dynamic tile ownership. |
| tasks | Tasks, autotasks, directory suggestions and goal links | unclassified | `botui/ui/suite/tasks/tasks.html` | Trace Tasks, AutoTask and Goals services independently. |
| tax | Fiscal document lists and creates, NF-e authorization, SPED period list and calculation history | branch | `botserver/crates/bottax/src/routes.rs`, `botserver/crates/bottax/src/handlers.rs`, `botserver/crates/bottax/src/branch_scope.rs` | Lists and persisted calculations bind the branch. NF-e authorization binds record ID and branch. The resolver requires a verified JWT and uses nil when its branch claim is absent. |
| tax | Active branch billing rates used for calculations | branch | `botserver/crates/bottax/src/storage.rs`, `botserver/crates/bottax/src/handlers.rs` | The loader selects the requested branch, or the oldest default-bot branch for nil scope, and includes active shared rates. |
| tax | Shared billing rates and built-in rate defaults | shared catalog | `botserver/crates/bottax/src/storage.rs`, `botserver/crates/bottax/src/handlers.rs` | The loader includes active null-branch rate rows for either branch path. The calculation handler uses built-in defaults when the loader yields no rates. |
| tax | Referenced services and delegated chat calculations | unclassified | `botserver/crates/bottax/src/handlers.rs` | Trace linked service ownership and the chat calculation caller independently. The cited Tax router exposes a SPED period list. |
| terminal | Terminal and Vibe project sessions | unclassified | `botui/ui/suite/partials/terminal.html` | Trace execution session ownership and project binding. |
| tickets | Support ticket API, cards, detail and counts | branch | `botserver/crates/bottickets/src/get_bot_context.rs`, `botserver/crates/bottickets/src/request_scope.rs`, `botserver/crates/bottickets/src/ui/handle_tickets_cards.rs`, `botserver/crates/bottickets/src/ui/handle_stats_by_status.rs` | The traced API and UI queries use branch scope. The resolver retains a default-bot fallback. |
| tickets | Ticket side effects, comments, attachments, SLAs and ITSM | unclassified | `botserver/crates/bottickets/src/list_categories.rs`, `botserver/crates/bottickets/src/itsm/configure_itsm_routes.rs` | Trace linked records, attachment access and background processing. |
| timeclock | Timeclock entries and HR employee lookup | unclassified | `botui/ui/suite/timeclock/timeclock.html` | Trace punch destinations and employee lookup independently. |
| timer | Timer state, routines and preferences | local | `botui/ui/suite/timer/timer.js` | Stored in browser local storage. |
| translation | Strategy and language picker metadata | shared catalog | `botserver/src/main_module/translation/handlers/read.rs` | The picker projects static strategy and language definitions without a caller-specific query. |
| translation | Drafts, versions, glossaries, spend, execution and results | user | `botserver/src/main_module/translation/handlers.rs`, `botserver/src/main_module/translation/handlers/read.rs`, `botserver/src/main_module/translation/handlers/jobs.rs`, `botserver/src/main_module/translation/handlers/glossary.rs`, `botserver/src/main_module/translation/handlers/run.rs`, `botserver/src/main_module/translation/handlers/stream.rs` | The handlers derive the owner key from the authenticated user ID and pass it into storage lookups and writes. Verify permission rechecks during long-running work. |
| translation | Linked source documents, chat turns and attachment destinations | unclassified | `botserver/src/main_module/translation/handlers/jobs.rs`, `botui/ui/suite/translation/translation.html` | Trace delegated source and destination permissions separately from draft ownership. |
| vault | Credential metadata list, search, pagination, detail, writes and import | organization | `botserver/src/vault/handlers_items.rs`, `botserver/src/vault/handlers_import.rs`, `botserver/src/vault/acl.rs`, `botserver/src/vault/models.rs` | Queries bind caller organization, with a nil fallback. Within that organization, reads use owner, recipient grant or admin access, and management uses owner or admin access. Admin import matches and updates metadata within the organization. |
| vault | Credential reveal and rotation | organization | `botserver/src/vault/handlers_secrets.rs`, `botserver/src/vault/acl.rs` | Both start with an item lookup by ID and caller organization and require step-up. Reveal checks owner, revealer grant or admin, and rotation checks owner or admin. |
| vault | Share recipient eligibility and secret backend binding | unclassified | `botserver/src/vault/handlers_items.rs`, `botserver/src/vault/handlers_secrets.rs` | Trace recipient organization eligibility and backing secret namespace independently of the item lookup. |
| vibe | Projects, runs, database and browser sessions | unclassified | `botui/ui/suite/partials/vibe.html` | Trace owner context across delegated services and jobs. |
| video | Video jobs, exports and camera resources | unclassified | `botui/ui/suite/video/video.html` | Trace artifact, device and queued work ownership separately. |
| vision | Image analysis, history, individual recorded runs and original images | branch | `botserver/crates/botvision/src/handlers.rs` | At `f2158e600`, analyze, history and detail require a verified nonnil branch claim. Missing or nil scope returns 403. Insert and list bind that branch, and detail also binds the run ID. |
| vision | Queued layout submission, list, status and results | branch | `botserver/crates/botvision/src/layout_handlers.rs`, `botserver/crates/botvision/src/queue.rs` | At `f2158e600`, these handlers require a verified nonnil branch. Submission stores that branch, list filters on it, and detail matches it with the job ID. Worker updates retain the submitted branch. |
| vision | Immediate layout parsing | branch | `botserver/crates/botvision/src/layout_handlers.rs` | At `f2158e600`, the handler requires a verified nonnil branch before invoking the parser on the submitted bytes and returns the result directly. |
| vision | OCR provider destination and queued permission rechecks | unclassified | `botserver/crates/botvision/src/handlers.rs`, `botserver/crates/botvision/src/layout_handlers.rs`, `botserver/crates/botvision/src/queue.rs` | Trace provider-side scope and current membership checks independently of the HTTP branch gate and job binding. |
| weather | Public forecast and location lookup | shared catalog | `botserver/src/weather.rs`, `botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs` | The anonymous-readable route selects provider results by city or coordinates and forecast options. |
| weather | Saved location in the user profile | user | `botui/ui/suite/weather/weather.js`, `botserver/crates/botsettings/src/settings_profile.rs`, `botserver/crates/botsettings/src/settings_api/saas_jwt_secret.rs` | Weather reads and writes the profile location through Settings. The preference access uses the user ID resolved from the session credential. |
| weather | Browser forecast cache, city, saved places and units | local | `botui/ui/suite/weather/weather.js` | These values use browser local storage. The city can also be mirrored to the user profile through the separate Settings path. |
| workspace | Workspace list, creation, count and current workspace selection | branch | `botserver/crates/botworkspaces/src/handlers.rs`, `botserver/crates/botworkspaces/src/lib.rs`, `botserver/crates/botworkspaces/src/ui_current.rs`, `botserver/crates/botworkspaces/src/ui_views.rs` | The traced API and UI paths key on branch. Their shared resolver selects the oldest default-bot row and takes no caller context. |
| workspace | Workspace detail, member changes, pages, search and rendered fragments | unclassified | `botserver/crates/botworkspaces/src/handlers_pages.rs`, `botserver/crates/botworkspaces/src/ui_views.rs`, `botserver/crates/botworkspaces/src/ui_current.rs` | Trace parent workspace membership, page destinations and API/fragment parity. |
| xrm | Contacts, contact CSV and opportunity attachment records | branch | `botserver/crates/botxrm/src/handlers/contacts.rs`, `botserver/crates/botxrm/src/handlers/contacts_csv.rs`, `botserver/crates/botxrm/src/handlers/attachments.rs` | Traced queries use branch, including attachment parent records. Some paths use default bot context. File-byte access and linked changes remain unverified. |
| xrm | Deal counts and pipeline fragments | branch | `botserver/crates/botxrm/src/ui/fragments/stats.rs`, `botserver/crates/botxrm/src/ui/fragments/mod.rs` | Both filter by branch and may use default bot context when branch resolution fails. |
| xrm | Recipient suggestions | branch | `botserver/crates/botxrm/src/ui/fragments/recipient_suggestions.rs` | Branch and viewer visibility constrain results. The resolver can select the default branch when it resolves neither a branch nor a viewer user ID. |
| xrm | Accounts, other deal paths, exports, fragments and changes | unclassified | `botserver/crates/botxrm/src/routes.rs` | Trace filters and side effects separately across JSON, rendered fragments and jobs. |

## Isolated fixture evidence

The fixtures use synthetic records. App IDs join to the data-scope column of
the #3655 coverage matrix. Fixture execution and role-matrix results are
pending.

| App ID | Fixture source | Assertions | Result |
| --- | --- | --- | --- |
| events | `botserver/crates/botevents/src/office/runtime_tenant_tests.rs` | Two branches of one organization and one branch of another each see their own stream IDs, cursor pages and dead-letter counts. The same actor publishes in both branches of the first organization. Delayed replay stays in the issuing branch and leaves the other queues intact. | Authored, awaiting execution |
| goals | `botserver/crates/botanalytics/src/goals/export_roundtrip_tests.rs` | The export predicate and assembler produce exact IDs and counts for the same user in two fixture scopes. A workspace-shared objective stays in its issuing branch and a foreign organization is excluded. | Authored, awaiting execution |

The Events fixture calls the in-memory runtime with preselected scopes and its
built-in demo transport. It checks replay and queue destinations. The Goals
fixture passes synthetic rows to the production export predicate and assembler.
Its shared objective represents workspace visibility. An explicitly shared
catalog and actual multi-branch grant resolution still need fixture coverage.

## Remaining acceptance evidence

- API and rendered list/detail, record counts and pagination, suggestions,
  database write destinations, and shared-catalog visibility still need
  service-level fixture coverage. Run the isolated fixtures and record their
  app IDs and results against #3655 at the tested revision.
- Compare API responses with rendered fragments after branch selection. Review
  missing-context behavior, grant revocation, attachment bytes and current
  permission checks when a delayed worker runs after a branch switch.
- Static built-in registry IDs are the coverage denominator. Dynamic bot and
  published-app tiles, route-level completeness, and the relevant desktop
  flow in a browser remain outside the recorded evidence.

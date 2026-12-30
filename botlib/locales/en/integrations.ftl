# Integrations — actionable connection test result (#2345)
integrations-not-tested = Not tested yet
integrations-not-tested-hint = Run a test to verify stored credentials.
integrations-last-tested = Last tested
integrations-retest = Retest
integrations-test-now = Test
integrations-testing = Testing…
integrations-rotate-renew = Rotate / renew
integrations-rotate-unavailable = Credential rotation is unavailable in this build.
integrations-credential-expires-soon = Credential expires soon
integrations-credential-expired = Credential expired
integrations-revoke-confirm = Revoke this connection? It detaches from its Vault credential; the Vault item is kept for reuse and rotation.
integrations-revoke-title = Revoke connection

# semantic i18n key (#2542)
integrations-connection-catalog = Connection catalog

# semantic i18n key (#2542)
integrations-connection-catalog-desc = Review trusted connections that can power chat and other apps. Inspect every capability and permission before an adapter is configured.

# semantic i18n key (#2542)
integrations-loading-catalog = Loading catalog

# semantic i18n key (#2542)
integrations-explore-tab = Explore

# semantic i18n key (#2542)
integrations-automations-tab = Automations

# semantic i18n key (#2542)
integrations-search-providers-actions = Search providers and actions

# semantic i18n key (#2542)
integrations-availability = Availability

# semantic i18n key (#2542)
integrations-availability-must = Must

# semantic i18n key (#2542)
integrations-loading-providers = Loading providers

# semantic i18n key (#2542)
integrations-view-cards = Cards

# semantic i18n key (#2542)
integrations-view-list = List

# semantic i18n key (#2542)
integrations-runtime-inventory-eyebrow = Runtime inventory

# semantic i18n key (#2542)
integrations-connected-services-title = Connected services

# semantic i18n key (#2542)
integrations-connected-services-desc = Health and recent activity reported by the connector service.

# semantic i18n key (#2542)
integrations-refresh-connected = Refresh connected

# semantic i18n key (#2542)
integrations-loading-connected-services = Loading connected services

# semantic i18n key (#2542)
integrations-scheduled-execution-eyebrow = Scheduled execution

# semantic i18n key (#2542)
integrations-scheduled-execution-desc = Run an integration action on a repeating schedule using the vault-backed connection.

# semantic i18n key (#2542)
integrations-new-automation = New automation

# semantic i18n key (#2542)
integrations-provider-label = Provider *

# semantic i18n key (#2542)
integrations-action-label = Action *

# semantic i18n key (#2542)
integrations-schedule-label = Schedule *

# semantic i18n key (#2542)
integrations-every-5-minutes = Every 5 minutes

# semantic i18n key (#2542)
integrations-every-15-minutes = Every 15 minutes

# semantic i18n key (#2542)
integrations-hourly = Hourly

# semantic i18n key (#2542)
integrations-daily = Daily

# semantic i18n key (#2542)
integrations-weekly = Weekly

# semantic i18n key (#2542)
integrations-parameters-json = Parameters (JSON object)

# semantic i18n key (#2542)
integrations-create-automation = Create automation

# semantic i18n key (#2542)
integrations-loading-automations = Loading automations

# semantic i18n key (#2542)
integrations-inbound-ingestion-eyebrow = Inbound ingestion

# semantic i18n key (#2542)
integrations-inbound-ingestion-desc = MCP servers, repositories, models, mail accounts and BYOK keys that feed the agent with external context.

# semantic i18n key (#2542)
integrations-refresh-sources = Refresh sources

# semantic i18n key (#2542)
integrations-loading-data-sources = Loading data sources

# semantic i18n key (#2542)
integrations-provider-detail-eyebrow = Provider detail

# semantic i18n key (#2542)
integrations-integration-details-title = Integration details
# semantic i18n key (#2542)
integrations-integration-views-aria-label = Integration views
integrations-search-placeholder = Search AWS, messaging, storage...
integrations-search-aria-label = Search integration providers and actions
integrations-filter-availability-aria-label = Filter by availability
integrations-catalog-layout-aria-label = Catalog layout
integrations-integration-categories-aria-label = Integration categories
integrations-close-details-aria-label = Close integration details

# #2346 — catalog source transparency and provider editor
integrations-catalog-source-tab = Catalog source
integrations-catalog-source-eyebrow = Catalog provenance
integrations-catalog-source-title = Where providers come from
integrations-catalog-source-desc = Inspect where every provider definition comes from and manage entries added by operators or the community.
integrations-refresh-catalog-source = Refresh source
integrations-loading-catalog-source = Loading catalog source
integrations-source-seeded = Compiled seed
integrations-source-operator = Operator
integrations-source-community = Community
integrations-source-unknown = Unspecified
integrations-source-seeded-desc = Compiled into the server binary from Rust seed data. Changing it requires a code change and a redeploy.
integrations-source-operator-desc = Added by an operator through the provider editor and stored on the server.
integrations-source-community-desc = Contributed by the community. Review its actions before storing credentials.
integrations-source-unknown-desc = The catalog did not report where this definition came from.
integrations-source-id-required = Provider ID and name are required.
integrations-source-actions-invalid = Actions must be a valid JSON array.
integrations-source-saved = Provider saved.
integrations-source-deleted = Provider deleted.
integrations-source-save-failed = The provider could not be saved.
integrations-source-delete-failed = The provider could not be deleted.
integrations-source-delete-confirm = Delete this provider? It will disappear from the catalog immediately.
integrations-source-delete-confirm-title = Delete provider
integrations-source-none = No provider definitions are available.
integrations-source-col-provider = Provider
integrations-source-col-category = Category
integrations-source-col-source = Source
integrations-source-col-module = Module
integrations-source-actions = Actions
integrations-source-col-manage = Manage
integrations-source-id = Provider ID
integrations-source-name = Name
integrations-source-category = Category
integrations-source-module = Module
integrations-source-status = Status
integrations-source-credentials-url = Credentials URL
integrations-source-docs-url = Official docs URL
integrations-source-setup-steps = Setup steps (one per line)
integrations-source-guidance = Guidance
integrations-source-new-provider = New provider
integrations-source-save-provider = Save provider
integrations-source-editor-hint = Provider definitions are stored on the server. Changes appear in the catalog immediately after saving.
integrations-source-readonly-title = Source transparency
integrations-source-readonly-desc = This build serves a compile-time catalog. Provider definitions live in botserver/src/apps/integration_catalog/providers/*.rs and are expanded at boot; adding one needs a code change and a redeploy.
integrations-source-error-title = Provider definitions unavailable
integrations-source-error = The provider definitions endpoint did not answer. The list below is the compiled catalog, shown so the source of every provider stays visible.
integrations-source-provider-list-title = Provider definitions
integrations-source-edit-provider = Edit
integrations-source-delete-provider = Delete
integrations-source-detail-title = Source and provenance
integrations-source-detail-source = Source

integrations-automation-param-invalid = Check the value for { $field } ({ $type }).
integrations-automation-param-required = { $field } is required.
integrations-connected-no-results = No connected services match your search.
integrations-connected-no-results-hint = Try a broader term or clear the search field.
integrations-connected-search = Search connected services
integrations-connected-sort = Sort connected services
integrations-copy-diagnostics = Copy diagnostics
integrations-diagnostics-detail = Detail: { $detail }
integrations-diagnostics-latency = Latency: { $ms } ms
integrations-diagnostics-outcome = Outcome: { $outcome }
integrations-diagnostics-provider = Provider: { $slug }
integrations-diagnostics-title = Connection diagnostics
integrations-revoke-impact = { $provider } is used by { $automations } automation(s) and { $connections } other connection(s). They will stop working after revoke.
integrations-revoke-impact-unknown = Dependents could not be inspected here. Revoke only if nothing else uses { $provider }.
integrations-source-approval-required = Approval required: { $count } server(s)
integrations-source-approved = All registered servers are approved
integrations-source-changed = Changed since approval: { $count } server(s)
integrations-source-last-sync = Last sync: { $when }
integrations-source-sync-error = Last sync error: { $error }

integrations-source-remove-confirm = Remove MCP server { $name }? Its tools and UI resources will no longer be available.
integrations-source-remove-title = Remove MCP server
integrations-source-removed = MCP server { $name } removed
integrations-source-remove-failed = MCP server removal failed

# #3235 — provider credential fields (label, required/secret) rendered by the Integrations form.
integrations-field-secret = Secret
integrations-field-configuration = Configuration
integrations-field-required = Required
integrations-field-optional = Optional
integrations-field-secret-placeholder = Stored in the secrets vault
integrations-field-value-placeholder = Value stored with the connection
integrations-field-aria-secret = secret
integrations-field-aria-configuration = configuration
integrations-field-required-error = { $label } is required.
integrations-connect-manual-title = Or paste the credentials
integrations-connect-secure-title = Connect securely
integrations-connect-manual-desc = A workspace without a managed OAuth app can store the same credential set by hand; secrets are written to the connection vault.
integrations-visibility-label = Visibility

# Files tab — provider file browser (#3141)
# Every label of the shared Google Drive / OneDrive / SharePoint browser.
integrations-files-tab = Files
integrations-files-eyebrow = Provider files
integrations-files-title = Files
integrations-files-desc = Browse the drives, libraries and folders of a connected account, preview a file and import the selection into General Bots Drive.
integrations-files-refresh = Refresh files
integrations-files-provider = Provider
integrations-files-search = Search files
integrations-files-search-placeholder = Name contains…
integrations-files-sort = Sort files
integrations-files-name = Name
integrations-files-type = Type
integrations-files-size = Size
integrations-files-modified = Modified
integrations-files-tree-aria = Drives and folders
integrations-files-breadcrumb-aria = Folder path
integrations-files-loading = Loading files…
integrations-files-table-aria = Provider files
integrations-files-select-all = Select all files in this folder
integrations-files-more = Load more files
integrations-files-destination = Destination
integrations-files-bucket = GB bucket
integrations-files-format = Export format
integrations-files-destination-aria = Destination folder
integrations-files-reconnect = Reconnect
integrations-files-import = Import to GB
integrations-files-not-connected = not connected
integrations-files-not-configured = not configured
integrations-files-checking-connections = Checking connected accounts…
integrations-files-connections-error = The connected accounts could not be listed.
integrations-files-no-provider = No external drive is connected for this workspace.
integrations-files-connection-ok = Connected
integrations-files-write-granted = import allowed
integrations-files-read-only = read-only grant — reconnect to allow import
integrations-files-loading-tree = Loading drives and folders…
integrations-files-tree-places = Places
integrations-files-my-drive = My Drive
integrations-files-shared-account = Shared with me
integrations-files-search-sites = Search sites
integrations-files-sites = Sites
integrations-files-libraries = Libraries
integrations-files-no-libraries = This site has no document library the grant can read.
integrations-files-folder = Folder
integrations-files-google-native = Google document
integrations-files-text = Text
integrations-files-error-not-connected = This workspace has not connected the account.
integrations-files-error-reconnect = The grant expired or was revoked — reconnect the account.
integrations-files-error-not-configured = This deployment has no OAuth client for this provider.
integrations-files-error-read-only = The grant is read-only — reconnect and allow import.
integrations-files-error-rate-limited = The provider is rate-limiting requests — try again later.
integrations-files-error-denied = The grant does not cover this item.
integrations-files-error-not-found = The item does not exist or is not visible.
integrations-files-error-provider = The provider could not complete the request.
integrations-files-error-invalid = The provider refused this request. Check the selection and destination.
integrations-files-error-mapping = The column mapping does not match this list.
integrations-files-error-path = That destination path is not allowed.
integrations-files-error-too-large = The selection is larger than the transfer limit.
integrations-files-error-conflict = The remote item changed since it was read.
integrations-files-error-drive = The General Bots Drive repository is unavailable.
integrations-files-error-csrf = Security token missing. Reload this page and try again.
integrations-files-error-generic = The request failed.
integrations-files-no-search-results = No file matches this search in the current folder.
integrations-files-empty-folder = This folder has no files.
integrations-files-preview-loading = Loading preview…
integrations-files-preview-title = File preview
integrations-files-folder-note = A folder imports everything inside it. Open it to choose individual files.
integrations-files-sharepoint-preview-note = SharePoint library files open in SharePoint; import a SharePoint list from the transfer bar to bring data into GB.
integrations-files-preview-unsupported = This file type has no inline preview.
integrations-files-preview-load = Load preview
integrations-files-open-provider = Open in provider
integrations-files-native-note = A Google document has no bytes to preview. Choose an export format when importing.
integrations-files-preview-unavailable = This preview is not available from this connection.
integrations-files-preview-too-large = This file is too large for an inline preview; import it to read the full document.
integrations-files-destination-unavailable = No General Bots Drive destination is available for this account.
integrations-files-destination-choosing = Choosing a destination…
integrations-files-destination-loading = Loading folders…
integrations-files-destination-empty = This folder has no subfolder — the import lands here.
integrations-files-kb = Knowledge base
integrations-files-quota = { $used } of { $total } used ({ $percent }%)
integrations-files-selected-count = { $count } selected
integrations-files-destination-to = to { $path }
integrations-files-importing = Importing…
integrations-files-no-destination = Choose a destination folder first.
integrations-files-no-selection = Select at least one file to import.
integrations-files-sharepoint-site = SharePoint site
integrations-files-sharepoint-list = SharePoint list
integrations-files-sharepoint-note = A SharePoint list becomes a CSV in the destination folder; library documents stay in SharePoint.
integrations-files-sharepoint-loading = Loading the SharePoint lists…
integrations-files-sharepoint-empty = This site has no list the grant can read.
integrations-files-sharepoint-site-required = Choose a SharePoint site first.
integrations-files-sharepoint-list-required = Choose a SharePoint list to import.
integrations-files-sharepoint-site-invalid = The selected site id is not valid — choose the site again.
integrations-files-sharepoint-list-invalid = The selected list id is not valid — choose the list again.
integrations-files-sharepoint-path = This destination folder and list name do not form an allowed path.
integrations-files-sharepoint-provenance = { $site } · { $list } · { $columns } columns → { $destination }
integrations-files-sharepoint-provenance-unmapped = { $site } · { $list } → { $destination }
integrations-files-job-columns = { $count } columns
integrations-files-job-skipped = { $count } skipped
integrations-files-job-retry-aria = Retry { $name } with the same request
integrations-files-open-drive = Open in Drive
integrations-files-retry = Retry
integrations-files-job-completed = Imported
integrations-files-job-partial = Imported with failures
integrations-files-job-failed = Failed
integrations-files-job-running = Importing…
integrations-files-job-progress = { $done } of { $total } · { $failed } failed
integrations-files-job-timeout = Still running — check the transfer list later.
integrations-files-jobs-title = Import results
integrations-files-refreshing = Refreshing files…
integrations-files-reconnect-hint = Reconnect the account in Connected, then come back.
integrations-files-provider-gdrive = Google Drive
integrations-files-provider-onedrive = OneDrive
integrations-files-provider-sharepoint = SharePoint


# Jobs tab — one-way bridge jobs (#3145)
integrations-jobs-tab = Jobs
integrations-jobs-eyebrow = Bridge jobs
integrations-jobs-title = Transfer jobs
integrations-jobs-desc = Every import and export runs as a one-way job. Watch progress, read the per-item report and resolve a version conflict without merging.
integrations-jobs-refresh = Refresh jobs
integrations-jobs-new = New job
integrations-jobs-loading = Loading jobs…
integrations-jobs-error = The transfer jobs could not be listed.
integrations-jobs-empty = No transfer job yet. Import files in the Files tab or start one here.
integrations-jobs-empty-filter = No job matches this filter.
integrations-jobs-search = Search jobs
integrations-jobs-search-placeholder = Source, destination or provider
integrations-jobs-direction = Direction
integrations-jobs-all-directions = All directions
integrations-jobs-direction-import = Imports
integrations-jobs-direction-export = Exports
integrations-jobs-direction-import-one = Import
integrations-jobs-direction-export-one = Export
integrations-jobs-all-statuses = All statuses
integrations-jobs-status-running = Running
integrations-jobs-status-completed = Completed
integrations-jobs-status-partial = Completed with failures
integrations-jobs-status-conflict = Conflict
integrations-jobs-status-failed = Failed
integrations-jobs-counters = { $imported } imported · { $skipped } skipped · { $failed } failed
integrations-jobs-count = { $count } jobs
integrations-jobs-progress = { $done } of { $total }
integrations-jobs-progress-waiting = Measuring the selection…
integrations-jobs-job-id = Job
integrations-jobs-created = Created
integrations-jobs-updated = Updated
integrations-jobs-duration = Duration
integrations-jobs-source = Source
integrations-jobs-destination = Destination
integrations-jobs-detail = Job detail
integrations-jobs-detail-loading = Loading the job…
integrations-jobs-entry-imported = Imported
integrations-jobs-entry-skipped = Skipped
integrations-jobs-entry-failed = Failed
integrations-jobs-entry-conflict = Conflict
integrations-jobs-entry-planned = Planned (dry run)
integrations-jobs-entry-created = Created
integrations-jobs-entry-updated = Updated
integrations-jobs-error-title = The job failed
integrations-jobs-error-hint = Reconnect the account in Connected, then run the job again.
integrations-jobs-error-too-large = The selection is larger than the job limit.
integrations-jobs-error-path = The path is not allowed.
integrations-jobs-error-invalid = The request was refused.
integrations-jobs-error-mapping = The column mapping was refused.
integrations-jobs-reconnect-hint = Reconnect the account in Connected, then run the job again.
integrations-jobs-report = Per-item report
integrations-jobs-report-count = { $count } entries
integrations-jobs-report-item = Item
integrations-jobs-report-status = Status
integrations-jobs-report-detail = Detail
integrations-jobs-report-bytes = Bytes
integrations-jobs-report-empty = No per-item entry was recorded.
integrations-jobs-report-truncated = The report is capped at 200 entries; the counters cover the whole job.
integrations-jobs-stat-imported = Imported
integrations-jobs-stat-skipped = Skipped
integrations-jobs-stat-failed = Failed
integrations-jobs-stat-bytes = Bytes
integrations-jobs-conflict-title = Version conflict — nothing was merged
integrations-jobs-conflict-desc = The provider changed this file after the version this job used. Both sides stay as they are until you choose one.
integrations-jobs-conflict-name = File
integrations-jobs-conflict-local = Version this job had
integrations-jobs-conflict-remote = Version on the provider
integrations-jobs-conflict-remote-id = Provider item
integrations-jobs-conflict-replace = Replace provider copy
integrations-jobs-conflict-replace-hint = Writes the GB copy over the provider copy, guarded by the version shown above.
integrations-jobs-conflict-keep = Keep provider copy
integrations-jobs-conflict-keep-hint = Nothing is written to the provider.
integrations-jobs-conflict-kept = The provider copy was kept. Nothing was written.
integrations-jobs-conflict-replaced = A new export job was started to replace the provider copy.
integrations-jobs-conflict-confirm = Replace the provider copy with the GB copy? The provider version must still be the one shown.
integrations-jobs-conflict-unsupported = This conflict cannot be resolved here; check the report entries marked as conflicts.
integrations-jobs-rerun = Run again
integrations-jobs-rerun-hint = A second import skips files that were already brought over.
integrations-jobs-rerun-running = Starting…
integrations-jobs-rerun-export-hint = An export is not replayed to avoid a second copy on the provider.
integrations-jobs-rerun-sharepoint-hint = The column mapping is not stored on the job — start a new job from New job.
integrations-jobs-notice-created = Job started: { $id }
integrations-jobs-open-files = Open Files
integrations-jobs-new-eyebrow = One-way bridge
integrations-jobs-new-title = New job
integrations-jobs-new-desc = An import never writes to the provider; an export never reads back into General Bots.
integrations-jobs-mode = Job type
integrations-jobs-mode-export = Export a GB file
integrations-jobs-mode-import = Import a SharePoint list
integrations-jobs-provider-empty = No connected provider can run this job. Connect one in the Connected tab.
integrations-jobs-key = Path inside the bucket
integrations-jobs-key-placeholder = reports/q3.csv
integrations-jobs-name = Name on the provider
integrations-jobs-name-hint = Blank uses the last segment of the path.
integrations-jobs-pick-file = GB file to export
integrations-jobs-no-file = No file selected
integrations-jobs-file-aria = GB bucket path
integrations-jobs-file-empty = No file in this folder.
integrations-jobs-destination-folder = Provider folder
integrations-jobs-folder-aria = Provider folder path
integrations-jobs-folder-root = Root
integrations-jobs-folder-loading = Loading folders…
integrations-jobs-folder-empty = No subfolder here.
integrations-jobs-folder-error = The folders could not be listed.
integrations-jobs-folder-hint = The current folder is where the file is written.
integrations-jobs-sharepoint-site = Site
integrations-jobs-sharepoint-list = List
integrations-jobs-sharepoint-loading = Loading…
integrations-jobs-sharepoint-columns-empty = Choose a list to see its columns.
integrations-jobs-mapping = Column mapping (CSV header → list column)
integrations-jobs-mapping-hint = Unticked columns are left out of the CSV.
integrations-jobs-mapping-header = CSV header
integrations-jobs-conflict-policy = When the target already exists
integrations-jobs-policy-skip = Skip it
integrations-jobs-policy-overwrite = Overwrite it
integrations-jobs-policy-keep-both = Keep both
integrations-jobs-dry-run = Dry run — count and validate, write nothing
integrations-jobs-run = Start job
integrations-jobs-run-running = Starting…
integrations-jobs-field-required = Fill the required fields.

integrations-jobs-status-scheduled = Scheduled
integrations-jobs-status-paused = Paused
integrations-jobs-status-cancelled = Cancelled
integrations-jobs-control-running = Updating the job…
integrations-jobs-control-ok = The job status was updated.
integrations-jobs-pause = Pause
integrations-jobs-resume = Resume
integrations-jobs-cancel = Cancel
integrations-jobs-retry = Retry
integrations-jobs-audit = Audit trail
integrations-jobs-audit-loading = Loading the audit trail…
integrations-jobs-audit-action = Action
integrations-jobs-audit-outcome = Outcome
integrations-jobs-audit-counts = Counts
integrations-jobs-audit-at = When
integrations-jobs-paused-revoked = The connection was revoked. Reconnect it, then resume the job.
integrations-jobs-dead-letter-hint = This job exhausted its retries. Retry starts a fresh bounded attempt.
integrations-jobs-dead-letter = Dead letter
integrations-jobs-schedule = Schedule
integrations-jobs-schedule-hint = Optional. cron: minute hour day month weekday, every:minutes or once:RFC3339. Drive and OneDrive only.

integrations-jobs-schedule-prompt = cron: minute hour day month weekday, every:minutes or once:RFC3339
integrations-jobs-scheduled-ok = The job is scheduled.

integrations-jobs-reconcile-title = Reconciliation across attempts
integrations-jobs-reconcile-attempts = { $count } attempts
integrations-jobs-reconcile-count = { $count } rows · { $attempts } attempts
integrations-jobs-reconcile-filter = Show
integrations-jobs-reconcile-filter-all = All outcomes
integrations-jobs-reconcile-filter-failing = Still failing
integrations-jobs-reconcile-filter-recovered = Recovered
integrations-jobs-reconcile-filter-unverified = Unverified
integrations-jobs-reconcile-summary = { $imported } imported · { $skipped } skipped · { $unresolved } unresolved
integrations-jobs-reconcile-missing = { $missing } items were never reported by any attempt.
integrations-jobs-reconcile-verification = Destination verification: { $verified } verified · { $unverified } unverified
integrations-jobs-reconcile-verification-unavailable = Destination verification is unavailable; imported items stay unverified.
integrations-jobs-reconcile-verify = Verify at destination
integrations-jobs-reconcile-verifying = Checking the destination…
integrations-jobs-reconcile-item = Item
integrations-jobs-reconcile-revision = Revision
integrations-jobs-reconcile-initial = Initial outcome
integrations-jobs-reconcile-last = Last attempt
integrations-jobs-reconcile-remaining = Remaining action
integrations-jobs-reconcile-open = Inspect item
integrations-jobs-reconcile-back = Back to reconciliation
integrations-jobs-reconcile-reason = Last reason
integrations-jobs-reconcile-no-reason = No reason was recorded.
integrations-jobs-reconcile-unverified = Not verified
integrations-jobs-reconcile-unavailable = Unavailable
integrations-jobs-reconcile-verified-at = Verified { $at }
integrations-jobs-reconcile-action-retry = Retry unresolved
integrations-jobs-reconcile-action-verify = Verify
integrations-jobs-reconcile-action-none = None
integrations-jobs-reconcile-action-skipped = Skipped by policy
integrations-jobs-reconcile-action-conflict = Resolve conflict
integrations-jobs-reconcile-action-planned = Waiting
integrations-jobs-reconcile-empty = No per-item outcome was recorded for this scope.
integrations-jobs-reconcile-action-previous = Superseded

# Banking category (#4385/#4386)
integrations-category-banking = Banking
integrations-banking-profile-title = Banking access
integrations-banking-read-only = Read-only
integrations-banking-location = Supported location
integrations-banking-account-types = Account types
integrations-banking-permissions = Read permissions
integrations-banking-not-specified = Not specified
integrations-banking-no-permissions = No read permissions declared
integrations-banking-safety-note = Opening details or changing filters never starts consent, import, payment or transfer.
integrations-banking-unavailable = No read adapter is available for this provider yet. Nothing will be requested.
integrations-banking-masked-accounts = Masked accounts
integrations-banking-consent-status = Consent: { $status }
integrations-banking-last-verified = Last verified sync: { $when }
integrations-banking-never-verified = Not verified yet
integrations-banking-no-account = No authorized account
integrations-banking-connection-title = Bank connection
integrations-banking-institution = Institution
integrations-banking-consent-condition = Consent condition
integrations-banking-data-freshness = Data freshness
integrations-banking-freshness-fresh = Fresh
integrations-banking-freshness-pending = Pending verification
integrations-banking-freshness-stale = Stale — refresh needed
integrations-banking-freshness-expired = Consent expired
integrations-banking-freshness-revoked = Access revoked
integrations-banking-freshness-never = Not verified yet
integrations-banking-next-action = Next action
integrations-banking-action-sync = Refresh data
integrations-banking-action-renew = Renew access
integrations-banking-action-reconnect = Reconnect account
integrations-banking-action-select-accounts = Select accounts
integrations-banking-action-none = No action needed
integrations-banking-sync-state = Sync: { $state }
integrations-banking-sync-never-synced = Never synced
integrations-banking-sync-in-progress = In progress
integrations-banking-sync-succeeded = Succeeded
integrations-banking-sync-failed = Failed
integrations-banking-sync-disconnected = Disconnected
integrations-banking-sync-unsupported = Unsupported

# Category labels, availability and action states (#4385)
integrations-category-featured = Featured
integrations-category-llm = LLM Providers
integrations-category-productivity = Productivity
integrations-category-developer = Developer
integrations-category-startups = Startups
integrations-category-small-business = Small Business
integrations-category-finance = Finance
integrations-category-social-messaging = Social & Messaging
integrations-category-lifestyle = Lifestyle
integrations-availability-ready = Available to assistants
integrations-availability-partial = Partial: { $implemented } of { $total } actions implemented
integrations-availability-unconfigured = Not configured
integrations-availability-unsupported = Unsupported
integrations-availability-unavailable = Unavailable
integrations-action-unavailable = Unavailable

# Plaid institution eligibility and sync states (#4391)
integrations-banking-institution-eligibility = Institution eligibility
integrations-banking-eligible = Eligible for read-only transaction feeds
integrations-banking-ineligible = Not eligible for import: { $reason }
integrations-banking-missing-transactions-product = The Transactions product is not enabled for this institution.
integrations-banking-missing-permission = The grant is missing account, balance or transaction read permission. Reauthorize and allow those read scopes.
integrations-banking-unsupported-account = This account type is not supported for read-only transaction import.
integrations-banking-account-not-granted = This account was not selected in the grant.
integrations-banking-selected-accounts = Selected accounts: { $accounts }
integrations-banking-reauthorize = Reauthorize
integrations-banking-sync-now = Refresh transactions
integrations-banking-sync-queued = A refresh is already queued for this institution.
integrations-banking-pending-review = A changed or removed confirmed entry needs review before it is applied again.
integrations-banking-reauth-required = Reauthorization is required before transactions can refresh.
integrations-banking-institution-unavailable = The institution is temporarily unavailable; the last verified sync is kept.
integrations-banking-rate-limited = The provider rate-limited the refresh; try again shortly.
integrations-banking-checklist-title = Before import
integrations-banking-plaid-coverage = Plaid supports selected US and Canadian institutions; eligibility is verified per institution, account and Transactions product.
integrations-banking-account-separate = Institution, account identity and currency are kept separate for every selected account.

# Bank-feed import (#4387)
integrations-banking-import-title = Bank transaction import
integrations-banking-import-last-attempt = Last attempt
integrations-banking-import-last-success = Last success
integrations-banking-import-never = Never
integrations-banking-import-run-state = Run state
integrations-banking-import-state-verified = Verified
integrations-banking-import-state-partial = Partial
integrations-banking-import-state-failed = Failed
integrations-banking-import-state-revoked = Revoked
integrations-banking-import-state-running = Running
integrations-banking-import-state-pending = Pending
integrations-banking-import-state-unknown = Not run yet
integrations-banking-import-counts-label = This run
integrations-banking-import-counts = Added { $added } · Updated { $updated } · Skipped { $skipped } · Failed { $failed }
integrations-banking-import-quarantined = Quarantined for review: { $count }
integrations-banking-import-refresh = Refresh transactions
integrations-banking-import-refreshing = Importing bank transactions…
integrations-banking-import-refresh-ok = Import verified: added { $added } · updated { $updated } · skipped { $skipped } · failed { $failed }
integrations-banking-import-refresh-partial = Import completed with issues: failed { $failed }. Existing verified data was kept.
integrations-banking-import-refresh-failed = Import could not run: { $reason }
integrations-banking-import-no-run = No import has run yet.
integrations-banking-import-revoked-note = Access is revoked. Reconnect the account before refreshing.
integrations-banking-import-error-connector-unavailable = No read adapter is available for this provider yet.
integrations-banking-import-error-consent-inactive = Banking consent is not active.
integrations-banking-import-error-consent-revoked-before-commit = Access was revoked before the import committed.
integrations-banking-import-error-provider-rate-limited = The provider is rate limiting requests. Retry shortly.
integrations-banking-import-error-provider-unavailable = The provider is unavailable. Retry later.
integrations-banking-import-error-generic = The import failed.

# Wise read-only balance statements (#4393)
integrations-banking-wise-title = Wise balance statements
integrations-banking-wise-profile = Wise profile
integrations-banking-wise-balance = Wise balances
integrations-banking-wise-currency = Selected currency
integrations-banking-wise-period = Last verified statement period
integrations-banking-wise-period-start = Statement start
integrations-banking-wise-period-end = Statement end
integrations-banking-wise-last-verified = Last verified statement period: { $when }
integrations-banking-wise-never-verified = Not verified yet
integrations-banking-wise-not-reported = Not reported
integrations-banking-wise-load-profiles = Load profiles
integrations-banking-wise-load-balances = Load balances
integrations-banking-wise-select-profile = Select a profile
integrations-banking-wise-select-balance = Select at least one balance
integrations-banking-wise-sync = Import statements
integrations-banking-wise-syncing = Importing Wise statements…
integrations-banking-wise-verified = Wise statements verified and imported.
integrations-banking-wise-permission-missing = Missing statement permission: the Wise token or grant can read balances only. Prior verified history was kept.
integrations-banking-wise-reauthorization-required = Wise requires renewed authorization before statements can be read.
integrations-banking-wise-access-unsupported = This Wise profile or balance does not support balance statements.
integrations-banking-wise-partial-response = Wise returned an incomplete statement. Nothing was committed and the last verified period was kept.
integrations-banking-wise-consent-required = Authorize read-only banking access, including statement read scope, before importing statements.
integrations-banking-wise-account-not-authorized = The selected balance is not part of this connection's authorized balance set.
integrations-banking-wise-sync-failed = The statement request failed.
integrations-banking-wise-no-profiles = No Wise profiles were reported for this token.
integrations-banking-wise-no-balances = No balances were reported for this Wise profile.
integrations-banking-wise-safety-note = Only bounded read-only statement windows are requested for selected balances. Balances, fees and conversion rows are kept separate; transfers are never allowed.
integrations-banking-wise-capability-disabled = Wise statement capability is disabled. Profiles, balances and existing statement history are unchanged.
integrations-banking-wise-capability-enabled = Wise statement capability is enabled.
integrations-banking-wise-capability-disable = Disable statements
integrations-banking-wise-capability-enable = Enable statements

# Read-only banking consent lifecycle (#4386)
integrations-banking-consent-panel-title = Banking consent
integrations-banking-status-active = Active
integrations-banking-status-pending = Pending authorization
integrations-banking-status-expired = Consent expired
integrations-banking-status-revoked = Revoked
integrations-banking-status-denied = Denied or cancelled
integrations-banking-status-failed = Authorization failed
integrations-banking-status-none = Not authorized
integrations-banking-authorize = Authorize read-only access
integrations-banking-reconnect = Reconnect
integrations-banking-renew = Renew access
integrations-banking-revoke = Revoke access
integrations-banking-revoke-confirm = Revoke banking access? The read-only grant and stored credentials will be removed; confirmed payments and audit history are kept.
integrations-banking-revoke-title = Revoke banking access
integrations-banking-revoked = Banking access revoked.
integrations-banking-revoked-pending = Local access revoked. Provider credential cleanup is pending.
integrations-banking-revoke-failed = Could not revoke banking access. Nothing was changed.
integrations-banking-vault-unavailable = Credential vault unavailable. Nothing was authorized; try again shortly.
integrations-banking-permission-denied = You do not have permission to connect this banking workspace.
integrations-banking-start-failed = Could not start authorization. No access was granted.
integrations-banking-redirect = Redirecting to the provider authorization…
integrations-banking-expires = Consent expires { $when }
integrations-banking-expired = Consent expired { $when }
integrations-banking-provider-revocation-pending = Provider revocation cleanup is pending.
integrations-banking-environment = Environment
integrations-banking-scopes = Granted permissions
integrations-banking-no-scopes = No permissions granted
integrations-banking-affected-accounts = Affected accounts
integrations-banking-denied-detail = Authorization was cancelled or denied at the provider. No active grant was created.
integrations-banking-failed-detail = Authorization did not complete and no active grant was created. Try again.
integrations-banking-expired-detail = This consent expired. Renew or reconnect to authorize again.
integrations-banking-revoked-detail = Access was revoked. Reconnect to grant read-only access again.
integrations-banking-pending-detail = Authorization is waiting for the provider. Nothing is active until it completes.
integrations-banking-import-permission = Read account balances, statements and transactions only. Transfers, payments and Pix are never allowed.
integrations-banking-connection-unavailable = This connection has no active read-only consent. Authorize access to use it.
integrations-oauth-partial = Authorization returned a partial grant. No access was expanded.

integrations-banking-active-detail = Read-only access is active for the selected accounts.
integrations-banking-workspace-context = This action needs a workspace context.

# Pluggy Open Finance Brazilian business account pilot (#4388)
integrations-banking-pluggy-title = Pluggy Open Finance pilot
integrations-banking-pluggy-env-sandbox = Sandbox
integrations-banking-pluggy-env-production = Production (pending verification)
integrations-banking-pluggy-account-types = Supported account types
integrations-banking-pluggy-account-type-checking = Business checking
integrations-banking-pluggy-account-type-savings = Business savings (unsupported)
integrations-banking-pluggy-account-type-unsupported = Unsupported account type
integrations-banking-pluggy-pending-approval = Pending approval
integrations-banking-pluggy-approval-pending = Additional approval pending
integrations-banking-pluggy-approval-complete = No additional approval pending
integrations-banking-pluggy-expiry = Consent expiry
integrations-banking-pluggy-expires = Consent expires { $when }
integrations-banking-pluggy-revoked-at = Revocation
integrations-banking-pluggy-limitation = Limitation
integrations-banking-pluggy-read-only-note = Read account balances and transactions for selected Brazilian business accounts only. Transfers, payments and Pix initiation are never requested.
integrations-banking-pluggy-production-pending = Production stays disabled until the contracted Pluggy permissions are confirmed; the pilot uses the sandbox environment.
integrations-banking-pluggy-load-matrix = Load support matrix
integrations-banking-pluggy-matrix-title = Support matrix
integrations-banking-pluggy-enabled = Enabled
integrations-banking-pluggy-disabled = Disabled
integrations-banking-pluggy-discover-institutions = Discover institutions
integrations-banking-pluggy-institution-select = Select institution
integrations-banking-pluggy-item-id = Pluggy item ID
integrations-banking-pluggy-item-required = Enter or discover a Pluggy item ID first.
integrations-banking-pluggy-connector-id = Connector ID
integrations-banking-pluggy-consent-id = Consent ID
integrations-banking-pluggy-check-status = Check provider status
integrations-banking-pluggy-status-checked = Provider authorization status checked.
integrations-banking-pluggy-load-accounts = Load eligible accounts
integrations-banking-pluggy-accounts-title = Eligible business accounts
integrations-banking-pluggy-no-accounts = No eligible BRL business accounts were reported for this item.
integrations-banking-pluggy-activate = Activate read-only consent
integrations-banking-pluggy-activated = Read-only consent activated for the selected accounts.
integrations-banking-pluggy-refresh = Refresh consent status
integrations-banking-pluggy-refreshed = Consent status refreshed.
integrations-banking-pluggy-sync = Import transactions
integrations-banking-pluggy-syncing = Importing Pluggy transactions…
integrations-banking-pluggy-sync-verified = Import verified: added { $added } · updated { $updated } · skipped { $skipped } · failed { $failed }
integrations-banking-pluggy-sync-partial = Import completed with issues: failed { $failed }. Existing verified data was kept.
integrations-banking-pluggy-select-account = Select at least one eligible business account.
integrations-banking-pluggy-revoke = Revoke Pluggy access
integrations-banking-pluggy-pilot-denied = This workspace is not enabled for the Pluggy pilot or you lack permission.
integrations-banking-pluggy-invalid-request = The request was not accepted. Check provider identifiers and the account selection.
integrations-banking-pluggy-provider-unavailable = Pluggy is unavailable right now. Try again later.
integrations-banking-pluggy-failed = The Pluggy request failed. Nothing was changed.
integrations-banking-pluggy-limitation-pending-authorization = Authorization is waiting for the provider.
integrations-banking-pluggy-limitation-pending-approval = Additional provider approval is required.
integrations-banking-pluggy-limitation-consent-revoked = Access was revoked at the provider.
integrations-banking-pluggy-limitation-consent-expired = Consent expired at the provider.
integrations-banking-pluggy-limitation-unsupported-account-type = Account type is not supported for the pilot.
integrations-banking-pluggy-limitation-unsupported-currency = Only BRL business accounts are supported.
integrations-banking-pluggy-limitation-production-permissions-pending = Production permissions are pending provider confirmation.
integrations-banking-pluggy-limitation-transactions-not-verified = Transaction capability is not verified for this institution.
integrations-banking-pluggy-limitation-connector-not-reported = Provider connector identifier was not reported.
integrations-banking-pluggy-limitation-authorization-failed = Provider authorization failed or was rejected.
integrations-banking-pluggy-limitation-generic = Provider limitation reported.

integrations-banking-truelayer-eligibility-title = TrueLayer account eligibility
integrations-banking-truelayer-check-eligibility = Check eligibility
integrations-banking-truelayer-eligible = Eligible for read-only import: { $count } account(s)
integrations-banking-truelayer-not-eligible = Not eligible for import: { $reason }
integrations-banking-truelayer-needs-selection = Select a supported institution and business accounts before checking eligibility.

# Plaid read-only feed controls (#4391)
integrations-banking-plaid-panel-title = Plaid read-only feed
integrations-banking-plaid-country = Country (US or CA)
integrations-banking-plaid-institution-id = Institution ID
integrations-banking-plaid-institution-name = Institution name
integrations-banking-plaid-granted-accounts = Selected account IDs (comma separated)
integrations-banking-plaid-accounts = Account metadata (JSON or lines: id|subtype|currency|country|mask)
integrations-banking-plaid-business = Business account
integrations-banking-plaid-transactions-product = Transactions product available
integrations-banking-plaid-public-token = Link public token
integrations-banking-plaid-check-eligibility = Check eligibility
integrations-banking-plaid-link = Continue to Plaid Link
integrations-banking-plaid-exchange = Exchange and connect
integrations-banking-plaid-sync = Refresh Plaid transactions
integrations-banking-plaid-disconnect = Disconnect Plaid
integrations-banking-plaid-ready = Eligible for import
integrations-banking-plaid-not-ready = Not eligible for import
integrations-banking-plaid-sync-result = Import verified: added { $added } · updated { $updated } · skipped { $skipped } · failed { $failed }

# #4577 — shared publishing contract capabilities and connection health
integrations-publishing-eyebrow = Publishing destinations
integrations-publishing-title = Publishing capabilities and connections
integrations-publishing-desc = One typed contract per destination: supported media, limits, auth, token refresh and connection health.
integrations-publishing-refresh = Refresh publishing
integrations-publishing-loading = Loading publishing capabilities
integrations-publishing-error = Publishing capabilities are unavailable
integrations-publishing-loaded = {count} publishing destinations
integrations-publishing-error-title = Publishing matrix unavailable
integrations-publishing-error-desc = The shared publishing contract did not answer this request.
integrations-publishing-table-caption = Destination capability matrix and connection health
integrations-publishing-col-destination = Destination
integrations-publishing-col-media = Media
integrations-publishing-col-limits = Limits
integrations-publishing-col-auth = Auth
integrations-publishing-col-targets = Targets
integrations-publishing-col-connection = Connection
integrations-publishing-media-text = Text
integrations-publishing-media-image = Image
integrations-publishing-media-video = Video
integrations-publishing-media-link = Link
integrations-publishing-none = None
integrations-publishing-caption-limit = {count} chars
integrations-publishing-async = Async upload + polling
integrations-publishing-sync = Synchronous publish
integrations-publishing-refresh-supported = Token refresh supported
integrations-publishing-refresh-unsupported = No token refresh
integrations-publishing-scopes = {count} scopes
integrations-publishing-scopes-label = Scopes
integrations-publishing-expires = Expires {when}
integrations-publishing-not-connected = Not connected
integrations-publishing-connect = Connect
integrations-publishing-no-connection = No connection required
integrations-publishing-reconnect = Reconnect
integrations-publishing-disconnect = Disconnect
integrations-publishing-disconnect-confirm = Disconnect this publishing destination? You can reuse the credential in Vault after disconnecting.
integrations-publishing-disconnected = Publishing connection disconnected
integrations-publishing-disconnect-failed = Could not disconnect the publishing connection
integrations-publishing-health-healthy = Healthy
integrations-publishing-health-expiring = Expiring soon
integrations-publishing-health-unverified = Unverified
integrations-publishing-health-error = Test failed
integrations-publishing-health-expired = Expired
integrations-publishing-health-reauth = Reconnect needed
integrations-publishing-health-revoked = Revoked
integrations-publishing-detail-title = Publishing contract
integrations-publishing-contract-version = Contract v{version}

# #4581 — Bluesky handle + app password connection and publishing limits
integrations-bluesky-connect-note = Connect with your Bluesky handle and a dedicated app password. Both stay in the Vault and are never written to bot configuration.
integrations-bluesky-publishing-note = Text, links with rich-text facets, images and MP4 video: media uploads are validated, and video jobs are polled until processing completes.
integrations-publishing-image-limit = Images up to {limit}
integrations-publishing-video-limit = Video up to {limit}
integrations-publishing-video-duration-limit = Video up to {seconds}s
integrations-publishing-aspect-range = Aspect {min}–{max}
integrations-publishing-link-facets = Links + facets

# #4589 — Discord webhook/bot connection, channel picker and publishing limits
integrations-discord-connect-note = Connect with a Discord channel webhook URL or a bot token. Both stay in the Vault; after connecting a bot, use the channel picker to choose an authorized text or announcement channel.
integrations-discord-publishing-note = Text up to 2000 characters, PNG/JPEG/GIF/WebP images and MP4/WebM video attachments up to 10 MiB. Permission, rate-limit, channel-type and file-size failures are reported per receipt without falling back to another channel.
integrations-discord-picker-title = Discord channel
integrations-discord-picker-desc = Discover guilds and writable channels with the stored bot token, then save the target channel for publishing.
integrations-discord-picker-connect-first = Connect a Discord bot token to discover guilds and choose a channel. Webhook connections post to the webhook's fixed channel.
integrations-discord-picker-guild = Guild
integrations-discord-picker-channel = Channel
integrations-discord-picker-load = Load guilds
integrations-discord-picker-loading = Loading Discord guilds and channels…
integrations-discord-picker-save = Save channel
integrations-discord-picker-saving = Saving Discord channel…
integrations-discord-picker-saved = Discord channel saved.
integrations-discord-picker-error = Discord channel discovery or selection failed.
integrations-discord-picker-webhook-fixed = This connection uses a webhook, which posts to the webhook's fixed channel. Rotate the webhook URL to change channels.
integrations-discord-picker-no-guilds = No guilds were returned for this bot token.
integrations-discord-picker-no-channels = No writable text or announcement channels were returned for this guild.
integrations-discord-picker-select-guild = Select a guild first.
integrations-discord-picker-select-channel = Select a text or announcement channel to save.
integrations-discord-picker-selected = Selected channel: {channel}
integrations-publishing-image-types = Image types: {types}
integrations-publishing-video-types = Video types: {types}
integrations-publishing-attachments-limit = Up to {count} attachment(s) per post

# #4587 — Mastodon instance connection, account verification and publishing limits
integrations-mastodon-connect-note = Connect a public HTTPS Mastodon instance with an access token that has read:accounts, read:statuses, write:media and write:statuses. The token stays in the Vault and is bound to that instance host.
integrations-mastodon-publishing-note = Statuses up to 500 characters with visibility, spoiler/CW text, and one PNG/JPEG/GIF/WebP image or MP4/WebM/QuickTime video up to 16 MiB. Asynchronous media processing is polled before the status is created.
integrations-mastodon-account-label = Authenticated account: {account}
integrations-mastodon-account-error = Could not verify the Mastodon account for this connection.

# #4583 — Google Business Profile OAuth, location selection and local post limits
integrations-google-business-connect-note = Connect with Google OAuth using the dedicated business.manage scope. Access and refresh tokens stay in the Vault; after connecting, choose the Business Profile account and location.
integrations-google-business-publishing-note = Text up to 1500 characters, one public HTTPS JPEG/PNG photo up to 5 MB and a call-to-action link. Video local posts are rejected explicitly; quota and API errors are reported per receipt.
integrations-google-business-picker-title = Google Business Profile location
integrations-google-business-picker-desc = Discover accounts and locations with the stored Google token, then save the location used for local posts.
integrations-google-business-picker-connect-first = Connect Google Business Profile with Google OAuth to choose an account and location.
integrations-google-business-picker-account = Account
integrations-google-business-picker-location = Location
integrations-google-business-picker-load = Load accounts
integrations-google-business-picker-loading = Loading Google Business Profile accounts and locations…
integrations-google-business-picker-save = Save location
integrations-google-business-picker-saving = Saving Google Business Profile location…
integrations-google-business-picker-saved = Google Business Profile location saved.
integrations-google-business-picker-error = Google Business Profile account or location discovery failed.
integrations-google-business-picker-no-accounts = No Business Profile accounts were returned for this Google account.
integrations-google-business-picker-no-locations = No locations were returned for this Business Profile account.
integrations-google-business-picker-select-account = Select an account first.
integrations-google-business-picker-select-location = Select a location to save.
integrations-google-business-picker-selected = Selected location: {location}

# #4578 — LinkedIn Organic member/page connection, author discovery and publishing limits
integrations-linkedin-organic-connect-note = Connect with a LinkedIn OAuth 2.0 access token and optional member or organization page selectors. Tokens stay in the Vault; member and organization ids are non-secret target selectors.
integrations-linkedin-organic-publishing-note = Text up to 3000 characters, PNG/JPEG/GIF images up to 10 MiB and MP4 video up to 5 GiB and 15 minutes. Member/page authors are discovered via LinkedIn, uploads use initializeUpload and every post sends the LinkedIn-Version header.

# #4579 — Threads OAuth connection, user id resolution and publishing limits
integrations-threads-connect-note = Connect Threads through a Meta app with the Threads API use case and the threads_basic and threads_content_publish scopes. Authorizing tokens stay in the Vault and are never written to bot configuration.
integrations-threads-publishing-note = Text up to 500 characters, JPEG/PNG images up to 8 MB, and MP4/MOV video up to 1 GB and 5 minutes. Threads containers are polled until processing finishes, then published with the returned post id and permalink.

# #4746 — Integrations app MVP: API keys, webhooks, connectors, ETL fixture and sync
integrations-access-tab = API keys & webhooks
integrations-etl-tab = ETL & connectors
integrations-fixture-load = Load sample data
integrations-fixture-ready = Sample integrations data is ready.
integrations-fixture-inserted = { $count } sample rows were added.
integrations-fixture-forbidden = Administrator access is required to load the sample fixture.
integrations-fixture-failed = Could not load the sample fixture: { $error }
integrations-access-eyebrow = Developer access
integrations-access-title = API keys and webhooks
integrations-access-desc = Create personal API keys, register webhook endpoints signed with Vault secrets, send test deliveries and inspect the delivery log.
integrations-apikeys-title = API keys
integrations-apikeys-refresh = Refresh API keys
integrations-apikeys-desc = Personal access tokens are hashed at rest and shown only once at creation.
integrations-apikeys-name = Key name
integrations-apikeys-name-placeholder = e.g. CI deployment
integrations-apikeys-scopes = Scopes
integrations-apikeys-scope-user = User (self-service)
integrations-apikeys-expiry = Expires in days (optional)
integrations-apikeys-create = Create API key
integrations-apikeys-loading = Loading API keys…
integrations-apikeys-count = { $count } API keys
integrations-apikeys-empty = No API keys yet.
integrations-apikeys-created = API key created. Copy it now; it won't be shown again.
integrations-apikeys-rotate = Rotate
integrations-apikeys-revoke = Revoke
integrations-apikeys-revoked = API key revoked.
integrations-apikeys-rotated = API key rotated. Copy the new secret now.
integrations-apikeys-name-required = Enter a name for the API key.
integrations-apikeys-failed = Could not complete the API key request.
integrations-apikeys-status-active = Active
integrations-apikeys-status-revoked = Revoked
integrations-apikeys-status-expired = Expired
integrations-apikeys-scopes-label = Scopes: { $scopes }
integrations-apikeys-last-used = Last used: { $when }
integrations-apikeys-expires = Expires: { $when }
integrations-copy-secret = Copy secret
integrations-never = never
integrations-webhooks-title = Webhooks
integrations-webhooks-refresh = Refresh webhooks
integrations-webhooks-desc = Endpoints receive signed events. The signing secret is stored in Vault and shown once.
integrations-webhooks-url = Endpoint URL
integrations-webhooks-url-placeholder = https://example.com/webhook
integrations-webhooks-events = Events (comma-separated, blank for all)
integrations-webhooks-events-placeholder = test, action.invoked, sync.completed
integrations-webhooks-create = Add webhook
integrations-webhooks-loading = Loading webhooks…
integrations-webhooks-count = { $count } webhooks
integrations-webhooks-empty = No webhooks yet.
integrations-webhooks-created = Webhook registered. Copy the signing secret now; it won't be shown again.
integrations-webhooks-url-required = Enter an HTTPS endpoint URL.
integrations-webhooks-test = Send test
integrations-webhooks-test-sent = Test event queued. Refresh the delivery log to see the result.
integrations-webhooks-delete = Remove
integrations-webhooks-deleted = Webhook removed.
integrations-webhooks-failed = Could not complete the webhook request.
integrations-webhooks-events-label = Events: { $events }
integrations-webhooks-deliveries-title = Webhook deliveries
integrations-webhooks-deliveries-desc = Choose a webhook to inspect its recent deliveries.
integrations-webhooks-deliveries-loading = Loading deliveries…
integrations-webhooks-deliveries-empty = No deliveries recorded for this webhook.
integrations-webhooks-deliveries-count = { $count } deliveries
integrations-webhooks-col-event = Event
integrations-webhooks-col-status = Status
integrations-webhooks-col-code = Code
integrations-webhooks-col-attempt = Attempt
integrations-webhooks-col-created = Created
integrations-webhooks-col-error = Error
integrations-etl-eyebrow = Data movement
integrations-etl-desc = Tests and syncs run locally. No external services are contacted.
integrations-connectors-title = Connectors
integrations-connectors-refresh = Refresh connectors
integrations-connectors-desc = Source and destination connectors belong to this bot and branch.
integrations-connectors-name = Connector name
integrations-connectors-name-placeholder = e.g. Orders REST source
integrations-connectors-type = Connector type
integrations-connectors-description = Description
integrations-connectors-description-placeholder = What this connector reads or writes
integrations-connectors-schedule = Schedule
integrations-connectors-schedule-placeholder = manual or @hourly
integrations-connectors-schedule-value = Schedule: { $value }
integrations-connectors-create = Create connector
integrations-connectors-loading = Loading connectors…
integrations-connectors-count = { $count } connectors
integrations-connectors-empty = No connectors yet.
integrations-connectors-created = Connector created.
integrations-connectors-name-required = Enter a connector name.
integrations-connectors-test = Test
integrations-connectors-testing = Testing…
integrations-connectors-tested = Connector test: ready.
integrations-connectors-sync = Sync
integrations-connectors-syncing = Syncing…
integrations-connectors-synced = Sync completed.
integrations-connectors-failed = Could not complete the connector request.
integrations-connectors-last-test = Last test: { $value }
integrations-connectors-last-sync = Last sync: { $value }
integrations-connector-sync = Sync
integrations-connector-syncing = Syncing…
integrations-sync-needs-context = Sync needs a workspace context
integrations-sync-ready = Connection is ready for its next sync.
integrations-sync-completed = Sync completed: { $detail }
integrations-sync-failed = Sync failed. Check the stored credentials and try again.
integrations-etl-jobs-title = ETL jobs
integrations-etl-jobs-refresh = Refresh ETL jobs
integrations-etl-jobs-desc = Job runs are local previews. No data is sent to external destinations.
integrations-etl-jobs-name = Job name
integrations-etl-jobs-name-placeholder = e.g. Orders to CSV
integrations-etl-jobs-source = Source connector
integrations-etl-jobs-source-placeholder = Select a source connector
integrations-etl-jobs-destination = Destination connector
integrations-etl-jobs-destination-placeholder = Select a destination connector
integrations-etl-jobs-schedule = Schedule
integrations-etl-jobs-schedule-placeholder = manual, cron: 0 6 * * 1-5
integrations-etl-jobs-schedule-value = Schedule: { $value }
integrations-etl-jobs-transform = Transform (JSON object, optional)
integrations-etl-jobs-transform-placeholder = { "mapping": [] }
integrations-etl-jobs-transform-invalid = Transform configuration must be valid JSON.
integrations-etl-jobs-create = Create ETL job
integrations-etl-jobs-loading = Loading ETL jobs…
integrations-etl-jobs-count = { $count } ETL jobs
integrations-etl-jobs-empty = No ETL jobs yet.
integrations-etl-jobs-created = ETL job created.
integrations-etl-jobs-run = Run now
integrations-etl-jobs-running = Running…
integrations-etl-jobs-ran = ETL job completed.
integrations-etl-jobs-delete = Delete
integrations-etl-jobs-deleted = ETL job deleted.
integrations-etl-jobs-failed = Could not complete the ETL request.
integrations-etl-jobs-name-required = Enter an ETL job name.
integrations-etl-jobs-connectors-required = Create and select a source and destination connector.
integrations-etl-jobs-runs = { $count } runs
integrations-etl-jobs-last-run = Last run: { $value }
integrations-etl-jobs-status = Status: { $status }
integrations-etl-jobs-source-label = From { $source }
integrations-etl-jobs-destination-label = To { $destination }
integrations-etl-need-workspace = Open this app inside a bot workspace to manage connectors and ETL jobs.

# #4582 — Telegram bot-token connection, channel/group picker and publishing limits
integrations-publishing-text-limit = Text up to {count} chars
integrations-telegram-connect-note = Connect with a Telegram bot token from @BotFather. The token (and optional webhook secret) stay in the Vault; after connecting, discover and select the channel or group where the bot can post.
integrations-telegram-publishing-note = Text up to 4096 characters, photo and video captions up to 1024 characters, PNG/JPEG photos up to 10 MiB and MP4 video up to 50 MiB. Permission, chat, rate-limit and file-size failures are reported per receipt without falling back to another chat.
integrations-telegram-picker-title = Telegram channel
integrations-telegram-picker-desc = Discover channels and groups with the stored bot token, then save the target chat for publishing.
integrations-telegram-picker-connect-first = Connect a Telegram bot token to discover channels and groups where the bot can post.
integrations-telegram-picker-chat = Channel or group
integrations-telegram-picker-chat-id = Chat ID or @channel
integrations-telegram-picker-load = Load chats
integrations-telegram-picker-loading = Loading Telegram chats…
integrations-telegram-picker-save = Save chat
integrations-telegram-picker-saving = Saving Telegram chat…
integrations-telegram-picker-saved = Telegram chat saved.
integrations-telegram-picker-error = Telegram chat discovery or selection failed.
integrations-telegram-picker-no-chats = No eligible channels or groups were returned for this bot token. Enter a chat ID or @channel manually.
integrations-telegram-picker-select-chat = Select a channel or group to save.
integrations-telegram-picker-selected = Selected chat: {chat}

# #4588 — Reddit OAuth subreddit publishing and media capability checks
integrations-reddit-connect-note = Connect Reddit with OAuth or a Vault-stored token. A descriptive User-Agent is sent with every request, and tokens never enter bot configuration.
integrations-reddit-publishing-note = Text/self, link and PNG/JPEG/GIF image posts up to 20 MB with a 300-character title. Video is rejected because Reddit publishes no official public video-upload API; subreddit rules, rate limits and unsupported media fail per receipt.
integrations-reddit-picker-title = Reddit subreddit
integrations-reddit-picker-desc = Discover subscribed subreddits with the stored OAuth token, then save the target subreddit for publishing.
integrations-reddit-picker-connect-first = Connect Reddit with the identity, read, submit and mysubreddits scopes to discover subscribed subreddits.
integrations-reddit-picker-subreddit = Subreddit
integrations-reddit-picker-load = Load subreddits
integrations-reddit-picker-loading = Loading Reddit subreddits…
integrations-reddit-picker-save = Save subreddit
integrations-reddit-picker-saving = Saving Reddit subreddit…
integrations-reddit-picker-saved = Reddit subreddit saved.
integrations-reddit-picker-error = Reddit subreddit discovery or selection failed.
integrations-reddit-picker-no-subreddits = No subscribed subreddits were returned for this account.
integrations-reddit-picker-select = Select a subreddit to save.
integrations-reddit-picker-selected = Selected subreddit: {subreddit}

# Connector type option labels (#4746)
integrations-connector-type-rest-api = REST API
integrations-connector-type-csv = CSV
integrations-connector-type-postgres = PostgreSQL
integrations-connector-type-graphql = GraphQL
integrations-connector-type-shopify = Shopify
integrations-connector-type-woocommerce = WooCommerce
integrations-connector-type-google-sheets = Google Sheets
integrations-connector-type-sharepoint = SharePoint
integrations-connector-type-salesforce = Salesforce

# #4540 — Vault-owned credentials picker and retained-item messaging
integrations-vault-picker-label = Credential source
integrations-vault-credential-label = Vault credential
integrations-vault-picker-new = Create a new Vault credential
integrations-vault-picker-loading = Loading Vault credentials…
integrations-vault-picker-note = The connection references the Vault item and never copies the secret into its configuration.
integrations-vault-picker-unavailable = Vault credentials could not be listed. You can still create a new one.
integrations-vault-picker-empty = No Vault credential with a secret is available yet. Create a new one below.
integrations-vault-picker-selected = Selected Vault credential: { $name }
integrations-vault-create-note = Creating a new Vault credential stores the secret in Vault first and links it to this connection.
integrations-vault-picker-retained = Revoking the connection keeps the Vault credential for reuse and rotation. Selected item: { $name }
integrations-fixture-scope = Select the sample workspace and bot to load sample data.
integrations-request-denied = You do not have permission for this action.
integrations-request-limit = Request limit reached. Check your workspace quota or try again later.
integrations-access-disabled = Disabled

integrations-connected-refresh-failed = The connection service did not answer this request, so the list cannot be shown. This is a status check failure, not a disconnected account.
integrations-connected-refresh-cause = Reported cause: { $cause }.

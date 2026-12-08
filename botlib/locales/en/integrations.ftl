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
integrations-revoke-confirm = Revoke this connection? Its stored credentials will be deleted.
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
integrations-files-error-drive = The General Bots Drive repository is unavailable.
integrations-files-error-csrf = Security token missing. Reload this page and try again.
integrations-files-error-generic = The request failed.
integrations-files-no-search-results = No file matches this search in the current folder.
integrations-files-empty-folder = This folder has no files.
integrations-files-preview-loading = Loading preview…
integrations-files-preview-title = File preview
integrations-files-folder-note = A folder imports everything inside it. Open it to choose individual files.
integrations-files-sharepoint-preview-note = SharePoint library files open in SharePoint; import from a library is not available yet.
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
integrations-files-sharepoint-import = Importing SharePoint library files is not available yet.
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

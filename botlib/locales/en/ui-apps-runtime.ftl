# =============================================================================
# General Bots — en — App runtime strings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# Dashboards widget editing
dashboards-edit-widget = Edit Widget
dashboards-widget-title = Title
dashboards-widget-title-placeholder = Widget title
dashboards-widget-type = Type
dashboards-width = Width
dashboards-height = Height
dashboards-data-source = Data source
dashboards-x-axis = X axis field
dashboards-y-axis = Y axis field

# -----------------------------------------------------------------------------
# Dashboards
# -----------------------------------------------------------------------------
dashboards-add-data-source = Add Data Source
dashboards-add-source = Add Data Source
dashboards-add-widget = Add Widget
dashboards-all-sources = All Data Sources
dashboards-analyzing = Analyzing your data...
dashboards-api-key = API Key
dashboards-api-url = API URL
dashboards-apis = APIs
dashboards-ask-data = Ask about your data
dashboards-blank = Blank
dashboards-charts = Charts
dashboards-connection-string = Connection String
dashboards-content = Content
dashboards-create = New Dashboard
dashboards-create-title = Create New Dashboard
dashboards-custom-range = Custom Range
dashboards-data-display = Data Display
dashboards-data-sources = Data Sources
dashboards-database = Database
dashboards-databases = Databases
dashboards-description = Description
dashboards-description-placeholder = Describe what this dashboard shows...
dashboards-file-url = File URL or Path
dashboards-files = Files
dashboards-filter-all = All Dashboards
dashboards-filter-finance = Finance
dashboards-filter-hr = HR
dashboards-filter-marketing = Marketing
dashboards-filter-operations = Operations
dashboards-filter-sales = Sales
dashboards-filters = Filters
dashboards-host = Host
dashboards-internal = Internal
dashboards-last-30d = Last 30 Days
dashboards-last-7d = Last 7 Days
dashboards-last-90d = Last 90 Days
dashboards-last-year = Last Year
dashboards-layout = Layout
dashboards-layout-12col = 12 Columns
dashboards-layout-4col = 4 Columns
dashboards-layout-6col = 6 Columns
dashboards-marketing-template = Marketing
dashboards-my-dashboards = My Dashboards
dashboards-name = Name
dashboards-name-placeholder = My Dashboard
dashboards-operations-template = Operations
dashboards-password = Password
dashboards-port = Port
dashboards-public = Make dashboard public
dashboards-query-placeholder = e.g., Show me sales by region for last quarter...
dashboards-sales-template = Sales
dashboards-search-placeholder = Search dashboards...
dashboards-select-type = Select type...
dashboards-shared = Shared With Me
dashboards-source-description = Description
dashboards-source-description-placeholder = Optional description...
dashboards-source-name = Name
dashboards-source-name-placeholder = My Database
dashboards-source-type = Type
dashboards-start-from = Start from
dashboards-tags = Tags
dashboards-tags-placeholder = sales, marketing
dashboards-templates = Templates
dashboards-test-connection = Test Connection
dashboards-title = Dashboards
dashboards-today = Today
dashboards-use-ssl = Use SSL
dashboards-username = Username
dashboards-warehouses = Cloud Data Warehouses

# -----------------------------------------------------------------------------
# Analytics & campaigns
# -----------------------------------------------------------------------------
analytics-aging-report = Aging Report
analytics-ai-resolution = AI Resolution Rate
analytics-billing-reports = Billing Reports
analytics-cases-category = Cases by Category
analytics-cases-priority = Open Cases by Priority
analytics-xrm-reports = XRM Reports
analytics-lead-conversion = Lead Conversion Rate
analytics-monthly-revenue = Monthly Revenue
analytics-payment-history = Payment History
analytics-resolution-time = Resolution Time (Avg)
analytics-revenue-summary = Revenue Summary
analytics-sales-forecast = Sales Forecast
analytics-sales-pipeline = Sales Pipeline
analytics-support-reports = Support Reports
analytics-won-lost = Won/Lost Analysis
campaign-new = New Campaign
campaigns-all = Monitor
campaigns-lists = Lists
campaigns-templates = Templates
campaigns-title = Campaign Studio

# -----------------------------------------------------------------------------
# Canvas, templates, projects
# -----------------------------------------------------------------------------
canvas-clear = Clear Canvas
canvas-collaborate = Share
canvas-export = Export
canvas-export-title = Export Canvas
canvas-redo = Redo (Ctrl+Y)
canvas-undo = Undo (Ctrl+Z)
templates-title = Message Templates
project-critical-path = Show Critical Path
project-milestones = Show Milestones
project-title = Projects

# -----------------------------------------------------------------------------
# Sheet
# -----------------------------------------------------------------------------
sheet-print = Print
sheet-bold = Bold
sheet-italic = Italic
sheet-underline = Underline
sheet-strikethrough = Strikethrough
sheet-merge-cells = Merge Cells
sheet-merge-refresh-failed = Could not refresh sheet after merge
sheet-pivot-table = Pivot Table
sheet-pivot-stale-sheet = This pivot belongs to another worksheet. Close and reopen the pivot.
sheet-ai-stale-workbook = This AI request belongs to another workbook. Close and reopen the assistant.
sheet-ai-change-range = Change range
sheet-ai-range-use = Use range
sheet-ai-range-cancel = Cancel selection
sheet-ai-select-cells = Select the cells on the sheet…
sheet-ai-range-updated = AI target updated to {range}
sheet-ai-range-invalid = Enter a valid range, such as B2:D8.
sheet-ai-waiting = Waiting for the assistant…
sheet-ai-cancel-request = Cancel request
sheet-ai-request-cancelled = Request cancelled.
sheet-ai-offline = The assistant is unreachable. Check the connection and retry.
sheet-ai-request-error = The assistant could not answer. Retry the request.
sheet-ai-assistant = AI Assistant
sheet-ai-close = Close assistant
sheet-ai-panel = Sheet assistant
sheet-ai-proposal = Proposed change
sheet-ai-discard = Discard
sheet-ai-refresh-proposal = Refresh proposal
sheet-ai-empty-cell = (empty)
sheet-ai-stale-preview = The cell changed while the proposal waited. Refresh it before applying.
sheet-ai-applying = Applying the proposed change…
sheet-ai-applied = Change applied.
sheet-ai-apply-failed = The change was not saved. Try again.
sheet-ai-undo-failed = The change could not be undone. Try again.
sheet-ai-undone = Change undone.
sheet-ai-discarded = Proposal discarded.
sheet-ai-unsupported = The assistant proposed a change this dialog cannot apply.
sheet-ai-invalid-proposal = The assistant's proposal could not be read.
sheet-insert-chart = Insert Chart
sheet-custom-format = Custom Number Format
sheet-find-replace = Find & Replace
sheet-data-validation = Data Validation
sheet-advanced-ranges = Advanced Actions
sheet-array-formulas = Array Formulas
sheet-charts = Charts
sheet-comments = Comments
sheet-conditional-format = Conditional Formatting
sheet-external-links = External Links
sheet-files = Files
sheet-named-ranges = Named Ranges
sheet-none = No spreadsheets yet. Create one to start.
sheet-panels = Panels
sheet-protection = Protection
sheet-validations = Validations
sheet-tab-add = New worksheet
sheet-tab-delete = Delete worksheet
sheet-tab-confirm-delete = Delete worksheet {name}?
sheet-tab-rename-prompt = New worksheet name:
sheet-invalid-value = Invalid value
sheet-loading = Loading...
sheet-panel-load-error = Error loading panel.
sheet-panel-back = Back to sheet
sheet-sidebar-load-error = Error loading sheets.
sheet-sidebar-load-first = Load a spreadsheet first.
sheet-my-sheets = My Sheets
sheet-new = + New
sheet-sheets-count = {count} sheet(s)
sheet-untitled = Untitled Spreadsheet

# ============================================================================
# Docs & XRM runtime strings (#2091 #2092)
# ============================================================================
docs-export-replacements = Replacements applied: {count}
docs-export-degraded = Exported without tables/charts: source data was unavailable ({count} dropped)
docs-compare-ids-required = Both document ids are required.
docs-compare-running = Comparing…
docs-compare-no-differences = No differences found.
docs-compare-failed = Compare failed: {error}
docs-page-count = {count} page(s)
docs-word-count = {count} word(s)
docs-opened-from-drive = Opened from Drive
docs-open-from-drive-failed = Failed to open from Drive: {error}
docs-comment = Comment
docs-references = References
docs-status-online = online
docs-status-offline = offline
xrm-quotes-empty = No quotes yet
xrm-quotes-error = Could not load quotes.
xrm-orders-empty = No orders yet
xrm-orders-error = Could not load orders.

# ============================================================================
# Tasks, canvas, slides & paper runtime strings (#2091)
# ============================================================================
tasks-status-complete = Complete
tasks-status-running = Running
tasks-status-awaiting = Awaiting
tasks-status-paused = Paused
tasks-status-blocked = Blocked

# Quick-intent result card strings (#2838)
tasks-intent-processing = Processing your request...
tasks-intent-done = Done!
tasks-intent-open-app = Open App →
tasks-intent-task-id = Task ID:
tasks-intent-error = Something went wrong
tasks-intent-failed = Failed to process response

canvas-clear-confirm = Clear all elements?
canvas-saved = Saved
canvas-saved-local = Saved (local)
canvas-share-copied = Share link copied to clipboard
canvas-share-link = Share link: {url}
slides-delete-confirm = Delete this presentation?
slides-deleted = Presentation deleted
slides-delete-failed = Delete failed: {error}
slides-saving = Saving…
slides-save-failed = Save failed: {error}
paper-synced = Synced
paper-error = Error
paper-clear-confirm = Are you sure you want to clear all notes?
paper-empty-warning = Please write some notes first!
paper-no-actions = No actions selected!

# ============================================================================
# Project runtime strings (#2092)
# ============================================================================
project-empty-tasks = No tasks in this project
project-empty-tasks-found = No tasks found
project-empty-tasks-short = No tasks
project-select-project-resources = Select a project to view resources
project-resources-failed = Failed to load resources
project-resources-empty = No resources assigned to this project
project-resources-error = Error loading resources
# #4088 — resource overload simulation
project-load-title = Resource load
project-load-hint = Temporary preview — nothing is saved
project-load-total-over = Total overload
project-load-over-days = Days over capacity
project-load-missing = Missing estimates
project-load-hours = { $hours }h
project-load-resource = Resource
project-load-day = Day
project-load-assigned = Assigned
project-load-available = Available
project-load-over = Over
project-load-tasks = Tasks
project-load-empty = No dated effort to simulate. Add hours to assignments to see the load.
project-load-table-caption = Workload by person and day
project-load-reason-holiday = Holiday
project-load-reason-time-off = Time off
project-load-reason-weekend = Non-working day
project-load-candidate = Contributing assignment
project-load-target = Move to
project-load-preview-action = Preview move
project-load-discard = Discard preview
project-load-select-empty = No overloaded assignment to move
project-load-status-feasible = Feasible
project-load-status-overload = Still overloaded
project-load-status-blocked = Blocked by a dependency
project-load-status-delay = Delays the milestone
project-load-status-unknown = Unknown — missing estimates
project-load-status-cycle = Blocked by a dependency cycle
project-load-status-invalid = Cannot preview
project-load-preview-title = Temporary move
project-load-milestone = Milestone
project-load-contractual-milestone = Contractual milestone
project-load-load-line = Overload on affected days
project-load-violation = { $task } cannot start on { $requested }: { $predecessor } finishes on { $required }.
project-load-snapped = The target is not a working day; the nearest working day was used.
project-load-critical-changed = The critical path changed.
project-load-impacted = Impacted tasks
project-load-task = Task
project-load-before = Before
project-load-after = After
project-load-stale = This preview was discarded because the project changed.

# #4292 — whole-schedule resource leveling
project-load-level-action = Level resources
project-load-level-allow-reassign = Allow reassignment
project-load-level-allow-overtime = Allow overtime
project-load-level-allow-splitting = Allow splitting
project-load-level-preserve-deadlines = Preserve deadlines
project-load-level-title = Proposed leveling
project-load-level-before-total = Excess before
project-load-level-after-total = Excess after
project-load-level-moves = Proposed moves
project-load-level-milestones = Affected milestones
project-load-level-none = No overload to level.
project-load-level-pinned = Pinned
project-load-level-pin = Pin
project-load-level-reject = Reject
project-load-level-task = Task
project-load-level-owner = Owner
project-load-level-original = Original
project-load-level-proposed = Proposed
project-load-finish = Finish
project-load-level-daily-hours = Daily hours
project-load-level-float = Float
project-load-level-reason = Reason
project-load-level-unresolved = Unresolved bottlenecks
project-load-level-scarce-role = Scarce role: { $role }
project-load-level-feasible = Overloads resolved
project-load-level-infeasible = Proven infeasible
project-load-level-limit = Search stopped at the time limit
project-load-level-shift-reason = Moved within { $float }d float to { $date } to clear { $hours } overload on { $day }.
project-load-level-reassign-reason = Reassigned to qualified { $resource } to clear { $hours } overload on { $day } without changing dates.
project-load-level-unresolved-reason = { $resource } remains over capacity by { $hours } on { $start }..{ $end }.
project-load-level-alt-unlock = Release a locked task, allow overtime, add qualified capacity or extend the deadline.
project-load-level-alt-role = Scarce role: { $role }.
project-load-level-explanation = Excess { $before } → { $after }; { $count } move(s).
project-load-level-explanation-unresolved = Excess { $before } → { $after }; { $count } unresolved bottleneck(s).
project-task-not-found = Task not found
project-dependency-add-failed = Failed to add dependency
project-dependency-remove-failed = Failed to remove dependency
project-error = Error: {error}
project-import-failed = Import failed: {error}
project-import-mpp-unsupported = Native Microsoft Project (.mpp) files cannot be read here. In Microsoft Project, choose File > Save As > XML, then choose Open again. No project was created.
project-import-choose-xml = Choose XML
project-import-mpp-action = Microsoft Project (.mpp)
project-import-mpp-help = Microsoft Project 2010 and later can be opened directly. Older versions: File > Save As > XML.
project-export-mpp-unavailable = Native Microsoft Project (.mpp) save is not available in this build. Export Project XML (.xml) instead; nothing was overwritten.
project-export-mpp-action = Save Microsoft Project copy (.mpp)
project-export-save-copy-anyway = Save a copy anyway
project-export-overwrite-refused = Destructive overwrite was refused because native Microsoft Project save fidelity could not be established. The original file was left untouched; save a copy or export Project XML instead.
project-export-xml-action = Export Project XML
project-export-unsupported-fields = {count} field(s) cannot be saved at full fidelity: {fields}. Save a copy or export Project XML instead.
project-export-original-action = Download original file
project-export-original-title = Download the original uploaded file (not edited)
project-export-original-unavailable = The original uploaded file was not retained for this project. Export Project XML (.xml) instead; no edited .mpp was written.
project-export-original-corrupt = The retained original file failed its integrity check and will not be downloaded. Export Project XML (.xml) instead.
project-task-xml-rename-title = Rename in retained Project XML
project-task-xml-rename-label = New task name
project-task-xml-rename-action = Rename & preserve XML
project-task-xml-rename-success = Renamed in the retained Project XML; only that Name span changed (revision {revision}).
project-task-xml-rename-failed = Byte-preserving XML rename refused: {error}. No task or source bytes were changed.
project-task-xml-rename-unavailable = This project has no retained Project XML source to patch in place. The task can be renamed in the project model, but exported XML will be regenerated.
project-task-xml-rename-fallback-action = Rename in project model only
project-task-xml-rename-fallback-success = Task renamed in the project model. Exported Project XML will be regenerated, not byte-for-byte preserved.
project-export-preserved-action = Download preserved Project XML
project-export-preserved-unavailable = No fresh byte-preserving XML candidate matches the current project revision. Export Project XML regenerates the document instead.
project-export-regenerated-xml-action = Export regenerated Project XML
project-import-mpp-version-unsupported = This file is {version}. Only Microsoft Project 2010 and later can be read directly. In Microsoft Project, choose File > Save As > XML. No project was created.
project-import-mpp-password = This Microsoft Project (.mpp) file is password protected, so its contents cannot be read. Remove the password in Microsoft Project, then try again or save it as XML. No project was created.
project-select-project-first = Select a project first
project-export-failed = Export failed: {error}
project-name-required = Please enter a project name
project-create-failed = Failed to create project: {error}
project-task-name-required = Please enter a task name
project-create-task-failed = Failed to create task

# Office app chrome labels (i18n)
slides-sorter = Slide sorter
slides-title = Slides
slides-undo-save-style-failed = Could not save style change
slides-undo-delete-failed = Could not save deletion
slides-undo-restore-failed = Could not restore element
collab-undo-skipped = A collaborator changed this — nothing was undone.
collab-undo-other-worksheet = The change belongs to another worksheet — switch to it and undo there.
collab-undo-cell-gone = That cell is no longer on the sheet — nothing was undone.
collab-undo-other-slide = The change belongs to another slide — open it and undo there.
collab-undo-element-gone = That element is no longer on the slide — nothing was undone.
collab-undo-other-deck = The change belongs to another deck — open it and undo there.
collab-undo-partial = Undid only your own changes: { $count } touched by a collaborator.
collab-offline-queued = Offline — the change will sync when you reconnect.
collab-offline-synced = Back online — { $count } offline edit(s) merged.
docs-files = Files
docs-panels = Panels
docs-outline = Outline
docs-styles = Styles
docs-footnotes = Footnotes
docs-endnotes = Endnotes
docs-toc = Table of contents
docs-ai-panel = AI panel
sheet-font-family = Font family
sheet-font-size = Font size
docs-font-family = Font family
docs-font-size = Font size
slides-font-family = Font family
slides-font-size = Font size
slides-font-identity-any = Font
slides-font-identity-heading = Heading
slides-font-identity-body = Body
slides-font-identity-mono = Monospace
docs-no-documents-yet = No documents yet. Click + New.
# #3866 — Docs startup: the file area announces progress and offers a way back.
docs-loading = Loading documents…
docs-auth-required = Sign in again to open your documents.
docs-sign-in = Sign in
docs-load-failed = We couldn't load your documents.
docs-retry = Try again
docs-open-failed = Could not open the document.
docs-reference-numbered = Reference { $number }
docs-no-references-yet = No references yet — add one below, then insert a citation.
docs-presenting = Presenting

# semantic i18n key (#2542)
templates-channel-notification = Notification

# semantic i18n key (#2542)
templates-create = Create Template

# semantic i18n key (#2542)
templates-name-label = Template Name

# semantic i18n key (#2542)
templates-channel-label = Channel

# semantic i18n key (#2542)
templates-subject-label = Subject (for email)

# semantic i18n key (#2542)
templates-ai-prompt-label = AI Prompt (optional)

# semantic i18n key (#2542)
templates-available-variables = Available Variables

# semantic i18n key (#2542)
templates-preview-title = Template Preview

# semantic i18n key (#2542)
project-loading-projects = Loading projects...

# semantic i18n key (#2542)
project-list-empty = No projects found

# semantic i18n key (#2542)
project-list-load-failed = Failed to load projects

# semantic i18n key (#2542)
project-list-error = Error loading projects

# semantic i18n key (#2542)
project-list-retry = Retry

# semantic i18n key (#2542)
project-list-session-expired = Your session expired. Sign in to view projects.

# semantic i18n key (#2542)
project-list-sign-in = Sign in

# semantic i18n key (#2542)
project-select-project-title = Select a Project

# semantic i18n key (#2542)
project-no-project-selected-status = No project selected

# semantic i18n key (#2542)
project-no-project-selected-title = No Project Selected

# semantic i18n key (#2542)
project-status-planning = Planning

# semantic i18n key (#2542)
project-status-not-started = Not Started

# semantic i18n key (#2542)
project-progress-label = Progress:

# semantic i18n key (#2542)
project-action-comments = 💬 Comments

# semantic i18n key (#2542)
project-action-open = 📂 Open

# semantic i18n key (#2542)
project-action-export = ⬇ Export

# semantic i18n key (#2542)
project-zoom-quarter = Quarter

# semantic i18n key (#2542)
project-fit-to-screen = Fit to Screen

# semantic i18n key (#2542)
project-col-task-name = Task Name

# semantic i18n key (#2542)
project-col-duration = Duration

# semantic i18n key (#2542)
project-col-progress = Progress

# semantic i18n key (#2542)
project-col-assignee = Assignee

# semantic i18n key (#2542)
project-select-to-view-tasks = Select a project to view tasks

# semantic i18n key (#2542)
project-no-tasks-to-display = No tasks to display

# semantic i18n key (#2542)
project-select-to-view-timeline = Select a project to view timeline

# semantic i18n key (#2542)
project-select-from-sidebar = Select a project from the sidebar or create a new one

# semantic i18n key (#2542)
project-select-task-details = Select a task to view details

# semantic i18n key (#2542)
campaign-wizard-step-channel = Channel

# semantic i18n key (#2542)
campaign-wizard-audience = Audience

# semantic i18n key (#2542)
campaign-wizard-schedule = Schedule

# semantic i18n key (#2542)
campaign-wizard-review = Review

# semantic i18n key (#2542)
campaign-wizard-choose-channels = Choose channels

# semantic i18n key (#2542)
campaign-wizard-channels-hint = Multi-channel dispatch sends in parallel per channel.

# semantic i18n key (#2542)
campaign-wizard-channel-push = Push

# semantic i18n key (#2542)
campaign-wizard-campaign-name = Campaign name

# semantic i18n key (#2542)
campaign-wizard-saved-list = Saved list

# semantic i18n key (#2542)
campaign-wizard-dynamic-segment = Dynamic segment

# semantic i18n key (#2542)
campaign-wizard-tag-filter = Tag filter

# semantic i18n key (#2542)
campaign-wizard-list-segment = List / segment

# semantic i18n key (#2542)
campaign-wizard-all-contacts = All contacts

# semantic i18n key (#2542)
campaign-wizard-vip-customers = VIP customers

# semantic i18n key (#2542)
campaign-wizard-recent-leads = Recent leads

# semantic i18n key (#2542)
campaign-wizard-estimated-reach = Estimated reach

# semantic i18n key (#2542)
campaign-wizard-estimated-contacts = — contacts

# semantic i18n key (#2542)
campaign-wizard-generate-copy-ai =  Generate copy with AI

# semantic i18n key (#2542)
campaign-wizard-ai-image-instagram =  AI image (Instagram)

# semantic i18n key (#2542)
campaign-wizard-ai-video-script =  AI video script

# semantic i18n key (#2542)
campaign-wizard-manual-template =  Manual / template

# semantic i18n key (#2542)
campaign-wizard-ai-prompt = AI prompt

# semantic i18n key (#2542)
campaign-wizard-template = Template

# semantic i18n key (#2542)
campaign-wizard-template-promo = Promo

# semantic i18n key (#2542)
campaign-wizard-template-newsletter = Newsletter

# semantic i18n key (#2542)
campaign-wizard-template-event-invite = Event invite

# semantic i18n key (#2542)
campaign-wizard-mode = Mode

# semantic i18n key (#2542)
campaign-wizard-send-now = Send now

# semantic i18n key (#2542)
campaign-wizard-at-specific-time = At specific time

# semantic i18n key (#2542)
campaign-wizard-drip-sequence = Drip sequence

# semantic i18n key (#2542)
campaign-wizard-when = When

# semantic i18n key (#2542)
campaign-wizard-timezone-sao-paulo = America/Sao_Paulo

# semantic i18n key (#2542)
campaign-wizard-timezone-new-york = America/New_York

# semantic i18n key (#2542)
campaign-wizard-timezone-lisbon = Europe/Lisbon

# semantic i18n key (#2542)
campaign-wizard-channels = Channels

# semantic i18n key (#2542)
campaign-wizard-launch-campaign = Launch campaign

# semantic i18n key (#2542)
campaigns-loading = Loading campaigns…

# semantic i18n key (#2542)
campaigns-unavailable = Campaigns unavailable

# semantic i18n key (#2542)
campaigns-email-filter = 📧 Email

# semantic i18n key (#2542)
campaigns-instagram-filter = 📸 Instagram

# semantic i18n key (#2542)
campaigns-facebook-filter = 📘 Facebook

# semantic i18n key (#2542)
campaigns-table-campaign = Campaign

# semantic i18n key (#2542)
campaigns-table-delivered = Delivered

# semantic i18n key (#2542)
campaigns-table-opened = Opened

# semantic i18n key (#2542)
campaigns-table-clicked = Clicked

# semantic i18n key (#2542)
campaigns-table-replied = Replied
campaigns-table-suppressed = Suppressed
campaigns-table-failed = Failed
campaigns-table-pending = Pending
campaigns-table-queued = Queued

# semantic i18n key (#2542)
campaigns-new-list = New List

# semantic i18n key (#2542)
campaigns-loading-lists = Loading lists...

# semantic i18n key (#2542)
campaigns-new-template = New Template

# semantic i18n key (#2542)
campaigns-loading-templates = Loading templates...

# semantic i18n key (#2542)
campaigns-publish-campaign-title = 🚀 Publish Campaign

# semantic i18n key (#2542)
campaigns-recipient-list = Recipient list

# semantic i18n key (#2542)
campaigns-whatsapp-business = WhatsApp Business
campaigns-whatsapp-channels-unsupported = WhatsApp Business messages use the selected campaign recipient list and configured transport. WhatsApp Channels publishing is not supported.

campaigns-instagram-feed-post =  📸 Instagram (feed post)

# semantic i18n key (#2542)
campaigns-publishing = Publishing…

# semantic i18n key (#2542)
campaigns-publish-btn = 🚀 Publish
# #3078 — publish totals must name every counter, not only sent/failed.
campaigns-edit-title = Edit Campaign
campaigns-create-title = Create Campaign
campaigns-published-totals = Published: { $sent } sent, { $failed } failed, { $skipped } skipped across { $channels }.
campaigns-published-errors = No provider for: { $channels }. Nothing was sent on those channels.
campaigns-published-unavailable = Channel unavailable: { $channels }. Nothing was sent on those channels. Configure the delivery transport and try again.

# semantic i18n key (#2542)
campaigns-ai-image-generator = 🖼 AI Image Generator

# semantic i18n key (#2542)
campaigns-prompt = Prompt

# semantic i18n key (#2542)
campaigns-style = Style

# semantic i18n key (#2542)
campaigns-no-style = No style

# semantic i18n key (#2542)
campaigns-photorealistic = Photorealistic

# semantic i18n key (#2542)
campaigns-minimalist = Minimalist

# semantic i18n key (#2542)
campaigns-vibrant = Vibrant

# semantic i18n key (#2542)
campaigns-generating = Generating…

# semantic i18n key (#2542)
campaigns-generate-image-btn = 🖼 Generate

# semantic i18n key (#2542)
campaigns-ai-content-writer = ✨ AI Content Writer

# semantic i18n key (#2542)
campaigns-goal = Goal

# semantic i18n key (#2542)
campaigns-persuasive = Persuasive

# semantic i18n key (#2542)
campaigns-length = Length

# semantic i18n key (#2542)
campaigns-short = Short

# semantic i18n key (#2542)
campaigns-long = Long

# semantic i18n key (#2542)
campaigns-generating-with-ai = Generating with AI…

# semantic i18n key (#2542)
campaigns-generate-btn = ✨ Generate

# semantic i18n key (#2542)
campaigns-list-name = List Name

# semantic i18n key (#2542)
campaigns-static = Static

# semantic i18n key (#2542)
campaigns-dynamic-query-based = Dynamic (query-based)

# semantic i18n key (#2542)
campaigns-segment-query-optional = Segment query (optional)

# semantic i18n key (#2542)
campaigns-create-list = Create List

# semantic i18n key (#2542)
hr-management-title = HR Management

hr-dashboard-cycle = Review cycle
hr-dashboard-source-updated = Source updated
hr-dashboard-on-leave = On leave
hr-sync-incomplete = Incomplete HR dashboard response.
hr-cycle-unconfigured = No active review cycle (not configured)
hr-refreshed-label = Refreshed
hr-sync-denied-data = Access denied — showing the last authorized data.
hr-sync-denied = Access denied — HR data requires an authorized role.
hr-sync-stale = Stale — refresh failed; showing the last loaded data.
hr-sync-error = Unavailable — HR data could not be loaded.
hr-sync-partial = Partial — some HR data could not be loaded; totals may be incomplete.

# semantic i18n key (#2542)
hr-tab-recruitment = Recruitment

# semantic i18n key (#2542)
hr-tab-attendance = Attendance

# semantic i18n key (#2542)
hr-tab-payroll = Payroll

# semantic i18n key (#2542)
hr-tab-benefits = Benefits

# semantic i18n key (#2542)
hr-stat-headcount = Headcount

# semantic i18n key (#2542)
hr-stat-on-leave-today = On leave today

# semantic i18n key (#2542)
hr-stat-open-requisitions = Open requisitions

# semantic i18n key (#2542)
hr-stat-pending-reviews = Pending reviews

# semantic i18n key (#2542)
hr-stat-turnover-90d = Turnover (90d)

# semantic i18n key (#2542)
hr-employee-directory = Employee Directory

# semantic i18n key (#2542)
hr-add-employee = Add Employee

# semantic i18n key (#2542)
hr-filter-all-departments = All Departments

# semantic i18n key (#2542)
hr-dept-engineering = Engineering

# semantic i18n key (#2542)
hr-status-on-leave = On Leave

# semantic i18n key (#2542)
hr-status-terminated = Terminated

# semantic i18n key (#2542)
hr-filter-all-locations = All locations

# semantic i18n key (#2542)
hr-location-remote = Remote

# semantic i18n key (#2542)
hr-field-hire-date = Hire Date

# semantic i18n key (#2542)
hr-field-employment-type = Employment type

# semantic i18n key (#2542)
hr-employment-full-time = Full time

# semantic i18n key (#2542)
hr-employment-part-time = Part time

# semantic i18n key (#2542)
hr-employment-contractor = Contractor

# semantic i18n key (#2542)
hr-employment-intern = Intern

# semantic i18n key (#2542)
hr-job-postings = Internal vacancies

# semantic i18n key (#2542)
hr-post-job = Add internal vacancy

# semantic i18n key (#2542)
hr-pipeline-overview = Pipeline overview

# #4441 — internal vacancies and truthful pipeline states
hr-internal-vacancies = Internal vacancies
hr-add-internal-vacancy = Add internal vacancy
hr-internal-vacancies-empty = No internal vacancies saved yet.
hr-vacancies-unavailable = Internal vacancies could not be loaded.
hr-vacancy-internal = Internal
hr-vacancy-candidates = { $count } candidates
hr-vacancy-view-details = View vacancy: { $title }
hr-vacancy-opened = Opened: { $date }
hr-vacancy-opened-label = Opened date
hr-vacancy-status-open = Open
hr-vacancy-status-closed = Closed
hr-vacancy-details = Internal vacancy details
hr-vacancy-visibility = Visibility
hr-vacancy-public-posting = Public posting
hr-vacancy-public-unavailable = Unavailable. This screen saves internal vacancies only; there is no public job page.
hr-vacancy-applications = Application pipeline
hr-vacancy-applications-unavailable = Unavailable. Application stages are not stored for internal vacancies; imported contacts and review decisions are not counted as applications.
hr-internal-vacancy-note = Saved for internal HR tracking only. No public job page or external notification is created.
hr-vacancy-title-label = Vacancy title
hr-vacancy-select-department = Select a department
hr-vacancy-title-required = Enter a vacancy title.
hr-vacancy-department-required = Choose a department.
hr-save-internal-vacancy = Save internal vacancy
hr-vacancy-saved = Internal vacancy saved.
hr-vacancy-save-failed = Could not save the internal vacancy.
hr-vacancy-not-found = Vacancy details are unavailable. Reload the list.
hr-pipeline-applied = Applied
hr-pipeline-screening = Screening
hr-pipeline-interview = Interview
hr-pipeline-hired = Hired
hr-pipeline-unavailable-note = Application stages are not stored for internal vacancies. Imported contacts and review decisions are not counted as applications.
hr-pipeline-partial-note = Stages without stored data are shown as unavailable.
hr-pipeline-load-failed-note = Pipeline counts are unavailable because recruitment data could not be loaded.
hr-dept-hr = HR

# semantic i18n key (#2542)
hr-todays-attendance = Today's Attendance

# semantic i18n key (#2542)
hr-col-employee = Employee

# semantic i18n key (#2542)
hr-col-clock-in = Clock In

# semantic i18n key (#2542)
hr-col-clock-out = Clock Out

# semantic i18n key (#2542)
hr-col-hours = Hours

# semantic i18n key (#2542)
hr-department-summary = Department Summary

# semantic i18n key (#2542)
hr-review-cycles = Review Cycles

# semantic i18n key (#2542)
hr-start-new-cycle = Start new cycle

# semantic i18n key (#2542)
hr-goal-completion = Goal Completion

# semantic i18n key (#2542)
hr-payroll-runs = Payroll runs

# semantic i18n key (#2542)
hr-run-payroll = Run payroll

# semantic i18n key (#2542)
hr-col-period = Period

# semantic i18n key (#2542)
hr-col-gross = Gross

# semantic i18n key (#2542)
hr-col-taxes = Taxes

# semantic i18n key (#2542)
hr-benefits-enrollment = Benefits enrollment

# semantic i18n key (#2542)
hr-col-plan = Plan

# semantic i18n key (#2542)
hr-col-enrolled = Enrolled

# semantic i18n key (#2542)
hr-col-monthly-cost = Monthly cost

# semantic i18n key (#2542)
hr-training-certifications = Training & certifications

# semantic i18n key (#2542)
hr-add-course = + Add course

# semantic i18n key (#2542)
hr-col-course = Course

# semantic i18n key (#2542)
hr-col-duration = Duration

# semantic i18n key (#2542)
hr-col-assigned = Assigned

# semantic i18n key (#2542)
hr-analytics-title = HR analytics

# semantic i18n key (#2542)
hr-report-headcount-by-department = Headcount by department

# semantic i18n key (#2542)
hr-report-attrition-12m = Attrition (12m)

# semantic i18n key (#2542)
hr-report-time-to-hire = Time to hire

# semantic i18n key (#2542)
hr-report-compensation-distribution = Compensation distribution

# semantic i18n key (#2542)
templates-search-placeholder = Search templates...
templates-name-placeholder = e.g., Welcome Email
templates-subject-placeholder = e.g., Welcome to {{company}}!
templates-body-placeholder = Write your message here. Use {{contact.name}}, {{company}}, etc.
templates-ai-prompt-placeholder = Describe how AI should generate content...

# semantic i18n key (#2542)
project-search-placeholder = Search projects...

# semantic i18n key (#2542)
docs-font-size-placeholder = 12 pt

# semantic i18n key (#2542)
hr-search-employees-placeholder = Search employees...
hr-manager-placeholder = Manager name or email

# semantic i18n key (#2542)
dashboards-loading = Loading dashboards

# semantic i18n key (#2542)
dashboards-query-results = Query results
# semantic i18n key (#2542)
campaign-wizard-campaign-name-placeholder = Spring sale 2026
campaign-wizard-ai-prompt-placeholder = Describe the campaign goal, tone and key offer…
campaigns-img-prompt-placeholder = e.g., Modern coffee shop interior, warm light, product on wooden table, 4:5 vertical composition for Instagram
campaigns-ai-goal-placeholder = e.g., Announce a 20% discount for returning customers this weekend
campaigns-ai-audience-placeholder = e.g., Existing customers aged 25-40 interested in tech
campaigns-list-name-placeholder = e.g., Newsletter subscribers
campaigns-segment-query-placeholder = e.g., status = 'active' AND country = 'BR'
# semantic i18n key (#2542)
dashboards-width-placeholder = 4
dashboards-height-placeholder = 2
dashboards-x-axis-placeholder = date
dashboards-y-axis-placeholder = value
# semantic i18n key (#2542)
campaigns-list-name-required = List name is required
campaigns-failed-save-list = Failed to save list
campaigns-delete-list-confirm = Delete this list?
campaigns-failed-delete-list = Failed to delete list
campaigns-no-lists-yet = No lists yet — create your first one.
campaigns-members = members
campaigns-failed-load-lists = Failed to load lists
campaigns-template-name-required = Template name is required
campaigns-failed-save-template = Failed to save template
campaigns-delete-template-confirm = Delete this template?
campaigns-failed-delete-template = Failed to delete template
campaigns-no-templates-yet = No templates yet — create your first one.
campaigns-failed-load-templates = Failed to load templates
# semantic i18n key (#2542)
dashboards-widget-kpi-card = KPI Card
dashboards-widget-map = Map
dashboards-widget-embed = Embed
dashboards-widget-filter = Filter
dashboards-widget-date-range = Date Range
# semantic i18n key (#2542)
sheet-formula-placeholder = Enter value or formula

# semantic i18n key (#2542)
slides-files = Files

project-dependency-lag-days = Lag days
project-critical-task = Critical
project-dependency-lag = Lag { $days }

project-more-actions = More actions
project-action-details = Details
project-view-label = View
project-view-gantt = Gantt
project-view-timeline = Timeline
project-view-list = List
project-view-board = Board
project-view-resources = Resources
project-mobile-actions = Project actions

player-seek-back-10 = Back 10s
player-play-pause = Play/Pause
player-seek-forward-10 = Forward 10s
player-loop = Loop
viewer-zoom-in = Zoom In
viewer-zoom-out = Zoom Out
code-line-numbers = Line Numbers
code-word-wrap = Word Wrap

# Chat header / app chrome (#2542)
assistant-rows-read = Read
assistant-rows-chars = chars
assistant-rows-items = items
assistant-rows-results = results
assistant-rows-sources = sources

# Artifact download (#2542)
artifact-drawing-not-started = The drawing has not started yet

# Shared app kit toasts (#2521)
app-kit-api-error = API error
app-kit-download-complete = Download complete
app-kit-download-failed = Download failed

# 3073 campaign approval gate
campaigns-col-approval = Approval
campaigns-col-recipients = Recipients
campaigns-approval-request = Request review
campaigns-approval-approve = Approve
campaigns-approval-reject = Reject
campaigns-approval-none = Not requested
campaigns-approval-pending = Pending review
campaigns-approval-approved = Approved
campaigns-approval-rejected = Rejected

# Campaign review actions (#3100)
campaigns-failed-request-review = Failed to request review: { $message }
campaigns-failed-record-approval = Failed to record approval: { $message }

slides-ai-stale-slide = The deck or slide changed. Check the selection and try again.
slides-deck-prompt-label = Describe a deck
slides-deck-prompt-placeholder = e.g. harbour logistics, 6 slides
slides-deck-page-count-placeholder = Slides
slides-deck-audience-placeholder = e.g. the board
slides-deck-generate = Generate
slides-deck-prompt-needed = Describe the deck first.
slides-deck-generating = Generating the deck and the poster…
slides-deck-generated = Generated {count} slides.
slides-deck-generated-poster = A poster was created too.
slides-deck-error = The deck could not be generated.
slides-deck-refine-label = Refine one slide
slides-deck-refine-placeholder = e.g. make slide 3 a chart
slides-deck-refine-apply = Apply
slides-deck-refine-needed = Write the refinement command first.
slides-deck-refining = Applying the refinement…
slides-deck-refined = Refinement applied: {action}
slides-deck-refine-error = The refinement was refused.

# Slides AI notes proposal (#3845)
slides-ai-notes-review = Review notes for slide {n}
slides-ai-notes-preview = Proposed speaker notes
slides-ai-notes-current = Current notes
slides-ai-notes-empty = No current notes
slides-ai-notes-apply = Apply
slides-ai-notes-discard = Discard
slides-ai-notes-undo = Undo
slides-ai-notes-applying = Applying the proposed notes…
slides-ai-notes-applied = Notes applied to slide {n}.
slides-ai-notes-restoring = Restoring the previous notes…
slides-ai-notes-undone = The previous notes were restored.
slides-ai-notes-failed = The notes could not be saved. Try again.

# XRM quote/order approval (#3077)
xrm-approve = Approve
xrm-approved = Approved
xrm-approve-failed = Approve failed
xrm-recheck = Re-check
xrm-recheck-title = Approved without an invoice. Re-check the invoice.
xrm-quote-product = Product
xrm-quote-no-product = No catalog product
sheet-delete-workbook = Delete workbook
sheet-delete-confirm = Delete this workbook for everyone it is shared with?
sheet-delete-done = Workbook deleted

# Sheet co-editing version cursor (#3208)
sheet-conflict-title = This cell changed while you were editing
sheet-conflict-body = { $cell }: { $actor } saved “{ $value }”. Your edit was not applied.
sheet-conflict-empty = (empty)
sheet-conflict-someone = Another author
sheet-conflict-keep = Keep mine
sheet-conflict-take = Take theirs
sheet-conflict-merge = Merge both
sheet-conflict-took-theirs = Kept the other author's value.
sheet-conflict-resolved = Resolved — your edit was saved.
sheet-conflict-unavailable = The cell changed; reload before editing it again.
sheet-conflict-peer-updated = Another author saved this cell first — showing their value
sheet-collab-reconciled = Synced { $count } change(s) you missed

# Sheet recalculation report (#3309)
sheet-recalc-warning-title = Recalculation stopped early
sheet-recalc-warning-body = { $count } cell(s) kept their previous value: { $cells }.
sheet-recalc-warning-more = and { $count } more
sheet-recalc-warning-cap = The recalculation cap was reached; raise BOTSHEET_MAX_RECALC_CELLS to recalculate them.
sheet-recalc-warning-cycle = { $count } of them sit in a reference cycle and cannot be calculated.
sheet-recalc-warning-dismiss = Dismiss
slides-deck-no-deck = Open or create a deck before refining a slide.
slides-deck-prompt-refused = The refinement was refused. Try a different instruction.
slides-deck-read-retry = Could not read the presentation. Your current deck was not changed — try again.
slides-deck-open-from-drive-retry = Could not open the file from Drive. Your current deck was not changed — try again.
slides-deck-rename-retry = Could not rename the presentation. Your edits were kept — try again.
slides-retry-action = Try again
slides-save-not-persisted = Not saved — this presentation has no server copy yet. Your edits are kept; try again.

# #3362 — audit fixes
project-load-failed = Could not load the selected project.
project-tasks-load-failed = Could not load this project’s tasks.
project-loading-tasks = Loading tasks…
project-loading-resources = Loading resources…
project-not-loaded = Wait for the project to finish loading, then try again.

# #3357 — mobile layouts, contextual draft and denied-action feedback
hr-candidates = Candidates
hr-position = Position
hr-queue-applications = Application records
hr-queue-review = Imports to review
hr-queue-description = Only explicit applications appear here. Review unclassified imports separately.
hr-queue-restricted = HR administrator access required
hr-open-profile = Open profile
hr-none = No matching records

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
campaigns-service-unavailable = Campaigns are unavailable right now. Nothing was sent.
# #4098 — monitor counts only measured activity; missing telemetry is explicit.
campaigns-metric-not-measured = Not measured
campaigns-totals-summary = { $count } campaigns
campaigns-totals-unmeasured = { $count } unmeasured — totals are partial
campaigns-publish-failed = Publish failed: { $error }
dashboards-state-denied = You do not have access to dashboards.
dashboards-state-unavailable = Dashboards are unavailable right now.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
templates-channel-bot = Bot
templates-new = New Template

# #3444 — actionable candidate review queue
hr-candidate-queue-title = Choose a queue
hr-review-keyboard-hint = Open a record's review panel to advance it to a vacancy, hold it, reject it or mark it unrelated. A reason is required and the decision records the reviewer and time.
hr-review-disposition = Disposition
hr-review-state-advance = Advanced
hr-review-state-hold = On hold
hr-review-state-reject = Rejected
hr-review-state-unrelated = Unrelated
hr-review-state-none = Needs review
hr-review-state-application = Application
hr-review-open = Review disposition
hr-review-change = Change disposition
hr-review-vacancy = Vacancy
hr-review-reason = Reason
hr-review-reason-placeholder = Why this decision?
hr-review-save = Save review
hr-review-none-vacancy = No vacancy
hr-review-unknown-actor = Unknown reviewer
hr-review-restricted = Review states are unavailable (HR access required).
hr-review-reason-required = Add a reason before saving.
hr-review-vacancy-required = Choose a vacancy to advance this candidate.
hr-review-saved = Review saved.
hr-review-failed = Could not save the review.

# #3376 — Message Templates moved into Campaigns.
templates-edit = Edit Template
templates-save-changes = Save Changes
templates-use-in-campaign = Use in campaign
templates-loading = Loading templates…
templates-load-failed = Could not load message templates. Check your connection and try again.
templates-no-match = No templates match this filter or search.
templates-clear-search-hint = Clear the search or pick another channel.
templates-name-required = Template name is required
templates-saving = Saving…
templates-save-failed = Could not save the template: { $reason }
templates-delete-failed = Could not delete the template: { $reason }
templates-delete-confirm = Delete this template?
templates-copy-suffix = (Copy)
templates-duplicate-failed = Could not duplicate the template: { $reason }
templates-invalid-json = Invalid JSON file
templates-import-failed = Could not import the file: { $reason }
templates-body-label = Body
templates-variable-hint = Use {{variable}} for personalization
templates-unnamed = Unnamed
templates-moved-to-campaigns = Message Templates moved into Campaigns.
templates-open-in-campaigns = Open in Campaigns
templates-channel-email = Email
templates-channel-whatsapp = WhatsApp
templates-channel-social = Social
templates-empty-catalog = No message templates yet — create your first one.
templates-unknown-variable = [variable]

# #3614 — impact preview before a template edit reaches scheduled messages.
templates-impact-title = Scheduled messages affected
templates-impact-summary = { $count } scheduled message(s) still reference this template. They keep their pinned content unless you re-pin them.
templates-impact-checking = Checking affected scheduled messages…
templates-impact-failed = Could not check affected scheduled messages: { $reason }
templates-impact-confirm = Save and re-pin { $count } message(s)
templates-impact-cancel = Keep editing
templates-impact-unscheduled = No send date set
templates-impact-status = Status
templates-impact-channel = Channel
templates-impact-scheduled-for = Scheduled for
templates-impact-preview-note = Preview only — nothing is sent or enqueued.
templates-impact-old = Currently sends
templates-impact-proposed = Proposed
templates-impact-pinned = Pinned content { $version }
templates-impact-untracked = No pinned content
templates-impact-changed = Changed variables: { $vars }
templates-impact-missing = Unmapped variables: { $vars }
templates-impact-approval = Approval is not renewed: the proposed content is not covered by the existing approval.
templates-impact-back-to-campaign = Back to campaign
campaigns-template-draft-kept = Back to { $campaign }. Your template draft is kept.
campaigns-template-draft-restored = Restored your unsaved template draft for { $template }.

# #3593 — data table names, result count and sort direction
table-result-count = { $count } results
table-result-count-one = 1 result
table-no-results = No results
table-sort-ascending = Sorted by { $column }, ascending
table-sort-descending = Sorted by { $column }, descending

# #3504-#3509 — paragraph preview, filmstrip, paper actions, task move, KR panel, project status
project-status-panel-title = Project status
project-blockers-none = No blocked tasks.
project-next-milestone = Next milestone
project-no-date = No date
project-no-milestone = No upcoming milestone.
project-linked-tasks = Linked tasks
project-no-linked-tasks = No tasks are linked by a dependency yet.
project-blockers = Blockers
project-status-counts = {open} open · {done} complete · {total} total
project-complete-preview-title = Open tasks before completing
project-complete-preview-hint = These tasks are still open. Completing the project does not close them.
project-complete-no-open = No open tasks.
project-complete-apply = Mark complete
project-status-cancelled = Status change cancelled. Nothing was saved.
project-status-saving = Saving the new status…
project-status-saved = Status saved. Reloading the project…
project-status-rejected = The status change was rejected: {error}. The project and its tasks are unchanged.

# #3474 — campaign audience, validation and contextual Chat.
campaigns-audience-title = Audience
campaigns-audience-all = All eligible contacts
campaigns-audience-all-source = All contacts
campaigns-audience-eligible = eligible
campaigns-audience-suppressed = excluded by consent
campaigns-audience-sample = Recipient preview
campaigns-audience-pick-list = Pick a list to calculate exclusions exactly.
campaigns-audience-calculating = Calculating audience…
campaigns-audience-ready = Eligibility recalculated: {eligible} eligible, {excluded} suppressed.
campaigns-audience-denied = Not authorized to preview this audience. Scheduling stays blocked.
campaigns-audience-unavailable = Audience preview is unavailable. Scheduling stays blocked until it returns.
campaigns-audience-load-failed = Lists are unavailable. Audience counts cannot be shown.
campaigns-audience-no-matches = No eligible recipients match this audience.
campaigns-audience-ready-frequency = Eligibility recalculated: {eligible} eligible, {held} held by the frequency limit, {excluded} suppressed.
campaigns-frequency-title = Contact frequency
campaigns-frequency-hint = Counts qualifying deliveries across campaigns inside the rolling window. The preview reserves no sends.
campaigns-frequency-enable = Apply a rolling contact limit
campaigns-frequency-legend = Rolling policy
campaigns-frequency-limit = Messages per contact
campaigns-frequency-window = Rolling window (days)
campaigns-frequency-eligible = eligible
campaigns-frequency-held = held by frequency
campaigns-frequency-suppressed = excluded by consent
campaigns-frequency-sample = Contacts held by the frequency limit
campaigns-frequency-calculating = Recounting recent deliveries…
campaigns-frequency-stale = Frequency eligibility is out of date. Recalculate before scheduling.
campaigns-frequency-unavailable = Frequency counts could not be calculated. Scheduling stays blocked until they return.
campaigns-frequency-ready = {eligible} eligible, {held} held by the frequency limit, {suppressed} excluded by consent.
campaigns-frequency-next = Next contact becomes eligible at {time}.
campaigns-frequency-none-next = No held contact has a later eligibility time.
campaigns-frequency-none-held = Every matched contact is still within the limit.
campaigns-frequency-held-item = {name} — held by frequency ({exposure} of {limit}), eligible again at {time}.
campaigns-frequency-roster = {matched} matched, {eligible} eligible after the frequency limit.
campaigns-frequency-validation-stale = Frequency eligibility is out of date. Recalculate before scheduling.
campaigns-validation-content = Add message content before scheduling.
campaigns-validation-denied = Audience preview was denied; scheduling is not allowed.
campaigns-validation-unavailable = Audience eligibility could not be verified; scheduling is not allowed.
campaigns-validation-approval = The approval is out of date for this revision.
campaigns-validation-name = Give the campaign a name before saving.
campaigns-approval-stale = This revision no longer matches the recorded approval. Request a new review before scheduling.
campaigns-approval-already = This campaign is already approved.
campaigns-approval-delivery = Delivery has started. Approval can no longer change.
campaigns-approval-draft = Only drafts can be reviewed.
campaigns-approval-empty = No eligible recipients. Check the audience before requesting review.
campaigns-approval-ended = The review is no longer pending. Check the latest decision.
campaigns-approval-changed = The campaign changed. Check the latest version before trying again.
campaigns-chat-question = Explain exclusions and suggest a clearer subject.
campaigns-chat-save-first = Save the campaign once so Chat receives a revision reference.
campaigns-chat-campaign = Campaign
campaigns-chat-audience = Audience {eligible} eligible, {excluded} excluded by consent.
campaigns-saving = Saving…
campaigns-save-failed = Could not save this campaign: {message}. Your draft is still here.
campaigns-load-failed = This campaign could not be loaded. The draft is unchanged.
campaigns-run-confirm = Run this campaign now?
campaigns-run-started = Campaign is now running.
campaigns-run-failed = Could not start this campaign: {message}.
campaigns-publish-desc = Fan-out of {name} ({channel}). Test and live delivery stay separate.
campaigns-no-lists = No lists
campaigns-lists-error = Lists unavailable
campaigns-pick-list = Pick a recipient list.
campaigns-pick-channel = Pick at least one channel.
campaigns-live-ack = This is a live delivery, not a test send.
campaigns-live-note = The campaign editor preview is the only test surface; publishing sends to the selected list.
campaigns-live-ack-required = Confirm this is a live delivery before publishing.
campaigns-review-requested = Review requested.
campaigns-approval-recorded = Approval decision recorded.
campaigns-delete-confirm = Delete this campaign permanently?
campaigns-deleted = Campaign deleted.
campaigns-delete-failed = Failed to delete campaign: {message}
campaigns-list-created = List created.
campaigns-list-deleted = List deleted.
campaigns-delete-list-hint = Confirm from the desktop shell.
campaigns-preview-subject-empty = Subject not set
campaigns-preview-message-empty = Your message will appear here
campaigns-preview-caption-empty = Your caption will appear here
campaigns-preview-post-empty = Your post will appear here
campaigns-preview-sms-empty = Your SMS message will appear here
campaigns-preview-brand = @your.brand
campaigns-preview-page = Your Page
campaigns-preview-generated-image = Generated image
campaigns-sms-chars = characters
campaigns-sms-split = characters — will be split

# #3509 — project blockers contextual chat
project-blockers-chat = Summarize the blockers for this milestone
project-blockers-context = Project {project} · milestone {milestone}
project-blockers-question = Summarize the blockers for this milestone. Use only this project and its tasks.
project-blockers-placeholder = Ask about the blockers in this project
project-blockers-stale = The project changed. Select the milestone again; the draft was not created.
project-blockers-no-milestone = Select a milestone before summarizing its blockers.
campaigns-image-need-prompt = Describe the image first.
campaigns-image-applied = Image generated — it is applied to the {channel} preview automatically.
campaigns-image-regenerate-prompt = New prompt for this image (regenerate)?
campaigns-ai-need-input = Describe your goal and audience first.
campaigns-ai-draft-ready = AI draft ready — check subject and body, then save.
campaigns-instagram-scheduled = Instagram campaign scheduled (AI content pipeline).
campaigns-instagram-failed = Instagram campaign failed: {message}

# #3480 — live variable preview in message templates.
templates-live-preview = Live preview
templates-sample-values = Synthetic values — nothing is sent
templates-insert-at-caret = Insert at the cursor
templates-ask = Ask why
templates-ask-question = Suggest a shorter version preserving all variables.
templates-unresolved = Unresolved fields: {fields}
templates-missing-count = {count} unresolved
templates-dirty = Unsaved changes
templates-revision = Revision {revision}
templates-preview-empty = Nothing to preview yet.
templates-context-revision = Revision: {revision}
templates-context-unresolved = Unresolved fields: {fields}
templates-context-body = Current body: {body}
templates-access = You no longer have access to this template.
templates-import-title = Import

# Missing keys restored from the UI fallbacks (#i18n gate)
campaigns-delete-list-title = Delete list?
collab-undo-worksheet = Worksheet { $index }
collab-undo-cell = that cell
collab-undo-element = element
collab-undo-slide = Slide { $index }
collab-undo-present = present
collab-undo-deleted = deleted
collab-undo-element-change = Element change
sheet-open-failed-kept = The previous workbook is still open and was not changed. Retry to open the requested file.

# Worksheet rename and cell-note dialogs (#3794)
sheet-tab-rename-title = Rename worksheet
sheet-tab-rename-action = Rename
sheet-tab-rename-empty = Enter a worksheet name.
sheet-tab-rename-duplicate = A worksheet with that name already exists.
sheet-tab-rename-error = The worksheet could not be renamed. Try again.
sheet-tab-rename-offline = You are offline. The worksheet was not renamed.
sheet-note-add = Add note
sheet-note-edit = Edit note
sheet-note-clear = Clear note
sheet-note-clear-error = The note could not be cleared. Try again.
sheet-note-comment = Note
sheet-note-empty = No note on this cell.
sheet-note-error = The note could not be saved. Try again.
sheet-note-offline = You are offline. The note was not saved.
sheet-note-prompt = Note text
sheet-note-save = Save note
sheet-note-dialog-title = Note on { $ref }
docs-ai-prompt-required = Write an instruction before asking the AI.
sheet-cell-update-failed = Could not update {cell}. The previous value was kept.
sheet-cell-update-queued = {cell} was not saved yet — the change is queued for the next connection.
sheet-cell-update-stale = Could not update {cell}. The workbook changed first, so the previous value was kept.

# #3745 — inclusive task duration and the computed schedule values
project-days-value = { $days }d
project-analysis-title = Schedule analysis
project-analysis-late-start = Late start
project-analysis-late-finish = Late finish
project-analysis-total-float = Total float
project-analysis-free-float = Free float
project-analysis-elapsed-span = Elapsed span
open-chat = Open Chat
preview-recent-title = Recent previews
entity-chat-suggestions-loading = Preparing suggestions…
entity-chat-suggestions-unavailable = Suggestions unavailable — use Open Chat or write your own question.
entity-chat-suggestions-ready = Suggestions
mail-inline-completion = Suggest next words
entity-chat-contextual-title = Ask about {app}
entity-chat-open-conversation = Open Chat
entity-chat-context-label = Context used for this question
entity-chat-suggestions = Suggestions
mail-inline-insert = Insert suggestion
vision-copied = Copied to clipboard
vision-copy-all = Copy all
vision-copy-empty = Select some text first
vision-copy-failed = Could not copy text
vision-copy-selection = Copy selection
vision-mode-unavailable = This mode is not available yet; use Read text.
vision-recognized-text = Recognized text
vision-revert-text = Revert
vision-text-reverted = Text reverted

vision-word-review-heading = Review uncertain words
vision-word-review-threshold = Review words below {percent}% confidence
vision-word-review-threshold-explanation = Only words the engine scored below this threshold are queued. A missing score is never treated as zero.
vision-word-review-remaining = {count} to review
vision-word-review-done = No uncertain words left in this run.
vision-word-review-current = Current text
vision-word-review-original = Original text
vision-word-review-position = Word {position} of {total}
vision-word-review-confidence = Engine score: {percent}%
vision-word-review-location = Source area: left {left}%, top {top}%, width {width}%, height {height}%
vision-word-review-no-region = No source area was recorded for this word.
vision-word-review-next = Next uncertain word
vision-word-review-keep = Keep original
vision-word-review-correct = Correct
vision-word-review-undo = Undo
vision-word-review-redo = Redo
vision-word-review-unscored-heading = Words without a score
vision-word-review-unscored-hint = These words have no engine score, so they are not ranked. Select one and check it against the source.
vision-word-review-no-score = No score
vision-word-review-trail-heading = Correction trail
vision-word-review-trail-count = {count} corrected
vision-word-review-select = Review this word
video-image-to-video-check-status = Check status
video-image-to-video-job-restored = A previous clip is still available. Use Check status to read it.
video-image-to-video-new-clip = Create another clip
video-image-to-video-status-error = Could not check this clip yet. Try again.
vibe-git-no-files-selected = Select at least one file before committing.
plugins-find-placeholder = Name or command
plugins-find-label = Find a plugin or command
plugins-find-empty = No installed plugin or command matches this search.
o365-empty-folder-title = Folder is empty
editor-save-verify-failed = Could not verify the latest file version. No changes were written.
editor-save-ahead = Saved. Newer edits remain unsaved.
editor-save-project-changed = The active project changed during save. Your draft is kept.
editor-save-buffer-invalid = This file is no longer open for saving. Your draft is kept.
vibe-deploy-start-failed = Deploy start failed for
vibe-deploy-error = Deploy error for
vibe-db-no-table = no table selected
video-image-to-video-history-no-match = No completed clip matches this search.
video-image-to-video-history-search = Find a completed clip
video-image-to-video-history-search-placeholder = Search template or prompt
video-image-to-video-history-unknown = Motion clip
video-image-to-video-selection-expired = The previous template is no longer available. Choose a new template.
video-image-to-video-history-empty = No clips have been generated yet.
video-image-to-video-history-error = Could not load recent clips. Try again.
video-image-to-video-history-failed = This clip is unavailable.
video-image-to-video-history-loading = Loading recent clips…

# #3799 — Sheet task dialogs: rename worksheet and cell note.
sheet-tab-rename-description = Rename “{ $name }” in “{ $sheet }”. Its cells, notes and formatting stay.
sheet-tab-rename-field = Worksheet name
sheet-tab-rename-hint = Up to 31 characters. Names must be unique in this spreadsheet.
sheet-tab-rename-too-long = Use 31 characters or fewer.
sheet-tab-rename-duplicate-name = A worksheet named “{ $name }” already exists.
sheet-note-description = The note is attached to { $ref } and is visible to everyone who can open this spreadsheet.
sheet-note-field = Note
sheet-note-hint = Keep it short. Use Clear note from the cell menu to remove it.
sheet-note-required = Enter a note, or use Clear note to remove it.

# #4109 — HR review progress: participant roster, private drafts and agreed follow-ups.

hr-review-progress-title = Review progress
hr-review-progress-hint = Open a person to read the dated evidence, add your input and agree on follow-ups.
hr-review-roster-title = Review roster
hr-review-loading = Loading reviews…
hr-review-load-error = Reviews could not be loaded.
hr-review-retry = Try again
hr-review-count = {done} of {total} reviews complete
hr-review-empty-cycle = No active review cycle. Start a cycle to open the review roster.
hr-review-empty-roster = No employees are enrolled in this cycle yet.
hr-review-stage-self = Self-assessment
hr-review-stage-manager = Manager review
hr-review-stage-revision = Revision requested
hr-review-stage-completed = Completed
hr-review-pending-you = Pending your input
hr-review-employee-id = Employee ID
hr-review-reviewer = Reviewer
hr-review-reviewer-change = Change reviewer
hr-review-private-restricted = Private notes are visible only to the employee and the assigned reviewer.
hr-review-dated-evidence = Dated evidence
hr-review-evidence-empty = No evidence recorded yet.
hr-review-employee-input = Employee input
hr-review-employee-input-hint = This draft stays private until you share it.
hr-review-manager-feedback = Manager feedback
hr-review-manager-feedback-hint = Share feedback to let the employee read it.
hr-review-private-draft = Private draft
hr-review-shared = Shared
hr-review-not-shared = Not shared yet
hr-review-share = Share with the reviewer
hr-review-share-feedback = Share feedback with the employee
hr-review-save-draft = Save draft
hr-review-save-feedback = Save feedback
hr-review-acknowledge = Acknowledge receipt
hr-review-agree = Agree
hr-review-disagree = Disagree
hr-review-agreement-separate = Acknowledging receipt does not mean you agree.
hr-review-acknowledged = Receipt acknowledged on {date}
hr-review-followups = Agreed follow-up goals
hr-review-followup-title = Follow-up goal
hr-review-followup-owner = Owner
hr-review-followup-due = Due date
hr-review-followup-add = Add follow-up
hr-review-followup-empty = No agreed follow-ups yet.
hr-review-followup-required = A follow-up needs a goal, an owner and a due date.
hr-review-followup-open = Open
hr-review-followup-done = Done
hr-review-followup-reopen = Reopen
hr-review-followup-owned-by = Owner: {owner}
hr-review-followup-due-on = Due: {date}
hr-review-request-revision = Request revision
hr-review-finalize = Finalize review
hr-review-stale = This review changed elsewhere. Your text is kept.
hr-review-interrupted = Save interrupted — your text is still here.
hr-review-resume = Resume save
hr-review-actions-error = The review action could not be saved.

# CI i18n remediation
editor-background-conflict = This file has a pending version conflict
editor-recovery-title = RECOVERY
editor-compare-more = Show more
editor-compare-no-changes = No changes
editor-compare-page = Page
editor-conflict-postponed = Conflict postponed
editor-conflict-recheck = Recheck conflict
editor-draft-available = Draft available
editor-draft-base-revision = Base revision
editor-draft-discard = Discard draft
editor-draft-restore = Restore draft
editor-draft-restored = Draft restored
editor-draft-server-changed = The server file changed
editor-draft-unavailable = Draft unavailable

project-load-conflict = { $resource } on { $date }: capacity { $capacity }, allocated { $allocated }, excess { $excess }. Contributing tasks: { $tasks }.
project-load-incomplete = Resource load is incomplete. Decisions that require complete data are disabled.
project-load-last-good = Last complete view: { $date }
project-import-unsaved = The import was not durably saved. The current plan is unchanged.
project-import-revision-title = Schedule import
project-import-compare-help = Choose whether to create a new project or compare this file with the current project by plan lineage and source UID.
project-import-as-new = Import as new
project-import-compare = Compare with current project
project-import-preview-loading = Comparing schedule…
project-import-preview-failed = Could not compare the schedule: {error}
project-import-preview-new-title = Preview new project
project-import-preview-dates = Project dates: {start} – {finish}
project-import-preview-counts = {tasks} tasks · {resources} resources · {assignments} assignments · {calendars} calendars
project-import-preview-create = Create project
project-import-preview-hierarchy-detail = Parent UID {parent} · outline {level}
project-import-preview-milestone-detail = Milestone
project-import-preview-unsupported = Unsupported fields
project-import-lineage-verified = Source plan lineage verified
project-import-lineage-uncertain = Source plan lineage could not be verified
project-import-lineage-mismatch = Different source plan — import as new
project-import-changes-summary = Added {added} · moved {moved} · changed {changed} · deleted {deleted} · conflicting {conflicting}
project-import-already-applied = This revision is already applied; applying again will not create another revision.
project-import-duplicate-uids = Duplicate source UIDs
project-import-unresolved-references = Unresolved references
project-import-entity = Entity
project-import-source-uid = Source UID
project-import-row = Row
project-import-details = Details
project-import-change-added = Added
project-import-change-moved = Moved
project-import-change-changed = Changed
project-import-change-deleted = Deleted
project-import-change-conflicting = Conflicting
project-import-change-unchanged = Unchanged
project-import-pending-decisions = Decisions required
project-import-choose-decision = Choose a decision…
project-import-apply-revision = Apply revision
project-import-decision-required = Choose a decision for every conflicting or unresolved row before applying.
project-import-applied = Revision {revision} applied as one durable change.
project-import-decision-accept-uncertain-lineage = Compare by source UID anyway
project-import-decision-import-as-new = Import as a new project
project-import-decision-skip-duplicates = Skip later duplicate UIDs
project-import-decision-keep-local = Keep local actuals
project-import-decision-use-incoming = Use incoming actuals
project-import-decision-remove = Remove approved work
project-import-decision-keep = Keep approved work

# #4278 / #4279 / #4281 — baselines, actuals, earned value and engineering views
project-view-variance = Variance
project-view-earned-value = Earned Value
project-command-bar = Project commands
project-presets-label = Engineering view
project-preset-entry = Entry
project-preset-tracking = Tracking Gantt
project-preset-variance = Variance
project-preset-resource-usage = Resource Usage
project-reset-default = Reset to default
project-task-commands = Task commands
project-cmd-insert = Insert
project-cmd-indent = Indent
project-cmd-outdent = Outdent
project-cmd-link = Link
project-cmd-unlink = Unlink
project-cmd-undo = Undo
project-cmd-redo = Redo
project-tracking-toolbar = Baseline and actuals
project-status-date = Status date
project-baseline-slot = Baseline slot
project-save-baseline = Save approved baseline
project-reschedule-remaining = Move remaining work
project-handover-report = Handover report
project-import-csv = Open
project-col-id = ID
project-col-indicators = Indicators
project-col-mode = Task mode
project-col-wbs = WBS
project-col-start = Start
project-col-finish = Finish
project-col-predecessors = Predecessors
project-col-resources = Resource names
project-select-to-view-variance = Select a project with an approved baseline to view variance
project-select-to-view-earned-value = Select a project to view earned value
project-task-mode-manual = Manual
project-task-mode-auto = Auto scheduled
project-expand-summary = Expand summary
project-collapse-summary = Collapse summary
project-physical-short = phys
project-work-short = work
project-indicator-milestone = Milestone
project-indicator-baseline = Baselined
project-indicator-actual = Actuals recorded
project-indicator-error = Cell error
project-predecessor-parse-error = Use expressions like 7FS+2d or 12SS-4h.
project-predecessor-row-missing = Predecessor row { $id } does not exist.
project-predecessor-duplicate = Predecessor { $id } is listed more than once.
project-predecessor-cycle = That dependency creates a cycle.
project-predecessor-self = A task cannot depend on itself.
project-impact-preview = Preview: finish { $before } → { $after }; { $changed } critical milestone(s) changed.
project-impact-span = Span { $before }d → { $after }d.
project-impact-saved = Saved — { $finish }.
project-duration-invalid = Duration must be a whole number of working days.
project-progress-invalid = Progress must be between 0 and 100.
project-date-invalid = Enter a date as YYYY-MM-DD.
project-date-order = Finish cannot be before start.
project-task-update-failed = Could not save the task change.
project-tasks-label = tasks
project-new-task-name = New task
project-task-inserted = Task inserted.
project-indent-first = The first row cannot be indented.
project-indent-done = Task indented.
project-outdent-done = Task outdented.
project-link-needs-predecessor = Select a task with a previous row to link.
project-undo-failed = Could not undo the change.
project-undo-done = Undo applied as one operation.
project-undo-empty = Nothing to undo.
project-redo-empty = Nothing to redo.
project-baseline-empty = empty
project-baseline-bar-label = Baseline { $slot } r{ $revision }: { $start } → { $end }
project-gantt-bar-aria = { $name }, { $start } to { $finish }, { $percent }% complete
project-status-line-label = Status date { $date }
project-loading-variance = Loading variance…
project-variance-unavailable = Approve a baseline before comparing variance.
project-tracking-variance-title = Tracking variance
project-baseline-summary = Approved baseline { $slot } ({ $name }) revision { $revision } · approved by { $approver } · status date { $status }
project-original-task-count = Original task count (baseline): { $count }
project-current-task-count = Current task count: { $count }
project-total-finish-variance = Finish variance
project-total-work-variance = Work variance
project-total-cost-variance = Cost variance
project-working-days = working days
project-overdue-milestones = Overdue milestones
project-baseline-start = Baseline start
project-baseline-finish = Baseline finish
project-working-day-delta = Working-day delta
project-work-delta = Work delta
project-cost-delta = Cost delta
project-accountable-owner = Accountable owner
project-variance-reason = Approval reason: { $reason }
project-metric-undefined = Undefined
project-evc-chart-label = Cumulative planned and actual cost by reporting period ({ $currency })
project-evc-legend = Planned value / earned value / actual cost
project-evc-revision = Project revision { $revision } · Reporting date { $date }
project-evc-measures-label = Performance measures for Goals
project-evc-goal-key-result = Goal key result ID
project-evc-export-snapshot = Export snapshot
project-evc-exporting = Exporting reporting snapshot…
project-evc-exported = Reporting snapshot exported.
project-evc-export-failed = Could not export the reporting snapshot: { $error }
project-evc-publish-goals = Publish selected to Goals
project-evc-publishing = Publishing selected measures…
project-evc-published = Published { $count } measure(s) at project revision { $revision }, reporting date { $date }.
project-evc-publish-failed = Could not publish measures.
project-evc-select-measure = Select at least one performance measure.
project-evc-published-title = Published measures
project-evc-no-publications = No measures have been published to Goals yet.
project-evc-missing-inputs = Missing inputs
project-evc-work-intervals = Work intervals
project-evc-published-measure = Measure
project-evc-published-value = Value
project-evc-published-unit = Unit
project-evc-published-revision = Project revision
project-evc-published-date = Reporting date
project-evc-published-baseline = Baseline revision
project-loading-earned-value = Loading earned value…
project-earned-value-unavailable = Earned value is unavailable for this project.
project-earned-value-title = Earned value report
project-evc-source = Status date { $status } · Approved baseline { $slot } r{ $revision } · Currency { $currency } · Method { $method }
project-evc-missing-baseline = No approved baseline is available; planned value and baseline-based figures are incomplete.
project-evc-bac = Budget at completion
project-evc-pv = Planned value
project-evc-ev = Earned value
project-evc-ac = Actual cost
project-evc-sv = Schedule variance (cost units)
project-evc-cv = Cost variance
project-evc-spi = Schedule performance index
project-evc-cpi = Cost performance index
project-evc-eac = Estimate at completion (constant CPI)
project-evc-etc = Estimate to complete
project-evc-vac = Variance at completion
project-calendar-delay = Calendar delay
project-source-completeness = Source completeness
project-report-warnings = Warnings
project-report-no-warnings = No warnings.
project-evc-packages-title = WBS packages (aggregate amounts)
project-package = Package
project-evc-detail-title = Task, resource and accrual drill-down
project-actual-work = Actual work
project-fixed-cost-accrual = Fixed cost accrual
project-resources-and-rates = Resources / rates
project-save-baseline-title = Save approved baseline: { $slot }
project-save-baseline-hint = Capturing a baseline records a dated, approved revision. Rescheduling later will not overwrite it.
project-baseline-author = Author
project-baseline-reason = Reason
project-baseline-approver = Approved by
project-save-baseline-confirm = Approve and save baseline
project-baseline-fields-required = Enter a reason and an approver to save the baseline.
project-baseline-saving = Saving approved baseline…
project-baseline-save-failed = Could not save the baseline.
project-baseline-saved = Baseline { $slot } revision { $revision } saved.
project-reschedule-title = Move remaining work
project-reschedule-hint = Incomplete work moves to the target working day. Actual work and approved baselines are preserved.
project-move-remaining-to = Move remaining work to
project-reschedule-confirm = Move remaining work
project-status-date-required = Set a status date first.
project-reschedule-saving = Moving remaining work…
project-reschedule-failed = Could not move remaining work.
project-reschedule-done = Moved remaining work on { $count } task(s).
project-handover-exported = Handover report exported for { $slot }.
project-handover-failed = Could not export the handover report: { $error }
project-reset-default-done = Default Entry split view restored.
project-status-date-failed = Could not set the status date.
project-status-date-saved = Status date set to { $date }.
project-edit-conflict = The project changed elsewhere. Your draft is kept; reload before saving.
project-edit-conflict-revisions = Expected revision { $expected }, current revision { $current }.
project-predecessor-conflict = The dependency conflicts with a task constraint or deadline.
project-row-label = Row { $row }
project-redo-done = Redo applied.
project-paste-done = Pasted { $rows } row(s).
project-zoom-day = Day
project-gantt-week-label = Wk { $date }
project-gantt-quarter-label = Q{ $quarter } { $year }
project-gantt-keyboard-hint = Alt+Left/Right moves the bar; Enter selects the task.

# #4287 — plain-language Project planning intake
project-intake-open = Build schedule with AI
project-intake-short = AI
project-intake-title = Build schedule with AI
project-intake-hint = Describe the project in plain language. The planner creates an editable draft; nothing is committed to Project, assignments or notifications until you publish it.
project-intake-suggestions-label = Example prompts
project-intake-example-schedule = Create a schedule
project-intake-example-schedule-prompt = Build a development schedule for a commercial aircraft with 200 engineers in 36 months.
project-intake-example-allocate = Allocate a team
project-intake-example-allocate-prompt = Allocate the team by role and show who is overloaded.
project-intake-example-delay = Explain a delay
project-intake-example-delay-prompt = Explain the project delay and what is blocking the deadline.
project-intake-example-compare = Compare a revised deadline
project-intake-example-compare-prompt = Compare the revised deadline with the current forecast and show the gap.
project-intake-brief-label = Project brief
project-intake-brief-placeholder = Example: Build a development schedule for a commercial aircraft with 200 engineers in 36 months.
project-intake-submit = Create draft
project-intake-manual = Continue manually with this brief
project-intake-drafts = Drafts
project-intake-resume = Resume
project-intake-no-drafts = No planning drafts yet.
project-intake-nothing-committed = Intake creates no Project rows, assignments or notifications.
project-intake-constraints = Known constraints
project-intake-name = Draft name
project-intake-start-date = Start date
project-intake-target-finish = Finish date
project-intake-horizon = Horizon (months)
project-intake-headcount = Headcount ceiling
project-intake-budget = Budget
project-intake-currency = Currency
project-intake-calendar = Site calendar
project-intake-calendar-none = Standard calendar
project-intake-calendar-site = Site calendar
project-intake-save-constraints = Save constraints
project-intake-roster = Roster
project-intake-roster-count = { $count } member(s) in roster snapshot
project-intake-roster-missing = No roster supplied: plan by role; named assignments are unavailable.
project-intake-missing-title = What the planner still needs to verify
project-intake-no-missing = No outcome-changing gaps.
project-intake-assumptions = Assumptions and limits
project-intake-tasks = Draft tasks
project-intake-followup = Follow-up or change
project-intake-followup-placeholder = Add a constraint or refine the draft without committing it.
project-intake-send = Update draft
project-intake-cancel = Cancel draft
project-intake-question-label = Ask without changing the plan
project-intake-question-placeholder = Who is overloaded?
project-intake-ask = Ask
project-intake-status = Draft status
project-intake-cancelled = Draft cancelled. Nothing was committed to Project.
project-intake-loading = Loading draft…
project-intake-saving = Updating draft…
project-intake-asking = Checking the draft…
project-intake-error = Could not update the planning draft.
project-intake-unavailable = Planning is unavailable. Your brief is kept; continue manually.
project-intake-disabled = Automation is disabled. Your brief is kept; continue manually.
project-intake-viewer = Viewer permissions are read-only. Your brief is kept; continue manually.
project-intake-conflict = The project or draft changed. Reload the draft and try again.
project-intake-question-readonly = Read-only answer; the plan was not changed.
project-intake-suggest-schedule = Build a schedule with AI
project-intake-suggest-allocate = Allocate a team
project-intake-suggest-delay = Explain a delay
project-intake-suggest-deadline = Compare a revised deadline
project-intake-suggest-overloaded = Who is overloaded?
project-intake-suggest-missing = Show what is missing before publishing

# #4278 — actuals entry, baseline revision comparison and export loss decision
project-record-actuals = Record actuals
project-actuals-title = Record actuals: { $task }
project-actuals-hint = Enter actual progress, remaining work and time-phased actual hours. Inconsistent values are flagged before anything is saved.
project-actuals-task = Task
project-actuals-status-date = Status date
project-actuals-start = Actual start
project-actuals-finish = Actual finish
project-actuals-remaining-duration = Remaining duration (days)
project-actuals-remaining-work = Remaining work (hours)
project-actuals-physical = Physical percent complete
project-actuals-percent-work = Percent work complete
project-actuals-percent-complete = Percent complete
project-actuals-work = Time-phased actual work (one per line: YYYY-MM-DD=hours)
project-actuals-work-placeholder = 2026-03-02=8
project-actuals-work-invalid = Actual work line { $line } must be formatted as YYYY-MM-DD=hours.
project-actuals-number-invalid = { $field } must be a number.
project-actuals-select-task = Select a project with a task first.
project-actuals-saving = Saving actuals…
project-actuals-saved = Actuals saved for { $task }.
project-actuals-failed = Could not save actuals.
project-actuals-confirm = Save actuals
project-baseline-compare-title = Baseline revision comparison
project-baseline-compare-summary = Previous r{ $previous } ({ $previousApprover }) → latest r{ $latest } ({ $latestApprover })
project-baseline-compare-changed = { $count } task(s) changed between revisions
project-baseline-compare-none = No task values changed between the two revisions.
project-baseline-compare-work = Work
project-baseline-compare-cost = Cost
project-export-csv-loss = This format cannot carry approved baselines or tracking fields. Affected rows: { $rows }
project-export-csv-ack = Export reduced CSV anyway
project-total-baseline-work = Baseline work
project-total-forecast-work = Forecast work

# #4276 — task scheduling, constraints and Task Inspector
project-schedule-direction = Schedule direction
project-schedule-direction-forward = From project start
project-schedule-direction-backward = From project finish
project-schedule-direction-failed = Could not change the scheduling direction: { $error }
project-task-inspector = Task Inspector
project-task-scheduling = Scheduling
project-task-constraint = Constraint
project-task-constraint-date = Constraint date
project-task-deadline = Deadline
project-task-scheduling-save = Save scheduling
project-task-scheduling-saving = Saving scheduling…
project-task-scheduling-saved = Scheduling saved.
project-task-scheduling-failed = Could not save scheduling: { $error }
project-schedule-rules-ack = I understand these scheduling rules
project-schedule-rules-confirm = Review and acknowledge the scheduling rules before applying this change.
project-constraint-asap = As soon as possible
project-constraint-alap = As late as possible
project-constraint-snet = Start no earlier than
project-constraint-snlt = Start no later than
project-constraint-fnet = Finish no earlier than
project-constraint-fnlt = Finish no later than
project-constraint-mso = Must start on
project-constraint-mfo = Must finish on
project-link-fs = Finish → Start
project-link-ss = Start → Start
project-link-ff = Finish → Finish
project-link-sf = Start → Finish
project-dependency-state-upcoming = Upcoming
project-dependency-state-satisfied = Satisfied
project-dependency-state-blocking = Blocking
project-conflict-cycle = Dependency cycle
project-conflict-constraint = Constraint conflict
project-conflict-start-no-later = Start exceeds latest start constraint
project-conflict-finish-no-later = Finish exceeds latest finish constraint
project-conflict-deadline = Deadline missed
project-conflict-negative-float = Negative float
project-conflict-constraint-date-missing = Constraint date missing
project-conflict-manual-constraint = Manual task ignores constraint
project-conflict-manual-link = Manual task ignores link
project-conflict-project-finish = Project finish conflict
project-conflict-generic = Schedule conflict
project-analysis-negative-float = Negative float
project-inspector-no-conflicts = No schedule conflicts.
project-inspector-none = No driving predecessor
project-inspector-delays = Delayed by this task
project-inspector-no-milestones = No downstream milestone.
project-inspector-driving-predecessor = Driving predecessor
project-inspector-restriction = Controlling restriction
project-inspector-calendar = Controlling calendar
project-inspector-remaining-float = Remaining float
project-inspector-dates = Scheduled start / finish
project-inspector-conflicts = Conflicts
project-inspector-dependencies = Dependency states
project-inspector-downstream-milestones = Downstream milestone impact
project-task-calendar-task = Task calendar { $uid }
project-task-calendar-project = Project calendar

project-accelerate-action = Simulate earlier delivery
project-accelerate-months = Months earlier
project-accelerate-title = Earlier delivery scenario
project-accelerate-select-project = Select a project to simulate earlier delivery.
project-accelerate-loading = Simulating earlier delivery…
project-accelerate-unavailable = Simulation unavailable: { $error }
project-accelerate-stale = The preview was discarded because the project changed.
project-accelerate-move-staff = { $task }: { $from } → { $to } ({ $hours }h)
project-accelerate-move-date = { $task }: { $from } → { $to }
project-accelerate-pin = Pin package
project-accelerate-pinned = Pinned: { $tasks }
project-accelerate-goal-line = { $title }: { $baseline } → { $projected }
project-accelerate-gap = Residual gap: { $days } working days (~{ $months } months)
project-accelerate-driving-path = Driving path
project-accelerate-bottleneck = Bottleneck
project-accelerate-peak-load = Peak load
project-accelerate-before = before
project-accelerate-cost-delta = Cost delta
project-accelerate-roster = Roster: { $count } existing people, no headcount increase
project-accelerate-moves = People moved / package changes
project-accelerate-risks = Residual risks
project-accelerate-assumptions = Evidence and assumptions
project-accelerate-goals = Linked Goals milestones
project-accelerate-compare = Compare in Tracking Gantt
project-accelerate-why = Why not earlier?
project-accelerate-approve = Approve selected revision
project-accelerate-reject-all = Reject all alternatives
project-accelerate-revision = Bound to revision { $revision }
project-accelerate-month-rule = Month-end rule: { $rule }
project-accelerate-original = Current finish
project-accelerate-requested = Requested finish
project-accelerate-feasible = Target feasible
project-accelerate-infeasible = Target infeasible
project-accelerate-baseline = Approved baseline
project-accelerate-earliest = Earliest legal finish: { $date }
project-accelerate-controlling = Controlling activities
project-accelerate-approve-required = Explicit approval is required before any change is saved.
project-accelerate-no-candidates = No legal alternative meets the requested date.
project-accelerate-compare-status = Showing { $candidate } against the unchanged plan in Tracking Gantt.
project-accelerate-no-gap = The requested date is already feasible within the existing roster.
project-accelerate-approve-confirm = Apply the selected alternative to the project? The original baseline and actuals are preserved.
project-accelerate-saving = Saving approved revision…
project-accelerate-approve-failed = Could not approve the selected alternative.
project-accelerate-approved = Approved and applied to revision { $revision }.
project-accelerate-rejected = All proposed alternatives rejected; the unchanged plan is kept.

# #4291 — generated Project plan review and exactly-once publication
project-planning-actions = Actions
project-planning-add-recipient = Add recipient
project-planning-approved-revision = Approving revision { $revision }
project-planning-approve-publish = Approve and publish
project-planning-assignments = Assignments
project-planning-assumptions = Assumptions
project-planning-before-after = Before { $beforeFinish } / { $beforeCost } → after { $afterFinish } / { $afterCost }
project-planning-binding = Bound to project { $project }, source revision { $source }, availability snapshot { $snapshot }
project-planning-booked = Booked (h)
project-planning-cancel = Cancel draft
project-planning-cancelled = Draft cancelled; nothing was published.
project-planning-capacity = Capacity (h)
project-planning-change-counts = +{ $added } added · -{ $removed } removed · ~{ $changed } changed
project-planning-change-summary = Change summary
project-planning-committed-ids = Committed tasks: { $tasks } · assignments: { $assignments } · resources: { $resources }
project-planning-committed-list = Committed IDs
project-planning-confirm-external = I have separate authorization to send external communications
project-planning-confirm-review = I reviewed the changed proposal and its conflicting rows.
project-planning-conflicts = The plan changed and needs review before publishing:
project-planning-cost-detail = Partial: { $unrated }h unrated, { $unstaffed }h unstaffed
project-planning-critical-path = Critical path
project-planning-dates = Dates
project-planning-dates-affected = Dates affected
project-planning-dates-value = { $start } → { $finish } (target { $target })
project-planning-downstream = Downstream actions
project-planning-draft-meta = Draft revision { $revision } · { $status }
project-planning-edit-failed = Could not update the row: { $error }
project-planning-edit-saved = Plan draft updated.
project-planning-effort = Effort range (h)
project-planning-empty = No generated plan drafts to review.
project-planning-empty-rows = No rows.
project-planning-estimate-cost = Estimated cost
project-planning-estimate-work = Estimated work
project-planning-existing-project = Existing project { $id }
project-planning-export = Export capabilities
project-planning-gantt = Gantt
project-planning-goal-id = Goal ID
project-planning-goal-link = Goal { $goal } (milestone { $milestone })
project-planning-goal-required = Enter a Goal ID for every selected milestone link.
project-planning-goals-links = Goals links
project-planning-goals-preview = Selected milestone links: { $count }. Publishing never accepts a gate, changes a KPI or replaces an approved target.
project-planning-hours = Hours
project-planning-load-failed = Could not load the plan draft.
project-planning-loading = Loading plan draft…
project-planning-locked = Locked
project-planning-milestones = Dated milestones
project-planning-missing = Missing evidence and invalid inputs
project-planning-mpp-label = Native MPP: { $state }
project-planning-new-project = New project
project-planning-no-assumptions = No assumptions recorded.
project-planning-no-overloads = No capacity overloads.
project-planning-notification-queued = Queued after publication.
project-planning-notifications = Optional notifications
project-planning-open = Review plan
project-planning-open-project = Open project
project-planning-overload = Overload (h)
project-planning-overloads = Overloads
project-planning-people = People
project-planning-picker-title = Generated plan drafts
project-planning-pinned = Pinned
project-planning-preview-only = Preview only; not queued.
project-planning-project = Project
project-planning-published = Published revision { $revision } to project { $project }.
project-planning-publish-failed = Could not publish the plan: { $error }
project-planning-publish-progress = Publishing plan…
project-planning-recipient-email = Email
project-planning-recipient-message = Message
project-planning-recipient-name = Name
project-planning-recipient-preview = Preview recipients and content
project-planning-reconciliation = Reconciliation: { $state }
project-planning-remaining = Remaining (h)
project-planning-rerun-done = Selected packages rerun.
project-planning-rerun-failed = Could not rerun packages: { $error }
project-planning-rerun-hint = Selected packages rerun; pinned decisions stay locked.
project-planning-rerun-selected = Rerun selected packages
project-planning-resource = Resource
project-planning-resource-usage = Resource Usage
project-planning-retry-done = Downstream work retried without recreating the project.
project-planning-retry-downstream = Retry failed downstream work
project-planning-role = Role
project-planning-row-error = Row { $row }: { $message }
project-planning-scope = Scope
project-planning-select-goal = Link milestone { $name } to Goal
project-planning-shortfall = Shortfall: { $days } working day(s)
project-planning-supported = supported
project-planning-title = Plan review
project-planning-unfilled = Unfilled roles
project-planning-units = Units
project-planning-unsupported = unsupported
project-planning-week = Week
project-planning-xml-label = Project XML (.xml): { $state }
project-link-filtered = That task or milestone is hidden by the current filters.
project-link-archived = That task or milestone is archived.
project-link-removed = That task or milestone is no longer in this project.
project-link-inaccessible = You cannot open that task or milestone.

# #4442 — public vacancy publication, application form and sitemap.

## HR publication controls
hr-vacancy-public-page = Public page
hr-vacancy-publish = Publish public page
hr-vacancy-update-public = Update public page
hr-vacancy-withdraw-public = Withdraw public page
hr-vacancy-publish-title = Publish public vacancy
hr-vacancy-edit-public-title = Edit public vacancy
hr-vacancy-public-state = Public page
hr-vacancy-public-published = Published public page
hr-vacancy-public-closed = Withdrawn from the public site
hr-vacancy-public-internal = Internal only — no public page
hr-vacancy-public-create-hint = Publish this vacancy only when you are ready to show it on the public careers page.
hr-vacancy-public-url = Public URL
hr-vacancy-public-open = Open public page
hr-vacancy-public-saved = Public page saved.
hr-vacancy-public-save-failed = Could not save the public page.
hr-vacancy-public-withdrawn = Public page withdrawn. New applications are closed.
hr-vacancy-public-withdraw-failed = Could not withdraw the public page.
hr-vacancy-public-withdraw-confirm = Withdraw this public page? New applications will stop immediately.
hr-vacancy-employer-label = Employer
hr-vacancy-description-label = Description
hr-vacancy-duties-label = Duties
hr-vacancy-location-label = Location
hr-vacancy-work-mode-label = Work arrangement
hr-vacancy-work-mode-onsite = On-site
hr-vacancy-work-mode-hybrid = Hybrid
hr-vacancy-work-mode-remote = Remote
hr-vacancy-employment-type-label = Employment type
hr-vacancy-employment-temporary = Temporary
hr-vacancy-language-label = Public page language
hr-vacancy-deadline-label = Application deadline
hr-vacancy-deadline-hint = Optional. Applications stop after this date.
hr-vacancy-employer-required = Enter the employer name.
hr-vacancy-description-required = Enter a description.
hr-vacancy-duties-required = Enter the duties.
hr-vacancy-location-required = Enter a location or choose remote.
hr-vacancy-publish-note = Publishing creates a public page. Internal HR notes stay private.
hr-vacancy-internal-note-public = Saved as an internal vacancy. No public page is created until you explicitly publish it.
hr-vacancy-applications-title = Applications
hr-vacancy-applications-count = { $count } applications
hr-vacancy-applications-empty = No applications received yet.
hr-vacancy-applications-restricted = Applications require HR administrator access.
hr-vacancy-applications-load-failed = Applications could not be loaded.
hr-vacancy-applications-derived-note = Counts come from applications stored for this vacancy. Screening, interview and hired stages are not stored.
hr-vacancy-applications-col-name = Candidate
hr-vacancy-applications-col-email = Email
hr-vacancy-applications-col-date = Received

## Public careers pages
hr-careers-open-positions = Open positions
hr-careers-list-description = Open positions available at this organization.
hr-careers-list-empty-note = There are no published vacancies for this organization.
hr-careers-no-openings = No open positions right now.
hr-careers-back = All open positions
hr-careers-employer = Employer
hr-careers-department = Department
hr-careers-location = Location
hr-careers-location-remote = Remote
hr-careers-work-mode = Work arrangement
hr-careers-work-mode-onsite = On-site
hr-careers-work-mode-hybrid = Hybrid
hr-careers-work-mode-remote = Remote
hr-careers-employment-type = Employment type
hr-careers-employment-full-time = Full time
hr-careers-employment-part-time = Part time
hr-careers-employment-contractor = Contractor
hr-careers-employment-intern = Intern
hr-careers-employment-temporary = Temporary
hr-careers-posted = Posted
hr-careers-deadline = Apply by
hr-careers-about = About the role
hr-careers-duties = Duties
hr-careers-apply-title = Apply for this role
hr-careers-contact-hint = We use your contact details only to review and respond to this application.
hr-careers-privacy = Your name, email, phone and message are stored for this vacancy only and are visible only to authorized HR reviewers.
hr-careers-label-name = Full name
hr-careers-label-email = Email
hr-careers-label-phone-optional = Phone (optional)
hr-careers-label-message-optional = Cover letter (optional)
hr-careers-form-errors = Please correct the highlighted fields.
hr-careers-submit = Submit application
hr-careers-confirmation = Thank you — your application was received.
hr-careers-confirmation-note = You can close this page. We will contact you using the details you provided.
hr-careers-closed-title = Vacancy closed
hr-careers-closed-message = This vacancy is no longer accepting applications.
hr-careers-not-found-title = Vacancy not found
hr-careers-not-found-message = This vacancy does not exist or is not available.
hr-careers-rate-limited-title = Too many requests
hr-careers-rate-limited-message = Please wait a moment before submitting again.
hr-careers-unavailable-title = Temporarily unavailable
hr-careers-unavailable-message = The careers page could not be loaded right now.
hr-careers-error-name = Enter your full name.
hr-careers-error-email = Enter a valid email address.
hr-careers-error-phone = Enter a valid phone number.
hr-careers-error-message = The cover letter is too long.
hr-careers-error-long = This field is too long.

# Missing user-facing strings added for UI coverage
editor-shared-leave-recovery = Leave shared editing before restoring a local draft.
project-intake-summary = { $tasks } task(s), forecast finish { $finish }, revision { $revision }
slides-files-new = New presentation
slides-open-device = Open from device
slides-open-drive = Open from Drive
slides-open-recent = Recent
slides-files-actions = Presentation actions
slides-files-search-label = Search presentations
slides-files-search-placeholder = Search presentations
slides-files-empty-recent = No recent presentations.
slides-files-browse = Browse
slides-files-empty = No presentations yet. Create a new one or open a PowerPoint file from this device or Drive.
slides-files-permission = Sign in to see your presentations.
slides-files-unavailable = Presentations are unavailable right now. Check your connection and try again.
slides-files-read-failure = The presentation list could not be read. Try again.
slides-file-last-opened-unknown = unknown
slides-file-meta = Source: Drive · Last opened: {when} · Location: My Drive
slides-file-actions-menu = File actions
slides-files-search-empty = No presentations match your search.
slides-drive-loading = Loading files from Drive…
slides-drive-empty = No PowerPoint files in Drive.
slides-drive-file-meta = Drive · {location}
slides-zoom-reset = 100%
slides-filmstrip-save-order = Save order
campaigns-action-pause = Pause
campaigns-action-download-eml = Download EML
campaigns-eml-unavailable = No EML snapshot is stored for this campaign.
campaigns-action-resume = Resume
campaigns-action-stop = Stop
campaigns-add-recipients = Add recipients
campaigns-add-recipients-prompt = Add recipient e-mails separated by commas or new lines
campaigns-add-recipients-empty = Enter at least one e-mail address.
campaigns-recipients-added = Added {added} recipients; {skipped} duplicates skipped.
campaigns-add-recipients-failed = Could not add recipients: {message}
campaigns-add-recipients-invalid = These e-mail addresses are not valid: {list}
campaigns-control-failed = Could not update the campaign: {message}
campaigns-paused = Campaign paused.
campaigns-resumed = Campaign resumed.
campaigns-stopped = Campaign stopped.
campaigns-control-done = Campaign updated.
project-import-preview-source-kind = Source kind
project-import-preview-schedule-precision = Schedule precision
project-import-preview-save-status = Internal save status
project-import-preview-output-filename = Output filename
project-import-preview-affected-tasks = Expected affected tasks
project-import-preview-blocked = This revision cannot be applied
project-import-restore-action = Restore prior revision
project-import-restored = Prior revision restored as revision {revision}.
project-import-preview-stale = The preview is stale. Preview the revision again before applying.
project-import-approval-required = Preview the revision again to get a fresh approval before applying.
slides-ai-failed = Could not generate the slides. Try again.
slides-ai-generating = Generating slides…
slides-ai-prompt-required = Describe the presentation before continuing.
slides-input-destination = the slide presentation
slides-default-title = Untitled Presentation
slides-opened = Opened deck
slides-deck-not-found = Presentation not found
slides-open-file = The file
slides-open-permission = Sign in to open { $file }. Your current deck was not changed.
slides-open-too-large = { $file } is too large to import. Your current deck was not changed.
slides-open-drive-missing = { $file } was not found in Drive. Your current deck was not changed.
slides-open-offline = You appear to be offline. { $file } was not opened and your current deck was not changed — try again when connected.
slides-open-invalid = { $file } could not be opened. It may be damaged, password-protected or not a supported presentation file. Your current deck was not changed.
slides-open-temporary = { $file } could not be opened right now. Your current deck was not changed — try again.
slides-open-failed = { $file } could not be opened. Your current deck was not changed.
slides-open-unsupported = { $file } is not a supported presentation file. Choose a .pptx file.
slides-open-cancelled = Open cancelled — your current deck was kept.
slides-open-importing = Importing { $file }…
slides-opened-from-drive = Opened from Drive

# =============================================================================
# General Bots — en — Desktop shell, navigation, controls
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# =============================================================================
# General Bots - English UI Translations
# =============================================================================
# -----------------------------------------------------------------------------
# Navigation
# -----------------------------------------------------------------------------
nav-home = Home
nav-chat = Chat
nav-drive = Drive
nav-tasks = Tasks
nav-mail = Mail
nav-calendar = Calendar
nav-meet = Meet
nav-paper = Paper
nav-video = Video
nav-research = Research
nav-analytics = Analytics
nav-settings = Settings
nav-admin = Admin
nav-monitoring = Monitoring
nav-sources = Sources
nav-tools = Tools
nav-attendant = Attendant
nav-learn = Learn
nav-xrm = XRM
nav-billing = Billing
nav-products = Products
nav-tickets = Tickets
nav-docs = Docs
nav-sheet = Sheets
nav-slides = Slides
nav-social = Social
nav-all-apps = All Apps
nav-people = People
nav-editor = Editor
nav-dashboards = Dashboards
nav-security = Security
nav-designer = Designer
nav-project = Project
nav-canvas = Canvas
nav-goals = Goals
nav-player = Player
nav-workspace = Workspace

# -----------------------------------------------------------------------------
# Dashboard
# -----------------------------------------------------------------------------
dashboard-title = Dashboard
dashboard-welcome = Welcome back, { $name }!
dashboard-quick-actions = Quick Actions
dashboard-recent-activity = Recent Activity
dashboard-no-activity = No recent activity yet. Start exploring!
dashboard-analytics = Analytics

# -----------------------------------------------------------------------------
# Quick Actions
# -----------------------------------------------------------------------------
quick-start-chat = Start Chat
quick-upload-files = Upload Files
quick-new-task = New Task
quick-compose-email = Compose Email
quick-start-meeting = Start Meeting
quick-new-event = New Event

# -----------------------------------------------------------------------------
# Application Cards
# -----------------------------------------------------------------------------
app-chat-name = Chat
app-chat-desc = AI-powered conversations. Ask questions, get help, and automate tasks.
app-drive-name = Drive
app-drive-desc = Cloud storage for all your files. Upload, organize, and share.
app-tasks-name = Tasks
app-tasks-desc = Stay organized with to-do lists, priorities, and due dates.
app-mail-name = Mail
app-mail-desc = Email client with AI-assisted writing and smart organization.
app-calendar-name = Calendar
app-calendar-desc = Schedule meetings, events, and manage your time effectively.
app-meet-name = Meet
app-meet-desc = Video conferencing with screen sharing and live transcription.
app-docs-aliases = Docs, Doc, Documents, Document editor
app-paper-name = Paper
app-paper-aliases = Paper, Notes, Writing, Draft
app-paper-desc = Write documents with AI assistance. Notes, reports, and more.
app-research-name = Research
app-research-desc = AI-powered search and discovery across all your sources.
app-analytics-name = Analytics
app-analytics-desc = Dashboards and reports to track usage and insights.

# -----------------------------------------------------------------------------
# Suite Header
# -----------------------------------------------------------------------------
suite-title = General Bots Suite
suite-tagline = Your AI-powered productivity workspace. Chat, collaborate, and create.
suite-new-intent = New Intent

# -----------------------------------------------------------------------------
# AI Panel
# -----------------------------------------------------------------------------
ai-developer = AI Developer
ai-developing = Developing: { $project }
ai-quick-actions = Quick Actions
ai-add-field = Add field
ai-change-color = Change color
ai-add-validation = Add validation
ai-export-data = Export data
ai-placeholder = Type your modifications...
ai-thinking = AI is thinking...
ai-status-online = Online
ai-status-offline = Offline

# -----------------------------------------------------------------------------
# Search
# -----------------------------------------------------------------------------
search-placeholder = Search...
search-no-results = No results found
search-results = { $count ->
    [one] { $count } result
   *[other] { $count } results
}
search-in-progress = Searching...
search-advanced = Advanced Search
search-filters = Filters
search-clear-filters = Clear Filters

# -----------------------------------------------------------------------------
# Pagination
# -----------------------------------------------------------------------------
# -----------------------------------------------------------------------------
# Tables
# -----------------------------------------------------------------------------
table-no-data = No data available
table-loading = Loading data...
table-actions = Actions
table-select-all = Select All
table-deselect-all = Deselect All
table-export = Export
table-import = Import

# -----------------------------------------------------------------------------
# Forms
# -----------------------------------------------------------------------------
form-required = Required
form-optional = Optional
form-submit = Submit
form-reset = Reset
form-clear = Clear
form-uploading = Uploading...
form-processing = Processing...

# -----------------------------------------------------------------------------
# Modals / Dialogs
# -----------------------------------------------------------------------------
modal-confirm-title = Confirm Action
modal-confirm-message = Are you sure you want to proceed?
modal-delete-title = Delete Confirmation
modal-delete-message = This action cannot be undone. Are you sure?

# -----------------------------------------------------------------------------
# Tooltips
# -----------------------------------------------------------------------------
tooltip-copy = Copy to clipboard
tooltip-copied = Copied!
tooltip-expand = Expand
tooltip-collapse = Collapse
tooltip-refresh = Refresh
tooltip-download = Download
tooltip-upload = Upload
tooltip-print = Print
tooltip-fullscreen = Fullscreen
tooltip-exit-fullscreen = Exit Fullscreen

# -----------------------------------------------------------------------------
# Common Labels (additional)
# -----------------------------------------------------------------------------
label-username = Username
label-email = Email
label-display-name = Display Name
label-password = Password
label-role = Role
label-group-name = Group Name
label-hostname = Hostname
label-record-type = Record Type
label-target = Target
label-your-name = Your Name

# -----------------------------------------------------------------------------
# Actions (additional)
# -----------------------------------------------------------------------------
action-register = Register

# -----------------------------------------------------------------------------
# Notifications
# -----------------------------------------------------------------------------
notifications-title = Notifications
notifications-clear = Clear all
notifications-empty = No notifications
notifications-clear-read = Clear read
notifications-clear-item = Clear
notifications-state-delivered = New
notifications-state-seen = Seen
notifications-state-acted = Done
notifications-mark-unread = Mark as unread

# #1853 — desktop chrome, launchers and notification settings.
window-ready = Ready
window-loading = Loading app…
window-minimize = Minimize
window-maximize = Maximize
window-fullscreen = Fullscreen
window-exit-fullscreen = Exit fullscreen
window-close = Close
app-loading = Application loading…
start-menu-search-placeholder = Type to find an app…
start-menu-recent = Recent
start-menu-no-apps = No apps found
start-menu-user = User
category-ai = AI
category-business = Business
category-office = Office
category-dev = Developer
category-system = System
category-tools = Tools
sidebar-apps = Apps
sidebar-apps-toggle = Show/hide apps
sidebar-apps-toggle-aria = Toggle apps panel
sidebar-apps-filter = Filter apps…
sidebar-apps-filter-aria = Filter apps
sidebar-preview = Preview mode
sidebar-preview-hint = Show the applications that are still in preview
sidebar-preview-toggle = Toggle preview mode
sidebar-app-preview-title = {app} (preview)
sidebar-apps-count = {count} apps
sidebar-apps-count-preview = {count} (+ {preview} preview)
spotlight-placeholder = Search apps, files… or type a goal for the Concierge
spotlight-hint = ↑↓ navigate · Enter run · Ctrl+Space or Esc close
spotlight-empty = No results
spotlight-goal = Plan goal in Chat: “{goal}”
spotlight-goal-subtitle = Concierge · plan a goal in Chat
palette-placeholder = Search apps and commands. Or type @ <command> to send to the assistant...
palette-empty = No matching apps or commands
palette-empty-command = No command matches "{query}". Nothing was sent.
palette-kind-app = App
palette-hint = ↑↓ navigate · Enter run · Esc close · Ctrl+K toggle
palette-open-app = Open {app}
palette-value-prompt = {name}: {summary} — value for {key}:
palette-execute = Execute {method} {path} and summarize the result.
palette-use-command = Use the {command} command to {summary}.
toast-dismiss = Dismiss
settings-language-display = Display Language
settings-language-display-desc = Choose the language for the application interface
settings-language-regional = Regional Settings
settings-language-regional-desc = Configure date, time, and number formats
settings-language-date-format = Date Format
settings-language-time-format = Time Format
settings-language-timezone = Timezone
settings-language-first-day = First Day of Week
settings-language-time-12h = 12-hour (1:30 PM)
settings-language-time-24h = 24-hour (13:30)
settings-language-sunday = Sunday
settings-language-monday = Monday
settings-email-notifications-desc = Sent by the workspace notification sender, never by a connected Gmail/Outlook mailbox.
settings-push-enable = Enable Push Notifications
settings-push-enable-desc = Receive browser push notifications
settings-push-sound = Sound
settings-push-sound-desc = Play sound for notifications
settings-desktop-notifications = Desktop Notifications
settings-desktop-notifications-desc = Show notifications on desktop
settings-badge-count = Badge Count
settings-badge-count-desc = Show unread count badge
settings-save-preferences = Save Preferences
settings-notifications-saved = Notification preferences saved
settings-notification-recipient = Delivery mailbox
settings-notification-recipient-desc = Leave blank to use your primary Mail account or profile email.
language-search-placeholder = Search languages…
settings-profile-title = Profile Settings
settings-security-title = Security Settings

# semantic i18n key (#2542)
apps-menu-placeholder-search = Search apps...
apps-menu-aria-search = Search apps
apps-menu-aria-close = Close apps menu

# --- #2921 missing keys added to every locale catalogue ---
palette-kind-tour = Tour
palette-show-tour = Show tour
palette-show-tour-hint = Show the product tour
palette-resume-tour = Resume tour: { $app }
palette-restart-tour = Restart tour: { $app }
palette-skip-tour = Skip tour: { $app }
sidebar-app-hide = Hide { $app } from this bar
sidebar-apps-count-off = { $count } off
sidebar-apps-empty = No apps to show
sidebar-apps-manage = Manage apps
sidebar-apps-manage-all = Show all
sidebar-apps-manage-close = Close
sidebar-apps-manage-empty = No apps available
sidebar-apps-manage-summary = { $on } of { $total } shown
sidebar-apps-none = No apps
toast-open = Open

# Assistant shell — knowledge-base source blocks
trecho = excerpt
trechos = excerpts

# Assistant/Drive shell keys integrated from the gbgov edition
arquivo = file
arquivos = files
assistant-agent-backend-off = Agent backend is off
assistant-requires-agent-mode = Requires Agent Mode
assistant-agent-mode-disabled = Agent Mode must be installed to use subscription agents.
assistant-agent-locked-hint = Agent is locked for this model
assistant-agent-locked-tip = Choose another model to use the agent
assistant-regenerate-older = Regenerating an older answer starts a new turn
caracteres = characters
corrigido = fixed
de = of
drive-actions = Actions
drive-folders = Folders
drive-usage-hint = Storage used
drive-used = Used
item = item
itens = items
linha = line
linhas = lines
resultado = result
resultados = results
shell-close = Close
shell-conversations = Conversations
shell-machine = Machine

# Assistant shell — literal keys
assistant-vm-wants = The agent wants to perform an action
assistant-vm-wants-command = The agent wants to run a command on the machine
drive-label = Drive

# Chat / assistant parity — VM consent and subscription-agent UI keys
chat-vm-consent-assistant = Assistant
chat-vm-consent-subject = Agent
chat-vm-consent-wants = The agent wants to perform an action
chat-vm-consent-wants-command = The agent wants to run a command
chat-vm-consent-kicker = Needs your permission
chat-vm-consent-command-label = Command
chat-vm-consent-where = Where
chat-vm-consent-where-vm = Virtual Machine
chat-vm-consent-where-drive = your Drive
chat-vm-consent-destination = Destination
chat-vm-consent-language = Language
chat-vm-consent-packages = Installs from the internet
chat-vm-consent-from = Source
chat-vm-consent-background = Runs in the background
chat-vm-consent-repair = Corrected version of the program
chat-vm-consent-protected = This request involves the agent credentials; it can only be allowed once.
chat-vm-consent-all-note = Allow all covers every action by this agent in this conversation, only inside the Virtual Machine.
chat-vm-consent-outside-note = This action leaves the Virtual Machine: allow all does not cover it.
chat-vm-consent-allow-once = Allow once
chat-vm-consent-allow-conversation = Allow in this conversation
chat-vm-consent-allow-all = Allow all
chat-vm-consent-deny = Deny
chat-vm-consent-outcome-all = Full permission in this conversation
chat-vm-consent-outcome-conversation = Allowed in this conversation
chat-vm-consent-outcome-once = Allowed once
chat-vm-consent-outcome-denied = Denied by you: nothing was run
chat-vm-consent-outcome-failed = Could not record your decision
chat-vm-consent-forbidden = This decision cannot be recorded here. The request stays open.
chat-vm-consent-announce = Permission request opened. Press Alt+P to answer.
chat-vm-consent-still-open = A permission request is still open. Choose an option; Deny runs nothing.
chat-vm-consent-waiting = Waiting for your permission
chat-vm-all-chip = Full permission
chat-vm-all-scope = only inside the Virtual Machine
chat-vm-all-revoke = Revoke
chat-vm-all-revoked = Full permission revoked
chat-vm-send-head = Confirmation
chat-vm-send-text = Sending now cancels the open permission request. Send anyway?
chat-vm-send-back = Back to the request
chat-vm-send-go = Send
chat-vm-engine-local-short = Local
chat-vm-engine-local-group = Local models
chat-vm-engine-local-detail = On this computer
chat-vm-engine-free-short = Free
chat-vm-engine-free-group = Free model
chat-vm-engine-free-detail = Free model
chat-vm-engine-own-short = Own key
chat-vm-engine-own-group = Own keys
chat-vm-engine-own-detail = Own server or key
chat-vm-engine-sub-short = Subscription
chat-vm-engine-sub-group = Subscriptions
chat-vm-engine-sub-detail = Subscription agent
chat-vm-agent-locked-tip = The selected agent runs in the Virtual Machine; choose another model to turn it off
chat-vm-agent-locked-note = runs in the Virtual Machine, so the Agent switch stays on while it is selected. Choose another model to turn it off.
atende = attend
assistant-no-update = No update available

# #3379 / #3422 / #3423 — unsaved-work guard, shared close-all prompt and announcement dedupe
window-unsaved = Unsaved changes
window-unsaved-close-title = Close window?
window-unsaved-close-message = Discard unsaved changes in { $window }?
window-unsaved-close-accept = Discard changes
close-all-title = Close all windows?
close-all-unsaved-message = These windows have unsaved changes: { $windows }
close-all-accept = Close without saving
close-all-cancel = Keep open
toast-repeated = Repeated { $count } times
close-all-incomplete-title = Some windows stayed open
close-all-incomplete-message = These windows could not close: { $windows }

# #3599 — command palette ranking, grouping and truncation.
palette-title = Command palette
palette-aria-label = Search apps, commands and tours
palette-filter-label = Filter by app
palette-results-label = Results
palette-group-actions = Actions
palette-group-apps = Applications
palette-group-help = Help
palette-filter-all-apps = All apps
palette-empty-hint = Start typing an app or command name. Nothing runs until you press Enter.
palette-needs = Needs: {fields}
palette-more = Show {count} more ({shown} of {total})
palette-count = {shown} of {total} results
palette-kind-action = Action
palette-draft-title = Chat draft
palette-draft-hint = Your unsent Chat draft is kept. Choose what to do with this prompt.
palette-draft-preview-label = Proposed prompt
palette-draft-keep = Keep writing
palette-draft-insert = Insert at cursor
palette-draft-replace = Replace draft
palette-draft-stale = The Chat draft changed, so the prompt was not inserted.

window-menu = Window menu
window-restore = Restore

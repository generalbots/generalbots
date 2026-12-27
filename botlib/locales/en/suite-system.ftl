# System and developer apps (about, editor, monitoring, plugins, recycle, terminal) — #2093

about-all-features-enabled = All compiled features are enabled
about-architecture = Architecture
about-architecture-desc = Rust-based high-performance server with HTMX-powered reactive UI
about-built-with = Built with ❤️
about-cache = Cache
about-compiled-features = Compiled Features
about-compiled-features-desc = Features included in this build
about-copyright = © 2026 General Bots. All rights reserved.
about-database = Database
about-dependency-tree = Feature Dependency Tree
about-dependency-tree-desc = How features relate to each other
about-disabled-features = Not Compiled / Disabled
about-disabled-features-desc = Features not included or disabled in configuration
about-documentation = Documentation
about-documentation-link = Documentation
about-enabled-apps = Enabled Apps
about-enabled-apps-desc = Applications active for this instance
about-feature-matrix = Feature Matrix
about-github = GitHub
about-license = License
about-licenses-link = Third-party licenses
about-licenses-title = Third-party licenses
about-licenses-desc = Licenses and source pointers for every component bundled with General Bots.
about-licenses-path = Installed at
about-licenses-notice-title = Notice
about-licenses-record-title = Component record
about-licenses-loading = Loading license record...
about-licenses-unavailable = The license record is not available in this build.
# #2978 — public third-party licensing disclosure
about-disclosure-title = Third-party licensing disclosure
about-disclosure-otterio = OtterIO is Apache-2.0; Drive runs on it as the self-hosted object store.
about-disclosure-others = Zitadel is AGPL-3.0-only; its publisher also offers commercial licensing options.
about-disclosure-signing = Third-party binaries may be embedded in the signed application without being signed by us — that is our case.
about-modular = Modular Design
about-modular-desc = Feature-gated compilation for minimal binary size and resource usage
about-multi-agent = Multi-Agent AI
about-multi-agent-desc = Collaborative AI agents with specialized roles for complex task automation
about-platform = Platform
about-resources = Resources
about-security = Enterprise Security
about-security-desc = RBAC, SOC 2 compliance ready, multi-tenant architecture
about-system-info = System Information
about-tagline = AI OS
about-vector-db = Vector DB
about-version = Version
editor-column-number = Column { $number }
editor-magic-apply = Apply Changes
editor-magic-connection-error = Error connecting to AI service.
editor-magic-default-explanation = Improved code structure and patterns.
editor-magic-failed = Failed to analyze. Try again.
editor-magic-no-suggestions = Your code looks good! No suggestions at this time.
editor-magic-suggested-improvements = Suggested improvements:
editor-save-failed = Save failed
editor-saved = File saved
monitoring-auto-refresh = Auto Refresh
monitoring-export = Export
monitoring-loading-data = Loading monitoring data...
monitoring-nav-alerts = Alerts
monitoring-nav-dashboard = Dashboard
monitoring-nav-health = Health
monitoring-nav-logs = Logs
monitoring-nav-metrics = Metrics
monitoring-nav-monitoring = Monitoring
monitoring-prometheus = Prometheus Metrics
monitoring-range-15m = Last 15 minutes
monitoring-range-1h = Last 1 hour
monitoring-range-24h = Last 24 hours
monitoring-range-30d = Last 30 days
monitoring-range-6h = Last 6 hours
monitoring-range-7d = Last 7 days
monitoring-refresh = Refresh
monitoring-requests = Requests
monitoring-service-unavailable = Service unavailable
monitoring-system-operational = All Systems Operational
plugins-loading = Loading plugins...
plugins-title = Plugin Manager
plugins-upload-manifest = Upload Manifest
recycle-deleted-at = Deleted
recycle-empty-confirm = Permanently delete all items in the Recycle Bin?
recycle-empty-state = Trash is empty. 🎉
recycle-empty-trash = 🗑 Empty Trash
recycle-preview-failed = Could not check the restore destination. Refresh and try again.
recycle-load-failed = Could not load trash.
recycle-retry-load = Retry
recycle-refresh = ↻ Refresh
recycle-restore = Restore
recycle-empty-cancel = Cancel
recycle-empty-cancelled = Empty Trash cancelled. Nothing was deleted.
recycle-empty-confirm-many = Permanently delete { $count } item(s) from the Recycle Bin? Nothing is deleted until the countdown ends.
recycle-empty-confirm-one = Permanently delete this item? Nothing is deleted until the countdown ends.
recycle-empty-countdown = Nothing has been deleted. Emptying in { $seconds } s…
recycle-empty-dismiss = Dismiss
recycle-empty-done = { $count } item(s) permanently deleted.
recycle-empty-nothing = There is nothing to delete.
recycle-empty-now = Delete now
recycle-empty-partial = { $count } item(s) could not be deleted and remain in the Recycle Bin.
recycle-empty-progress = Deleting { $done } of { $total }…
recycle-empty-retry = Retry { $count } failed
recycle-empty-stopped = Stopped. { $remaining } item(s) remain in the Recycle Bin.
recycle-restore-conflict = Restoring "{ $name }" will replace the current item at { $path }. The replaced version stays in file history.
recycle-restore-conflict-badge = Replaces existing
recycle-restore-conflict-folder = Restoring "{ $name }" into { $path } will replace files with the same names. The replaced versions stay in file history.
recycle-restore-confirm = Restore "{ $name }" to { $path }?
recycle-restore-to = Returns to: { $path }
recycle-restored = File restored.
recycle-title = Recycle Bin
terminal-clear = Clear
terminal-connected = Connected
terminal-connecting = Connecting...
terminal-context-changed = Project changed — choose Reconnect.
terminal-disconnected = Disconnected
terminal-error-agent-vm-unavailable = Terminal requires the agent VM, which is not available in this build.
terminal-error-api-missing = Terminal is not available in this build (the terminal API is not compiled).
terminal-error-desktop-build = Terminal requires the agent VM, which is not available in this desktop build.
terminal-error-forbidden = The terminal cannot access the workspace VM. Check the Incus permissions.
terminal-error-incus-unavailable = Terminal needs Incus, but it is not installed or not available on this machine.
terminal-error-no-workspace-vm = No workspace VM is running. Send a message in chat to start your workspace, then reopen the terminal.
terminal-error-unavailable = Terminal is not available in this build.
terminal-error-unavailable-detail = Terminal unavailable
terminal-error-vm-stopped = Your workspace VM is not running. Send a message in chat to start it, then reopen the terminal.
terminal-find = Find
terminal-find-shortcut = Find (Ctrl+Shift+F)
terminal-help-action = { $action } terminal
terminal-help-new-tab = Open a new terminal tab (Ctrl+T)
terminal-help-vm = Choose the workspace or project VM for this shell
terminal-hint-chat-still-works = Chat and file output keep working; the terminal needs the desktop edition's agent VM.
terminal-hint-no-workspace-vm = No workspace VM available for your account.
terminal-hint-start-vm = Send a message in chat to start your workspace VM, then reopen the terminal.
terminal-metric-size = Size
terminal-metric-size-title = Terminal size (columns x rows)
terminal-metric-tabs = Tabs
terminal-metric-tabs-title = Open terminal tabs
terminal-metric-ws-title = Terminal WebSocket status
terminal-new-tab = New tab
terminal-no-vm = No VM
terminal-ready = Ready
terminal-reconnecting = Connection closed. Reconnecting in 3s…
terminal-resolving-vm = Resolving VM…
terminal-vm-resolution-timeout = VM details did not load. Choose Reconnect to try again.
terminal-service-unavailable = Service unavailable
terminal-start-failed = Failed to start terminal
terminal-switching-vm = Switching VM — new shell
terminal-transport-connected = Transport connected; waiting for the VM shell…
terminal-tab-label = Terminal { $number }
terminal-unavailable = Unavailable
terminal-vm-label = VM:
terminal-vm-loading = Loading VMs…
terminal-vm-picker-title = Shell inside a workspace or project VM
terminal-vm-workspace = Workspace VM
terminal-ws-connected = Connected
terminal-ws-disconnected = Disconnected
terminal-ws-error = Error
terminal-ws-timeout = Timeout
monitoring-logs-search-label = Search
monitoring-logs-search-placeholder = Search logs...
monitoring-logs-service = Service
monitoring-logs-all-services = All Services
monitoring-logs-time-range = Time Range
monitoring-logs-live = Live
monitoring-logs-fatal = Fatal
monitoring-logs-pause = Pause
monitoring-logs-clear = Clear
monitoring-logs-download = Download
monitoring-logs-total = Total
monitoring-logs-waiting = Waiting for logs...
monitoring-logs-placeholder-hint = Logs will appear here in real-time
monitoring-alerts-all-severities = All Severities
monitoring-alerts-critical = Critical
monitoring-alerts-warning = Warning
monitoring-alerts-info = Info
monitoring-alerts-all-status = All Status
monitoring-alerts-firing = Firing
monitoring-alerts-pending = Pending
monitoring-alerts-acknowledged = Acknowledged
monitoring-alerts-no-active = No active alerts
monitoring-alerts-all-normal = All systems are operating normally
monitoring-alerts-all-rules = All Rules
monitoring-alerts-enabled = Enabled
monitoring-alerts-disabled = Disabled
monitoring-alerts-all-categories = All Categories
monitoring-alerts-all-outcomes = All Outcomes
monitoring-alerts-resolved-state = Resolved
monitoring-alerts-expired = Expired
monitoring-alerts-loading-history = Loading history...


# semantic i18n key (#2542)
monitoring-active-alerts-section = Active alerts

# semantic i18n key (#2542)
monitoring-search-alerts = Search alerts...

# semantic i18n key (#2542)
monitoring-alert-rules-section = Alert rules

# semantic i18n key (#2542)
monitoring-alert-history-section = Alert history

# semantic i18n key (#2542)
monitoring-loading-rules = Loading rules

# semantic i18n key (#2542)
monitoring-search-services = Search services...

# semantic i18n key (#2542)
monitoring-service-status-list = Service status list

# semantic i18n key (#2542)
monitoring-health-check-endpoints = Health check endpoints

# semantic i18n key (#2542)
monitoring-search-metrics = Search metrics...

# semantic i18n key (#2542)
monitoring-all-metrics = All Metrics


# semantic i18n key (#2542)
monitoring-metric-name = Metric Name
monitoring-metric-type = Type
monitoring-metric-value = Value
monitoring-metric-category = Category
monitoring-metric-description = Description
monitoring-metric-actions = Actions
monitoring-metrics-loading = Loading metrics...

# semantic i18n key (#2542)
monitoring-loading-services = Loading services

# semantic i18n key (#2542)
system-versions-title = System Versions

# semantic i18n key (#2542)
system-versions-desc = Component versions and update availability

# semantic i18n key (#2542)
system-versions-loading = Loading version information...

# semantic i18n key (#2542)
monitoring-log-details = Log Details

# semantic i18n key (#2542)
monitoring-scroll-to-top = Scroll to top

# semantic i18n key (#2542)
monitoring-scroll-to-bottom-auto = Scroll to bottom (auto-scroll)

# semantic i18n key (#2542)
monitoring-log-stream = Log stream

# semantic i18n key (#2542)
monitoring-log-level-info-badge = INFO

# semantic i18n key (#2542)
monitoring-log-service-placeholder = service-name

# semantic i18n key (#2542)
monitoring-log-message-placeholder = Log message content goes here

# semantic i18n key (#2542)
monitoring-all-status-filter = All Status

# semantic i18n key (#2542)
monitoring-service-details = Service Details

# semantic i18n key (#2542)
monitoring-service-name-label = Service Name

# semantic i18n key (#2542)
monitoring-service-description-placeholder = Service description goes here

# semantic i18n key (#2542)
monitoring-cpu-usage = CPU Usage

# semantic i18n key (#2542)
monitoring-cores-detail = -- cores @ -- GHz

# semantic i18n key (#2542)
monitoring-memory-usage = Memory Usage

# semantic i18n key (#2542)
monitoring-gb-detail = -- GB / -- GB

# semantic i18n key (#2542)
monitoring-disk-usage = Disk Usage

# semantic i18n key (#2542)
monitoring-network-io = Network I/O

# semantic i18n key (#2542)
monitoring-connections-active = -- connections active

# semantic i18n key (#2542)
monitoring-last-sync-placeholder = Last sync: --

# semantic i18n key (#2542)
monitoring-avg-latency = Avg Latency

# semantic i18n key (#2542)
monitoring-active-users = Active Users

# semantic i18n key (#2542)
monitoring-request-rate = Request Rate

# semantic i18n key (#2542)
monitoring-chart-type-line = Line

# semantic i18n key (#2542)
monitoring-chart-type-area = Area

# semantic i18n key (#2542)
editor-save-as = Save As

# semantic i18n key (#2542)
editor-undo = ↩️ Undo

# semantic i18n key (#2542)
editor-redo = ↪️ Redo

# semantic i18n key (#2542)
editor-magic = ✨ Magic

# semantic i18n key (#2542)
editor-add-column = ➕ Column

# semantic i18n key (#2542)
editor-ai-improvements-title = ✨ AI Improvements

# semantic i18n key (#2542)
editor-analyzing-code = Analyzing code...

# semantic i18n key (#2542)
editor-files-header = FILES

# semantic i18n key (#2542)
editor-no-project-selected = No project selected.

# semantic i18n key (#2542)
editor-plain-text = 📄 Plain Text

# semantic i18n key (#2542)
editor-ln-col-initial = Ln 1, Col 1

# semantic i18n key (#2542)
editor-loading = Loading editor…

# semantic i18n key (#2542)
editor-unavailable = Editor unavailable

# semantic i18n key (#2542)
monitoring-all-health-checks-passing = All health checks are passing

# semantic i18n key (#2542)
monitoring-uptime-30-days = Uptime (30 days)

# semantic i18n key (#2542)
monitoring-last-incident = Last Incident

# semantic i18n key (#2542)
monitoring-avg-response-time = Avg Response Time

# semantic i18n key (#2542)
monitoring-last-check = Last Check

# semantic i18n key (#2542)
monitoring-dependency-openai-api = OpenAI API

# semantic i18n key (#2542)
monitoring-dependency-openai-url = api.openai.com

# semantic i18n key (#2542)
monitoring-dependency-whatsapp-api = WhatsApp Business API

# semantic i18n key (#2542)
monitoring-dependency-whatsapp-url = graph.facebook.com

# semantic i18n key (#2542)
monitoring-dependency-email-service = Email Service

# semantic i18n key (#2542)
monitoring-dependency-email-url = smtp.sendgrid.net

# semantic i18n key (#2542)
monitoring-no-recent-incidents = No recent incidents

# semantic i18n key (#2542)
monitoring-system-stable = System has been stable

# Chat header / app chrome (#2542)
recycle-empty-failed = Empty failed.
recycle-restore-failed = Restore failed.

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
plugins-state-empty-title = No plugins installed
plugins-state-empty-desc = A plugin adds tools and channels to this bot. Upload a manifest to install one.
plugins-state-empty-action = Upload a manifest

# #2328 — plugin upload error states
plugins-upload-failed = Upload failed
plugins-upload-bad-response = Upload response invalid

# --- #2921 missing keys added to every locale catalogue ---
about-dependency-tree-missing = Dependency tree not available

# -----------------------------------------------------------------------------
# Editor toolbar
# -----------------------------------------------------------------------------
editor-save = Save

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
about-version-unavailable = Version unavailable — the service did not report one.
about-built-date = Built { $date }
about-commit = commit { $hash }

# #3383 plugin lifecycle · #3385 telemetry provenance
plugins-signing-missing-title = Plugin signing is not configured
plugins-signing-missing-desc = Uploads and enable/disable changes stay blocked until the server has a signing key. Generate one locally and set it before starting botserver:
plugins-signing-missing-note = Keep the key in the environment or a secrets store. Never commit it.
plugins-status-enabled = Enabled
plugins-status-disabled = Disabled
plugins-meta-auth = Auth
plugins-meta-functions = Functions
plugins-meta-permissions = Permissions
plugins-functions-title = Exposed Functions
plugins-action-enable = Enable
plugins-action-disable = Disable
plugins-action-remove = Remove
plugins-usage-title = Runtime usage
plugins-usage-calls = Calls since start
plugins-usage-last-call = Last call
plugins-usage-last-error = Last error
plugins-usage-bots = Bots
plugins-usage-functions = Functions called
plugins-usage-unused = Installed and signed, no calls since this server started
plugins-usage-unknown = Unknown — not registered in this server process
plugins-toggle-failed = Could not change the plugin state
plugins-remove-failed = Could not remove the plugin
plugins-signing-required = Plugin signing is not configured on the server
plugins-toggle-done = Plugin state saved
plugins-remove-done = Plugin removed
plugins-action-reload = Reload
plugins-reload-done = Plugin registry reloaded
plugins-reload-failed = Could not reload the plugin registry
plugins-reload-unsupported = This build cannot re-discover plugins
plugins-audit-title = Recent operations
monitoring-telemetry-waiting = Waiting for telemetry…
monitoring-telemetry-live = Live telemetry
monitoring-telemetry-stale = Stale — showing the last sample
monitoring-telemetry-offline = Telemetry unavailable
monitoring-telemetry-unknown = No samples yet
monitoring-telemetry-retry = Retry
monitoring-telemetry-updated = Updated
monitoring-telemetry-no-traffic = No live traffic recorded
monitoring-telemetry-sessions = Active sessions
monitoring-telemetry-messages = Messages
monitoring-telemetry-avg-response = Average response
monitoring-telemetry-cpu = CPU
monitoring-telemetry-memory = Memory
monitoring-telemetry-disk = Disk
monitoring-telemetry-gpu = GPU
monitoring-telemetry-running = Running
monitoring-telemetry-stopped = Stopped
monitoring-telemetry-stale-label = Stale
monitoring-telemetry-never = never
monitoring-telemetry-probe = probe
monitoring-telemetry-not-probed = not probed
monitoring-telemetry-view-title = Live system view
plugins-install-done = Plugin installed
plugins-runtime-title = Runtime registry
plugins-usage-last-success = Last success
monitoring-telemetry-window = Freshness window
monitoring-tile-title = Reading history
monitoring-tile-open = Open reading history
monitoring-tile-close = Close reading history
monitoring-tile-summary = Summary
monitoring-tile-readings = Readings
monitoring-tile-transitions = Status changes
monitoring-tile-trace = Source trace
monitoring-tile-count = Readings
monitoring-tile-min = Minimum
monitoring-tile-max = Maximum
monitoring-tile-avg = Average
monitoring-tile-window = Window
monitoring-tile-empty = No readings recorded yet
monitoring-tile-none = No status changes in this window
monitoring-tile-unavailable = No probe backs this tile
monitoring-tile-load-failed = Could not load the reading history
monitoring-tile-action-retry = Retry now
monitoring-tile-action-logs = Open service logs
monitoring-tile-action-diagnostics = Open diagnostics
monitoring-tile-status-live = Live
monitoring-tile-status-stale = Stale
monitoring-tile-status-unknown = Unknown
monitoring-tile-status-offline = Offline
monitoring-tile-status-sampled = Sampled
monitoring-tile-stage-observe = Observed
monitoring-tile-stage-classify = Classified
monitoring-tile-stage-error = Error
monitoring-tile-stage-history = History
monitoring-tile-stage-scope = Scope
monitoring-tile-stage-next = Next step

# #3491-#3495: terminal find/tabs, preview siblings, memory review,
# explorer destination preview/undo and editor change navigation.
terminal-tabs-label = Terminal sessions
terminal-toolbar-label = Terminal actions
terminal-toolbar-hint = Ctrl+T new · Ctrl+PageDown next session · Ctrl+F find · Esc closes
terminal-new-tab-shortcut = New terminal (Ctrl+T)
terminal-close-tab = Close tab
terminal-close-tab-confirm-title = Close terminal tab
terminal-close-tab-confirm = Close this tab and end its shell session? Its output will be discarded.
terminal-title = Terminal
terminal-ask-assistant = Ask assistant
terminal-ask-question = What does this terminal toolbar do?
terminal-find-title = Find output (Ctrl+F)
terminal-find-placeholder = Find in output
terminal-find-prev = Previous match (Shift+F3)
terminal-find-next = Next match (F3)
terminal-find-close = Close find (Esc)
terminal-find-none = No matches
terminal-return-live = Return to live output
terminal-new-lines = { $count } new
terminal-disconnect = Disconnect
terminal-disconnect-shortcut = Disconnect this tab (Ctrl+Shift+D)
terminal-reconnect = Reconnect
terminal-disconnected-hint = Disconnected. Input is disabled; choose Reconnect to start a new shell.
terminal-reconnect-new-shell = Starting a new shell — previous commands are not resent.
terminal-state-connected = Connected
terminal-state-connecting = Connecting
terminal-state-disconnected = Disconnected
terminal-state-unavailable = Unavailable
terminal-state-error = Error
terminal-unavailable-agent-vm = Terminal requires the agent VM, which is not available in this build.
terminal-unavailable-incus = Terminal needs Incus, but it is not available on this machine.
terminal-unavailable-forbidden = The terminal cannot access the workspace VM. Check the Incus permissions.
terminal-unavailable-build = Terminal is not available in this build.
terminal-error-http = Request failed ({ $status })
terminal-error-resolve-vm = Could not resolve your VM. Please try again.
terminal-connecting-to = Connecting to VM { $vm }…
terminal-session-failed = Terminal session failed — { $error }
terminal-connected-to = Connected to VM terminal ({ $vm })
terminal-container-line = Container: { $vm }
terminal-error-line = Error: { $message }
terminal-connection-error = Connection error.
terminal-library-missing = Terminal library not found.
terminal-context-no-vm = No { $env } VM exists for this project. Use Run to start it, then reopen the terminal.
terminal-context-vm-failed = The { $env } VM for this project failed to start. Use Run to retry it, then reopen the terminal.
terminal-context-vm-stopped = The { $env } VM for this project is stopped. Use Run to start it, then reopen the terminal.
terminal-context-vm-not-running = The { $env } VM for this project is not running ({ $status }). Use Run to start it, then reopen the terminal.
terminal-context-vm-unavailable = The { $env } VM provider is unavailable. Use Run to recover it, then reopen the terminal.
terminal-context-vm-busy = A VM operation for this project is already in progress. Try again when it finishes.
terminal-context-forbidden = You do not have access to this project's { $env } VM.
terminal-context-lookup-failed = Could not verify this project's { $env } VM. Use Run to start it, or try again.
terminal-shell-attach-failed = Could not attach to the VM shell (exit code { $code }). Use Run to start the VM, then choose Reconnect.
terminal-shell-exited = The terminal shell exited (code { $code }). Choose Reconnect to start a new shell.
terminal-vm-unavailable = The workspace VM is unavailable. Use Run to start it, then choose Reconnect.
terminal-vm-busy = A VM operation is already in progress. Try again when it finishes.
editor-unsaved-changes = Unsaved changes
editor-close-file = Close file
editor-change-count = { $count } changed line(s)
editor-change-line = Line { $line }
editor-change-index = change { $index } of { $count }
editor-no-changes = No changes
editor-previous-change = Previous change
editor-next-change = Next change
editor-compare = Compare
editor-compare-title = Saved version vs current buffer
editor-conflict-title = The file changed on disk
editor-disk-version = Saved on disk
editor-my-version = Your version
editor-use-disk = Use the disk version
editor-keep-mine = Keep my version
editor-decide-later = Decide later
editor-changed-files = CHANGED FILES
editor-save-before-close = Save or discard your changes before closing this file.
editor-concurrent-change = This file changed on disk. Compare both versions before saving.
editor-file-load-failed = Could not open { $path }.
editor-file-saved = Saved.
editor-save-failed-inline = Save failed: { $error }. Your draft is kept.
editor-save-timeout = Saving timed out.
editor-save-invalid-response = The server did not confirm the save.
editor-ask-assistant = Ask assistant
editor-ask-question = Explain this change.
editor-use-change-context = Use the path and line range as context
editor-ask-context-line = { $path } · line { $line }
editor-ask-context-range = { $path } · lines { $start }-{ $end }
editor-project-load-failed = Could not load the project workspace.
editor-workspace-empty = Workspace is empty — run the agent or create files.
terminal-ask-action-question = What does { $action } do?
monitoring-compare-open = Compare updates
monitoring-compare-title = Changes while paused
monitoring-compare-times = Paused sample: { $before } · Latest sample: { $latest }
monitoring-compare-before = Before
monitoring-compare-latest = Latest
monitoring-compare-change = Change
monitoring-compare-empty = No comparable measurements in these samples.
monitoring-compare-missing = Missing in latest sample
monitoring-compare-new = Not in paused sample
monitoring-compare-unit-changed = Units changed ({ $from } → { $to })
monitoring-compare-unavailable = Unavailable
monitoring-compare-unchanged = Unchanged
monitoring-compare-changed = Changed
monitoring-compare-offline = Latest sample unavailable — telemetry is offline.

terminal-runtime-unavailable = Agent runtime unavailable: { $reason }
terminal-runtime-unavailable-generic = Agent runtime unavailable on this host. Install Incus (DEPENDENCIES.sh) and reopen the terminal.
terminal-error-auth-required = Sign in again to use the terminal.
terminal-error-csrf = Session security token expired. Reload the page and try again.
terminal-history-open = History
terminal-history-title = Sessions and command audit
terminal-history-loading = Loading history…
terminal-history-empty = No saved sessions or command audit entries yet.
terminal-history-unavailable = Terminal history is temporarily unavailable.
terminal-history-saved-sessions = Saved sessions
terminal-history-commands = Command audit
terminal-history-close = Close
terminal-history-retry = Refresh
terminal-history-live = active
terminal-history-read-failed = Could not load the command details.
terminal-history-session-column = Session
terminal-history-command-column = Command
terminal-history-decision-column = Decision
terminal-history-when-column = When
terminal-history-exit-column = Exit
terminal-history-output = Output

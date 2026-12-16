# Vibe app and its sub-views (browser, canvas, git, graph, members, metrics) — #2093

vibe-browser-close-session = ✕ Close Session
vibe-browser-create-failed = create failed
vibe-browser-create-failed-reason = create failed: { $reason }
vibe-browser-creating = Creating...
vibe-browser-creating-session = Creating headless session...
vibe-browser-custom-preview = custom app preview resolved: { $url }
vibe-browser-empty-hint = Create a session to start browsing. The agent can navigate, click and extract content.
vibe-browser-error = error: { $reason }
vibe-browser-go = Go
vibe-browser-live = live
vibe-browser-navigate-error = navigate error: { $reason }
vibe-browser-navigate-failed = navigate failed
vibe-browser-navigate-first = navigate first
vibe-browser-navigating = navigating...
vibe-browser-new-session = ▶ New Session
vibe-browser-no-preview = No preview is available
vibe-browser-no-screenshot = No screenshot yet — { $reason }
vibe-browser-no-session = no session
vibe-browser-open-app = Open app ↗
vibe-browser-pending = pending
vibe-browser-preview-resolved = app preview resolved: { $url }
vibe-browser-project-lookup-failed = Project lookup failed
vibe-browser-publish-first = Publish the project to create its app URL
vibe-browser-restart-session = Restart Session
vibe-browser-run-first = Run the project first — the Node app serves from its VM once it starts
vibe-browser-screenshot = 📸 Screenshot
vibe-browser-screenshot-alt = browser screenshot
vibe-browser-select-project = Select a project first
vibe-browser-session-active = session active
vibe-browser-session-created = session created
vibe-browser-session-error = Session error: { $reason }
vibe-browser-session-title = SESSION
vibe-canvas-clear = Clear
vibe-canvas-clear-hint = Clear design elements
vibe-canvas-design-surface = Visual design canvas
vibe-canvas-generate = ✦ Generate (LLM)
vibe-canvas-generate-hint = Generate the architecture with the bot LLM (tokenrouter) and save to project.draw
vibe-canvas-generated-layer = Generated project design
vibe-canvas-ready = Ready
vibe-canvas-tool-connector = Connector
vibe-canvas-tool-connector-hint = Draw a connector
vibe-canvas-tool-rectangle = Rectangle
vibe-canvas-tool-rectangle-hint = Draw a rectangle
vibe-canvas-tool-select = Select
vibe-canvas-tool-select-hint = Select and move elements
vibe-canvas-tool-text = Text
vibe-canvas-tool-text-hint = Add text
vibe-canvas-tools = Canvas tools
vibe-canvas-zoom-reset = Fit 100%
vibe-canvas-zoom-reset-hint = Reset zoom
vibe-db-loading = Loading Database Schema…
vibe-deploy-loading = Loading Deploy…
vibe-git-branch-error = Branch error: { $reason }
vibe-git-branch-switch-failed = Branch switch failed: { $reason }
vibe-git-commit-error = Commit error: { $reason }
vibe-git-commit-failed = Commit failed: { $reason }
vibe-git-committing = Committing…
vibe-git-diff-binary = Binary file — no textual diff to display.
vibe-git-diff-empty = This file is empty — nothing to review.
vibe-git-diff-git-error = Git error: { $reason }
vibe-git-diff-oversized = File is too large to preview.
vibe-git-diff-request-error = Could not load the diff: { $reason }
vibe-git-diff-unavailable = File unavailable — it may have been moved or deleted.
vibe-git-diff-unchanged = No textual changes.
vibe-git-pull-error = Pull error: { $reason }
vibe-git-pull-failed = Pull failed: { $reason }
vibe-git-push-error = Push error: { $reason }
vibe-git-push-failed = Push failed: { $reason }
vibe-git-pushing = Pushing…
vibe-graph-directives = AGENTS.md directives
vibe-graph-loading = Loading graph…
vibe-graph-loading-asks = Loading asks…
vibe-graph-loading-directives = Loading directives…
vibe-graph-loading-plan = Loading plan…
vibe-graph-title = KNOWLEDGE GRAPH
vibe-graph-todo-plan = TODO plan
vibe-graph-user-asks = User asks
vibe-members-add = Add
vibe-members-add-failed = Failed to add member
vibe-members-choose-owner = Choose a new owner first.
vibe-members-choose-target = Choose a user or enter a group name first.
vibe-members-load-failed = Failed to load members
vibe-members-loading = Loading members…
vibe-members-loading-usage = Loading usage…
vibe-members-search-placeholder = Search user by name or email…
vibe-members-title = Project Members
vibe-members-transfer = Transfer Ownership
vibe-members-transfer-confirm = Transfer ownership of this project to { $name }?
vibe-members-transfer-failed = Transfer failed
vibe-members-transfer-placeholder = Search new owner by name or email…
vibe-members-usage = Usage ({ $plan } plan): { $parts }
vibe-members-usage-empty = Usage: 0 minutes ({ $plan } plan)
vibe-metrics-loading = Loading metrics…
vibe-metrics-refresh = Refresh
vibe-metrics-title = 📊 VIBE METRICS
vibe-project-delete-confirm = Delete project '{ $name }'? This removes its VMs and workspace files and cannot be undone.
vibe-project-delete-default-confirm = Delete default bot project: { $message }
vibe-project-delete-failed = Could not delete project: { $reason }
vibe-project-deleting = Deleting project…
vibe-unknown-error = unknown

# semantic i18n key (#2542)
vibe-role-viewer = viewer

# semantic i18n key (#2542)
vibe-role-developer = developer

# semantic i18n key (#2542)
vibe-role-admin = admin

# semantic i18n key (#2542)
vibe-member-kind-user = user

# semantic i18n key (#2542)
vibe-member-kind-group = group

# semantic i18n key (#2542)
vibe-loading = Loading Vibe…

# semantic i18n key (#2542)
vibe-service-unavailable = Vibe service unavailable

# semantic i18n key (#2542)
vibe-agent-executing = AGENT EXECUTING…

# semantic i18n key (#2542)
vibe-dialog-close = Close ✕

# semantic i18n key (#2542)
vibe-role-user = user

# semantic i18n key (#2542)
vibe-role-group = group

# semantic i18n key (#2542)
vibe-transfer-ownership = Transfer Ownership

# semantic i18n key (#2542)
vibe-run-telemetry = run telemetry

# Chat header / app chrome (#2542)
vibe-members-list = Project members list
vibe-members-transfer-title = Transfer ownership
vibe-project-delete-title = Delete project
vibe-transfer-search-placeholder = Search people…

# -----------------------------------------------------------------------------
# Database dialog: environment selector labels
# -----------------------------------------------------------------------------
vibe-db-env-production = production
vibe-db-env-dev = dev (_dev twin)
vibe-db-export-all = Export CSV
vibe-db-export-page = Export current page
vibe-db-query-heading = Query result
vibe-db-query-empty = Query returned no rows.
vibe-db-query-error = Query error: { $detail }
vibe-db-query-failed = failed
vibe-db-affected-rows = { $count } rows affected
vibe-db-saved-cell = saved { $col } = { $value }
vibe-db-export-failed = Export failed: { $detail }
vibe-np-runtime-summary = Selected runtime: { $runtime }
vibe-np-runtime-summary-plain = Selected runtime: { $runtime }
vibe-np-runtime-changed = { $from } is not available for { $kind }; runtime set to { $to }. Returning to { $previous } restores { $from }.
vibe-np-runtime-required = Choose a supported runtime for this project.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
vibe-mobile-actions = Project actions
vibe-mobile-tools-loading = Waiting for the toolbar…

# #3457 — project discovery: failed vs empty.
vibe-projects-loading = Loading projects…
vibe-projects-unavailable = Projects unavailable
vibe-projects-load-failed = Could not load your projects. Nothing was changed.
vibe-projects-signin-hint = Sign in to see your projects. Your selection was kept.
vibe-projects-signin = Sign in
vibe-projects-empty = No projects yet — create your first project.
vibe-projects-create-first = Create project
vibe-projects-none = No projects
vibe-projects-info = Project info
vibe-projects-delete = Delete project
vibe-projects-unnamed = Unnamed project
vibe-graph-outline-title = Outline
vibe-graph-outline-toggle = Show or hide the outline

# Missing keys restored from the UI fallbacks (#i18n gate)
vibe-project-type-required = Please select a project type
vibe-project-name-required = Please enter a project name

# Hardcoded UI strings moved to the catalogue (#i18n gate)
vibe-run-empty = Run events appear here — use the Chat button to talk to the agent.
vibe-run-state-idle = IDLE
vibe-run-no-tests = No tests ran
vibe-new-app-runtime = Node or Python app in a development VM
vibe-deploy-projects-unavailable = projects unavailable
vibe-deploy-signin = sign in to list projects

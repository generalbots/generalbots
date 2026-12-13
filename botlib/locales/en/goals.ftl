# #3253 — Goals template library.
# Keys used by botui/ui/suite/goals (gallery, apply and CRUD) and by the
# New Objective template picker. One key per line; no placeholders.
goals-templates = Templates
goals-templates-hint = Reusable objective skeletons for this workspace.
goals-template-crud-title = Template library
goals-template-new = New template
goals-template-edit = Edit template
goals-template-delete = Delete template
goals-template-delete-confirm = Delete this template? Objectives already created from it stay.
goals-template-apply = Apply
goals-template-apply-period = Apply to period
goals-template-copy-confirm = This template was already applied to this period. Create an independent copy?
goals-template-name = Name
goals-template-description = Description
goals-template-category = Category
goals-template-period-kind = Period
goals-template-tags = Tags
goals-template-tags-help = Comma separated
goals-template-objective-title = Objective title
goals-template-objective-description = Objective description
goals-template-key-results = Key results
goals-template-key-result-help = title | metric | target | weight | scoring
goals-template-system = System
goals-template-select = Start from a template
goals-template-none = Blank objective
goals-template-usage = Usage count
goals-template-empty = No templates yet.
goals-template-save = Save template
goals-template-cancel = Cancel
goals-template-saved = Template saved.
goals-template-deleted = Template deleted.
goals-template-applied = Template applied.
goals-template-invalid = The template is not valid.
goals-template-permission = Only the creator or an admin can change this template.
goals-template-duplicate = Already applied to this period.
goals-template-load-failed = Templates could not be loaded.
goals-template-kind-month = Monthly
goals-template-kind-quarter = Quarterly
goals-template-kind-half = Half-yearly
goals-template-kind-annual = Annual

# #3254 — Goals keyboard shortcuts and accessibility.
# Keys used by botui/ui/suite/goals (shortcut overlay, search, export, live
# region announcements and the icon-button accessible names). One key per line.

goals-shortcuts-title = Keyboard shortcuts
goals-shortcuts-hint = Shortcuts work while the Goals window is active and the cursor is not in a field.
goals-shortcuts-actions = Actions
goals-shortcuts-navigation = Navigation
goals-shortcuts-dialogs = Dialogs
goals-shortcut-new-objective = New objective
goals-shortcut-new-key-result = New key result
goals-shortcut-edit-objective = Edit the selected objective
goals-shortcut-check-in = Check in on the first key result
goals-shortcut-save = Save the open dialog
goals-shortcut-filter = Focus the period filter
goals-shortcut-next-view = Next view
goals-shortcut-previous-view = Previous view
goals-shortcut-list-nav = Move between objectives
goals-shortcut-activate = Open the focused objective
goals-shortcut-close = Close the dialog or panel
goals-search-label = Search objectives
goals-search-placeholder = Search objectives…
goals-search-empty = No objective matches that search.
goals-search-results = Objective list updated.
goals-export = Export objectives as CSV
goals-export-started = Export started.
goals-select-objective = Select an objective first.
goals-no-key-results = This objective has no key results yet.
goals-no-description = No description
goals-open-objective = Open objective
goals-edit-objective = Edit objective
goals-delete-objective = Delete objective
goals-check-in-label = Check in
goals-new-objective = New Objective
goals-view-dashboard = Dashboard
goals-view-tree = Tree View
goals-view-list = List
goals-view-runs = Runs
goals-refresh = Refresh
goals-runs-title = Goal Runs
goals-runs-hint = Checkpoint runs executed by the goal runner. Pause freezes the checkpoint count; resume continues from the same value.
goals-loading-runs = Loading goal runs...
goals-no-objectives = No objectives yet
goals-no-objectives-hint = Create your first objective to start tracking goals
goals-create-objective = Create Objective
goals-status-label = Status
goals-progress-label = Progress
goals-description-label = Description
goals-owner-label = Owner
goals-timeline-label = Timeline
goals-key-results-label = Key Results
goals-add-key-result = Add Key Result
goals-unassigned = Unassigned
goals-date-not-set = Not set
goals-average-progress = Avg Progress
goals-at-risk = At Risk
goals-period-label = Period
goals-loading-alignment = Loading alignment tree...
goals-objectives-list-label = Objectives
goals-objectives-table-label = Objectives table
goals-views-label = Views
goals-details-label = Objective details
goals-col-objective = Objective
goals-col-owner = Owner
goals-col-progress = Progress
goals-col-status = Status
goals-col-key-results = Key Results
goals-col-actions = Actions
goals-runs-pause = Pause
goals-runs-resume = Resume
goals-runs-stop = Stop
goals-runs-empty = No goal runs yet. Runs are created by the agent and the API.
goals-runs-load-failed = Could not load goal runs.
goals-runs-objective = Objective
goals-runs-action-failed = Could not update the goal run.
goals-runs-paused = Goal run paused.
goals-runs-resumed = Goal run resumed.
goals-runs-stopped = Goal run stopped.
goals-runs-updated = Goal run updated.
goals-objective-created = Objective created.
goals-objective-create-failed = Could not create the objective.
goals-objective-updated = Objective updated.
goals-objective-update-failed = Could not update the objective.
goals-objective-deleted = Objective deleted.
goals-objective-delete-failed = Could not delete the objective.
goals-key-result-added = Key result added.
goals-key-result-add-failed = Could not add the key result.

# #3250 — Goals period registry and cycle rollover.
goals-period-title = Periods
goals-period-custom = Custom period
goals-period-rolling = Rolling window
goals-period-key = Key
goals-period-field-label = Label
goals-period-start = Start date
goals-period-end = End date
goals-period-timezone = Time zone
goals-period-current = Current period
goals-period-next = Next window
goals-period-create = Create period
goals-period-edit = Edit period
goals-period-save = Save period
goals-period-roll = Roll cycle
goals-period-roll-preview = Preview rollover
goals-period-roll-confirm = Confirm rollover
goals-period-roll-to = Target period
goals-period-roll-carry = Carry objective
goals-period-roll-carried = Carried
goals-period-roll-already-carried = Already carried
goals-period-roll-skipped-not-opted-in = Not selected
goals-period-roll-skipped-archived = Archived
goals-period-roll-skipped-not-in-period = Not in this period
goals-period-error-overlap = This range overlaps { $period }
goals-period-error-range = The end date must be after the start date
goals-period-error-key = The key is invalid or already in use
goals-period-error-immutable = The period key cannot be changed
goals-period-error-timezone = Unknown time zone
goals-period-error-rule = Unknown rolling rule

# #3252 — AI suggestions: dry-run LLM drafts and the typed refusals the API
# returns as machine codes. The Goals UI maps `code` to these keys.
goals-ai-title = AI suggestions
goals-ai-dry-run = Draft only. Nothing is created until you accept a suggestion.
goals-ai-source = Suggested by { $model }
goals-ai-duplicates-filtered = { $count } suggestions matched objectives you already track and were hidden.
goals-ai-error-not-configured = AI suggestions are not configured for this workspace.
goals-ai-error-timeout = The AI provider took too long to answer. Try again.
goals-ai-error-invalid-output = The AI answer was not usable. Try again.
goals-ai-error-rate-limited = Too many AI requests. Wait a moment and try again.
goals-ai-error-provider = The AI provider is unavailable right now.

# #3227 — Goals autopilot markers (key results and goal runs).
# Keys used by botui/ui/suite/goals (badge, legend, run filter). The state
# names mirror the goal-run API; { $... } placeholders are filled by
# gbT(key, fallback, params).

goals-autopilot-label = Autopilot
goals-autopilot-legend-title = Autopilot states
goals-autopilot-legend-hint = The state comes from the goal-run API: status, reason, failures and last output.
goals-autopilot-binding-note = A key result without a run stays manual.
goals-autopilot-state-manual = Manual
goals-autopilot-state-running = Running
goals-autopilot-state-paused = Paused
goals-autopilot-state-failed = Failed
goals-autopilot-state-done = Done
goals-autopilot-manual-hint = Human check-ins only.
goals-autopilot-running-hint = AutoTask bound and executing.
goals-autopilot-paused-hint = Paused by the owner, a failure budget or a kill switch.
goals-autopilot-failed-hint = The last run failed or the program is stale.
goals-autopilot-done-hint = Target reached.
goals-autopilot-a11y = Autopilot: { $state }
goals-autopilot-open-runs = Open in the Runs tab
goals-autopilot-api-status = API status: { $status }
goals-autopilot-last-run = Last run: { $when }
goals-autopilot-failure-count = Failures: { $count }
goals-autopilot-failure-ratio = Failures: { $count } of { $max }
goals-autopilot-program-none = Metric source
goals-autopilot-reason-owner = Paused by the owner
goals-autopilot-reason-failure = Paused after repeated failures
goals-autopilot-reason-archived = Paused because the objective is archived
goals-autopilot-reason-budget = Paused at the checkpoint budget
goals-autopilot-reason-stopped = Run stopped
goals-autopilot-reason-generic = Reason: { $reason }
goals-autopilot-unknown = Unknown run status: { $status }
goals-autopilot-objective-summary = Autopilot: { $states }
goals-autopilot-filter-label = Filtered by key result: { $title }
goals-autopilot-filter-empty = No run feeds this key result yet.
goals-autopilot-filter-clear = Clear filter
goals-autopilot-filter-applied = Runs filtered by this key result.
goals-autopilot-last-output = Last output: { $text }

# #3251 — goals organization hierarchy (company/department/team/individual).
# Keys used by botui/ui/suite/goals: the level field of the objective forms,
# the header level filter and the four by-level sections.
goals-level-label = Level
goals-level-all = All levels
goals-level-company = Company
goals-level-department = Department
goals-level-team = Team
goals-level-individual = Individual
goals-level-unknown = Unknown level
goals-level-help-company = Aligned with the whole organization. It cannot carry a department or a team.
goals-level-help-department = Belongs to one department. A team must not be set.
goals-level-help-team = Belongs to one department and one team.
goals-level-help-individual = Personal objective. The units are optional context.
goals-level-empty-company = No company objectives yet.
goals-level-empty-department = No department objectives yet.
goals-level-empty-team = No team objectives yet.
goals-level-empty-individual = No individual objectives yet.
goals-level-empty-hint = Clear the level filter or create an objective at this level.
goals-level-filter-applied = Objectives filtered by { $level }.
goals-level-filter-cleared = Showing objectives of every level.
goals-level-field-department = Department
goals-level-field-team = Team
goals-level-unit-hint = Paste the id from your organization directory. A company objective carries no unit.
goals-level-units-label = Units
goals-level-error-unit-required = This level needs its unit: a department, and for team objectives also the team.
goals-level-error-unit-not-allowed = This level cannot carry a department or a team.
goals-level-error-unknown = That hierarchy level is not one of the four levels.
goals-level-error-cross-level = The parent objective accepts a different level.
goals-level-error-cross-department = The parent objective belongs to another department.
goals-level-error-cross-team = The parent objective belongs to another team.
goals-level-error-cross-owner = The parent objective belongs to another owner.
goals-level-error-generic = The hierarchy change was refused.
goals-hierarchy-region = Hierarchy
goals-hierarchy-loading = Loading hierarchy…
goals-hierarchy-loaded = Hierarchy loaded: { $count } objectives.
goals-hierarchy-unavailable = Hierarchy unavailable.
goals-hierarchy-unavailable-hint = The hierarchy could not be loaded. Check the service and try again.
goals-hierarchy-retry = Try again
goals-hierarchy-no-objectives = This hierarchy has no objectives yet.
goals-hierarchy-node-label = { $title }, { $status }, { $level }, score { $score }%
goals-alignment-list = Alignment list
goals-alignment-list-hint = Every objective in the forest, in tree order.
goals-objectives-load-failed = Objectives could not be loaded.
goals-period-all = All periods
goals-objective-title-required = An objective needs a title.
goals-objective-form-edit = Edit objective
goals-objective-title-field = Title
goals-objective-description-field = Description
goals-objective-save = Save objective
goals-objective-cancel = Cancel

# #3213 — chat delivery of a Goals alert. Placeholders: title, status, link.
goals-alert-chat = ⚠ Goal alert: { $title } is { $status }. Open in Goals: { $link }

# #3213 — in-app Goals alerts (badge, list, open, close).
goals-alerts-title = Alerts
goals-alerts-count = Alerts ({ $count })
goals-alerts-empty = No open alerts.
goals-alerts-open = Open goal
goals-alerts-close = Close alerts
# #3228 — Runs-tab AutoTask authoring wizard.
goals-autotask-title = Author an AutoTask
goals-autotask-hint = Choose a key result and describe the task in plain language. Review the generated BASIC program before approval; nothing is saved until then.
goals-autotask-objective = Objective
goals-autotask-key-result = Key result
goals-autotask-description = Describe what the task should do
goals-autotask-program = BASIC program
goals-autotask-program-hint = The generated BASIC source will appear on the consent card for review.
goals-autotask-draft = Generate draft
goals-autotask-no-objectives = Create an objective and key result before authoring an AutoTask.
goals-autotask-pick-objective = Choose an objective
goals-autotask-pick-key-result = Choose a key result
goals-autotask-error = The draft could not be created. Check your permission and try again.
goals-autotask-working = Creating a reviewable draft…

# #3328 — Business Plan view inside Goals.
goals-business-plan = Business Plan
goals-business-plan-hint = The current company plan, versioned by language.
goals-language = Language
goals-business-plan-empty = No business plan yet.
goals-business-plan-title = Title
goals-business-plan-text = Plan text
goals-business-plan-history = Versions
goals-business-plan-load-failed = Could not load the business plan.
goals-business-plan-title-required = A title is required.
goals-business-plan-saved = Business plan saved.
goals-business-plan-save-failed = Could not save the business plan.

# #3362 — audit fixes
goals-stats-error = Could not load the goal metrics.

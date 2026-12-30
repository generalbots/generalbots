# General Bots - Drive, lists, people, player, settings and workspace labels (#2087)
# Keys asked for by those suite apps that the catalog did not define yet.

drive-new-bot = New Bot
drive-upload-folder = Upload folder
drive-folder-unsupported = Folder upload isn't supported in this browser — use Upload to select files.
drive-take-photo = Take photo
drive-camera-permission-title = Use camera
drive-camera-permission-explainer = General Bots will ask for camera access so you can take a photo and upload it to this folder. Your browser controls the permission.
lists-title = Marketing Lists
cancel = Cancel
save = Save
player-previous = Previous
player-play = Play
player-next = Next
player-volume = Volume
settings-shared-links = Shared Links
workspace-members = Members
workspace-members-loading = Loading members...
workspace-members-empty-title = No members yet
workspace-members-empty-desc = Invite people to collaborate in this workspace.
workspace-members-restricted-title = Membership is restricted
workspace-members-restricted-desc = Your role cannot view the members of this workspace.
workspace-members-unavailable-title = Members are unavailable
workspace-members-unavailable-desc = The member list could not be loaded.

# ---- #2303: app logic i18n (tax/fraud/vision/minutes/brazil/timeclock/plan/docs) ----
tax-empty-nfe = No NF-e found
tax-empty-nfse = No NFS-e found
tax-empty-cte = No CT-e found
tax-nfe-issued = NF-e issued successfully
tax-nfe-pending = NF-e saved as pending — authorization is unavailable in this build
tax-nfe-invalid-response = The server did not confirm the NF-e
tax-nfse-issued = NFS-e issued successfully
tax-cte-issued = CT-e issued successfully
tax-error-emit-nfe = Error issuing NF-e
tax-error-emit-nfse = Error issuing NFS-e
tax-error-emit-cte = Error issuing CT-e
tax-sped-contributions = Contributions
tax-sped-fiscal = Fiscal
fraud-status-approved = Approved
fraud-status-review = Review
fraud-status-blocked = Blocked
fraud-empty-transactions = No transactions found
fraud-empty-rules = No rules configured
fraud-error-update-rule = Error updating rule
fraud-rule-deleted = Rule deleted
fraud-error-delete-rule = Error deleting rule
fraud-empty-blocklist = Blocklist is empty
fraud-item-removed = Item removed from list
fraud-error-remove-item = Error removing item
fraud-error-refresh-blocklist = Item removed, but the blocklist could not be refreshed
fraud-empty-reports = No reports generated
fraud-error-download-report = Error downloading report
fraud-name-condition-required = Name and condition are required
fraud-rule-saved = Rule saved successfully
fraud-error-save-rule = Error saving rule
fraud-value-required = Value is required
fraud-item-added-blocklist = Item added to blocklist
fraud-error-add-item = Error adding item
fraud-report-generated = Report generated successfully
fraud-error-generate-report = Error generating report
fraud-new-rule = New Rule
minutes-loading-upcoming = Loading upcoming meetings…
brazil-loading-overview = Loading overview…
vision-invalid-file-type = Invalid file type
vision-file-too-large = File too large (max. 10MB)
timeclock-open-entry-exists = There is already an open clock-in
timeclock-no-open-entry = No open clock-in
timeclock-break-open = There is already an open break
timeclock-no-open-break = No open break
timeclock-break-ended = Break already ended
plan-confirm-delete-task = Delete task?
plan-import-success = Plan imported with {count} task(s).
plan-invalid-file = Invalid plan file.
docs-spellcheck-title = Spell check
docs-spellcheck-checking = Checking…
docs-spellcheck-error = Error checking spelling
docs-spellcheck-none = No corrections found.
docs-spellcheck-all-applied = All corrections applied.
docs-spellcheck-accept = Accept
docs-spellcheck-not-found = Text not found in document.

# semantic i18n key (#2542)
tax-errors-label = Errors

# semantic i18n key (#2542)
tax-cte-documents-title = Transport Documents (CT-e)

# semantic i18n key (#2542)
tax-cfop-label = CFOP

# semantic i18n key (#2542)
tax-products-label = Products

# semantic i18n key (#2542)
tax-sender-label = Sender

# semantic i18n key (#2542)
tax-origin-city-label = Origin City

# semantic i18n key (#2542)
tax-destination-city-label = Destination City

# semantic i18n key (#2542)
tax-weight-kg-label = Weight (kg)

# semantic i18n key (#2542)
tax-mode-label = Mode

# semantic i18n key (#2542)
minutes-title = Meeting Minutes

# semantic i18n key (#2542)
minutes-action-signature = Signature

# semantic i18n key (#2542)
minutes-tab-live = In progress

# semantic i18n key (#2542)
minutes-tab-documents = Minutes

# semantic i18n key (#2542)
minutes-tab-signatures = Signatures

# semantic i18n key (#2542)
minutes-label-date = Date

# semantic i18n key (#2542)
minutes-label-location = Location

# semantic i18n key (#2542)
minutes-label-deadline = Deadline

# semantic i18n key (#2542)
minutes-label-participant = Participant

# semantic i18n key (#2542)
minutes-status-confirmed = Confirmed

# semantic i18n key (#2542)
minutes-status-declined = Declined

# semantic i18n key (#2542)
minutes-status-tentative = Maybe

# semantic i18n key (#2542)
minutes-action-register = Register

# semantic i18n key (#2542)
minutes-editor-title = Minutes editor

# semantic i18n key (#2542)
minutes-option-summary = Summary

# semantic i18n key (#2542)
minutes-digital-signature-title = Digital signature

# semantic i18n key (#2542)
minutes-label-document-id = Document ID

# semantic i18n key (#2542)
minutes-label-signer = Signer

# semantic i18n key (#2542)
minutes-action-sign = Sign

# semantic i18n key (#2542)
lists-search-placeholder = Search lists...
lists-name-placeholder = e.g., Active Customers
lists-query-placeholder = e.g., status = 'active' AND country = 'US'
lists-add-member-placeholder = Search contacts to add...

# semantic i18n key (#2542)
tax-placeholder-razao-cnpj = Company name or CNPJ
tax-placeholder-cfop-example = e.g. 5102
tax-placeholder-description = Description
tax-placeholder-value-brl = Amount (R$)
tax-placeholder-zero = 0
tax-placeholder-zero-decimal = 0.00
tax-placeholder-service-description = Description of service provided
tax-placeholder-service-code-example = e.g. 17.02
tax-placeholder-city-uf = City - State

# semantic i18n key (#2542)
minutes-placeholder-location = Room or link
minutes-placeholder-meeting-id = Meeting UUID
minutes-placeholder-participant = Name or email
minutes-placeholder-document-id = Document UUID
# semantic i18n key (#2542) — fraud app UI
fraud-add-rule = + New Rule
fraud-blocked-today = Blocked Today
fraud-review-queue = Review Queue
fraud-transactions-analyzed = Transactions Analyzed
fraud-tab-transactions = Transactions
fraud-tab-reports = Reports
fraud-transactions-heading = Transactions
fraud-filter-all-statuses = All statuses
fraud-rules-heading = Detection Rules
fraud-blocklist-heading = Blocklist
fraud-reports-heading = Reports
fraud-generate-report = Generate Report
fraud-rule-name-label = Rule Name
fraud-condition-label = Condition
fraud-action-label = Action
fraud-action-review = Review
fraud-priority-low = Low
fraud-priority-medium = Medium
fraud-priority-high = High
fraud-blocklist-add-title = Add to Blocklist
fraud-blocklist-type-phone = Phone
fraud-value-label = Value
fraud-add-to-blocklist = Add
fraud-rule-name-placeholder = e.g., High suspicious amount
fraud-condition-placeholder = e.g., amount > 10000 AND country != 'BR'
fraud-blocklist-value-placeholder = e.g., user@email.com
fraud-blocklist-reason-placeholder = e.g., Confirmed fraud
fraud-col-id = ID
fraud-col-value = Value
fraud-col-risk = Risk
fraud-col-status = Status
fraud-col-date = Date
fraud-col-name = Name
fraud-col-condition = Condition
fraud-col-action = Action
fraud-col-priority = Priority
fraud-col-active = Active
fraud-col-actions = Actions
fraud-col-type = Type
fraud-remove = Remove
fraud-col-period = Period
fraud-col-transactions = Transactions
fraud-col-blocked = Blocked
fraud-col-review = Review
fraud-col-false-positive = False Positive

# Chat header / app chrome (#2542)
docs-bibliography-title = Bibliography
docs-citations-empty = No citations
docs-footnotes-empty = No footnotes
docs-page-x-of-y = Page X of Y
docs-toc-empty = No headings found.
tax-emit = Issue

drive-upload-queue-body = {count} upload(s) did not finish. Retry?
drive-upload-queue-retry = Retry
drive-upload-queue-discard = Discard
drive-upload-queue-recovered = Uploaded {count} recovered file(s)

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
lists-state-empty-title = No lists yet
lists-state-empty-desc = A list groups contacts or companies so you can target them together.
lists-state-empty-action = Create your first list
minutes-state-empty-title = No meetings scheduled
minutes-state-empty-desc = Schedule a meeting and the transcript, summary and actions land here.

tax-sped-generate = Generate
tax-sped-readonly-status = Read-only records
tax-sped-readonly-reason = This server only lists SPED periods (GET /api/tax/sped); it has no route to generate or download the file.
tax-sped-no-periods = No SPED period recorded — this server cannot generate the file.
tax-sped-auth-error = SPED records unavailable: sign in with permission to read tax data (HTTP {status}).
tax-sped-endpoint-error = SPED records unavailable: the server has no working SPED list route (HTTP {status}).
tax-sped-last-period = Last period {period}: {status} — generation not supported.
tax-sped-status-unknown = Unknown status
vision-analysis-unavailable = Analysis is unavailable: no vision model is installed.
fraud-no-report-data = No report data available

# --- #3377 Minutes embedded in Meet meeting details ---
minutes-meeting-heading = Minutes
minutes-meeting-attendees = Attendees
minutes-meeting-decisions = Notes and decisions
minutes-meeting-actions = Actions (owner, due date)
minutes-meeting-signatures = Signatures
minutes-meeting-open = Open Minutes
minutes-meeting-search = Search minutes
minutes-meeting-empty-attendees = No attendee recorded.
minutes-meeting-empty-decisions = No minutes or decision linked.
minutes-meeting-empty-actions = No action linked.
minutes-meeting-empty-signatures = No signature recorded.
minutes-meeting-not-found = Meeting not found:
minutes-meeting-invalid = Invalid meeting:
minutes-decision-label = Decision
minutes-decision-placeholder = What was decided?
minutes-decision-context = Context (optional)
minutes-decision-save = Record decision
minutes-followup-label = Follow-up
minutes-followup-placeholder = What must be done?
minutes-followup-owner = Owner
minutes-followup-owner-placeholder = Name or email
minutes-followup-due = Due date
minutes-followup-priority = Priority
minutes-followup-save = Assign follow-up
minutes-priority-low = Low
minutes-priority-medium = Medium
minutes-priority-high = High
minutes-priority-critical = Critical
minutes-inline-saving = Saving…
minutes-inline-saved = Saved.
minutes-inline-error = Could not save. Try again.

# #3504-#3509 — paragraph preview, filmstrip, paper actions, task move, KR panel, project status
plan-move-status-detail = Move to {status}
plan-move-date-detail = Move dates: start {start}, end {end}
plan-move-preview = Preview: {task}
plan-move-not-saved = not saved yet
plan-move-affected = Linked tasks affected: {list}
plan-move-blockers = Still blocked by: {list}
plan-move-no-deps = No linked task changes with this move.
plan-saving = Saving…
plan-move-chat = What changes if I move this task?
plan-move-context = Plan {plan} · task {task} · proposed change {change} (not saved)
plan-move-context-none = none
plan-move-question = What changes if I move this task? Name the linked tasks and dates that move with it.
plan-move-placeholder = Ask about this task or the proposed move
plan-move-lost = The task changed, so the draft was not created.
plan-move-chat-short = Move impact
plan-move-rejected = The server rejected the move. The previous placement was restored; retry or cancel.

# #3992 — Gantt timeline headers, failure recovery and accessible bar labels
plan-gantt-timeline = Timeline
plan-gantt-render-failed = The timeline could not be drawn. The previous view is still shown.
plan-gantt-retry = Retry
plan-gantt-bar-label = {task} · {start} to {end} · {status}

# --- #3515-#3522 entity review, triage, composer and evidence surfaces ---
entity-chat-title = Assistant
entity-chat-help-only = Help only
entity-chat-remove-context = Remove context
entity-chat-question = Question
entity-chat-placeholder = Ask about this…
entity-chat-not-sent = Nothing is sent automatically.
entity-chat-draft-saved = Draft saved to Chat. Review it before sending.
entity-chat-context-line = Context: {context}
entity-chat-access-denied = This reference is no longer available to you.
entity-chat-empty = Write a question before opening Chat.
jukebox-now-playing = NOW PLAYING
jukebox-paused = PAUSED
jukebox-now-playing-none = NOT PLAYING
jukebox-buffering = BUFFERING
jukebox-loading-track = LOADING
jukebox-retry = RETRY
jukebox-volume = VOLUME
jukebox-station = Station
jukebox-assistant-question = Suggest a station for this activity
vision-tab-ocr = OCR
vision-tab-objects = Object detection
vision-tab-damage = Damage analysis
vision-upload-formats = Supports JPG, PNG and WEBP (max. 10 MB)
vision-uploaded-image = Uploaded image
vision-history-heading = History
vision-status-idle = Waiting for an image
vision-status-checking = Checking
vision-status-completed = Analysis completed
vision-status-empty = No findings reported
vision-status-unavailable = Analysis unavailable
vision-status-failed = Analysis failed
vision-item-label = Finding {index}
vision-confidence-unavailable = n/a
vision-region = Region
vision-retry = Retry analysis
vision-analyzing = Analyzing image…
vision-read-failed = Could not read the image
vision-analysis-failed = Analysis failed
vision-result-count = result(s)
vision-analysis-mode = Mode
vision-assistant-question = Explain this analysis mode
vision-status-unsupported = Not supported by this server
vision-status-rejected = Not a recognised image
vision-status-unknown = Not recorded
vision-evidence-heading = Verifiable evidence
vision-evidence-empty = No verifiable evidence was recorded for this run.
vision-evidence-sha256 = SHA-256
vision-evidence-bytes = Size
vision-evidence-dimensions = Dimensions
vision-evidence-declared-type = Declared type
vision-evidence-detected-type = Detected type
vision-evidence-engine = Recognition engine
vision-evidence-engine-none = None connected
vision-evidence-unavailable = Not recorded
vision-evidence-file-match = File match
vision-evidence-matches = Matches the selected file
vision-evidence-mismatch = Does not match the selected file
vision-evidence-not-compared = Not compared
vision-evidence-filename = File
vision-evidence-recorded-at = Recorded
vision-evidence-raw = Server record
vision-explanation-unsupported = No recognition engine is connected to this tab. The digest, size and dimensions below are the only verified facts; nothing was recognised.
vision-explanation-rejected = The uploaded bytes are not a PNG, JPEG, GIF or WEBP image. No analysis was attempted.
vision-explanation-unavailable = The vision service is unavailable. Nothing was analysed; the evidence below describes the file the server received.
vision-explanation-failed = The request failed before an answer was recorded. The evidence below describes the file the server received.
vision-explanation-completed = A recognition engine recorded this run. Only the evidence fields below are treated as facts.
vision-explanation-legacy = This record predates verifiable evidence. Its old label and confidence were not produced by a recognition engine, so they are not displayed.
vision-review-heading = Review
vision-review-hint = Select a run to see what was recorded.
vision-history-search-label = Find a scan
vision-history-search-placeholder = Find by filename
vision-review-empty = No analysis runs recorded yet.
vision-review-recorded = Recorded run
vision-review-back = Back to upload
vision-choose-image = Choose image
vision-open-from-drive = Open from Drive
vision-alt-tab = Write alternative text
vision-alt-heading = Alternative text
vision-alt-purpose = Turn this photo into a short text a reader can hear; review and edit it before copying.
vision-alt-guidance = Name what matters and avoid repeating nearby caption text. Do not claim brands, prices or conditions you cannot see.
vision-alt-style-label = Length
vision-alt-style-concise = Concise description
vision-alt-style-detailed = Longer caption
vision-alt-language-label = Language
vision-alt-language-english = English
vision-alt-language-portuguese = Portuguese (Brazil)
vision-alt-language-spanish = Spanish
vision-alt-language-note = Only English is available for drafts; the caption service cannot write other languages yet.
vision-alt-suggest = Suggest draft
vision-alt-suggesting = Writing a draft…
vision-alt-editable = Review and edit it before copying.
vision-alt-backend = Draft by {engine}
vision-alt-placeholder = Write or edit the alternative text here.
vision-alt-copy = Copy alternative text
vision-alt-copied = Alternative text copied
vision-alt-empty-copy = Write some text first.
vision-alt-manual = Write the alternative text yourself; nothing will be published.
vision-alt-failed = The draft could not be written. Your text was kept.
vision-alt-compare = A new draft arrived. Compare it with your text before replacing it.
vision-alt-compare-preview = Draft to compare:
vision-alt-use-suggestion = Use the draft
vision-alt-keep-mine = Keep mine
vision-alt-decorative = This image is decorative
vision-alt-decorative-hint = A decorative image needs no description; copying it copies an empty value on purpose.
vision-alt-decorative-copied = Empty alternative text copied
vision-alt-unsupported-language = Choose English: the caption service cannot write in that language yet.
vision-alt-source-changed = The image changed while a draft was pending; the old draft was discarded.
fraud-review-queue-heading = Review queue
fraud-select-flagged = Select a flagged transaction to review its reason and history.
fraud-evidence-unavailable = Unavailable
fraud-age-minutes = {count} min
fraud-age-hours = {count} h
fraud-age-days = {count} d
fraud-review-state-pending = Pending review
fraud-review-state-approved = Approved
fraud-review-state-blocked = Blocked
fraud-review-state-dismissed = Dismissed
fraud-queue-count = {count} awaiting review
fraud-queue-empty-count = Nothing awaiting review
fraud-queue-empty = No flagged transactions.
fraud-queue-error-count = Signals unavailable
fraud-queue-error = Signals are unavailable. Flagged transactions could not be loaded.
fraud-access-denied = You do not have permission to view this fraud data.
fraud-access-denied-desc = Ask an administrator for fraud access, then try again.
fraud-transaction = Transaction
fraud-history-heading = Decision history
fraud-event-missing = This review is no longer available.
fraud-review-detail-heading = Flagged transaction
fraud-rule-triggered = Rule triggered
fraud-rule-version = Rule version
fraud-flagged-at = Flagged at
fraud-risk-score = Risk score
fraud-action-taken = Action taken
fraud-decision-reason-label = Decision reason
fraud-readonly-notice = This review is read-only for your role.
fraud-decision-approve = Approve
fraud-decision-block = Block
fraud-decision-dismiss = Dismiss
fraud-consequence-hint = Choose a disposition to see its consequence.
fraud-consequence-approve = Releases the transaction; it leaves the review queue.
fraud-consequence-block = Blocks the transaction and keeps it in the queue for audit.
fraud-consequence-dismiss = Closes the review as a false positive and records the reason.
fraud-restricted-note = Only the documented rule and decision context are shown here. Personal and financial details stay in the transaction record.
fraud-reason-required = Record a reason before confirming a disposition.
fraud-conflict = Another reviewer changed this decision. Reload before acting again.
fraud-workflow-stage = Review stage
fraud-assistant-question = Explain the review procedure for this stage
fraud-decision-reason-placeholder = Why is this the right disposition?
tax-document-type = Document type
tax-reporting-period = Reporting period
tax-validation-summary-title = Fix these fields before submitting
tax-error-required = Required
tax-error-cfop-format = Use four digits
tax-error-products = Add at least one product with a description and value
tax-error-amount = Enter a value greater than zero
tax-error-weight = Enter a weight greater than zero
tax-value-label = Value
tax-weight-label = Weight
tax-state-checking = Checking the document
tax-state-submitting = Submitting the document
tax-state-accepted = Document accepted
tax-state-pending = Document pending authorization
tax-state-rejected = Document rejected
tax-state-downloadable = Document available for download
tax-check-status = Check status before resubmitting
tax-assistant-question = Explain this validation category
tickets-context-none = Not set
tickets-context-priority = Priority
tickets-context-owner = Owner
tickets-context-unassigned = Unassigned
tickets-context-due = Next due
tickets-context-sla = SLA state
tickets-context-state = State
tickets-context-case = Case
tickets-summarize-handoff = Summarize this case for handoff
tickets-handoff-question = Summarize this case for handoff. Exclude internal notes unless I confirm they are shareable.
tickets-mode-reply = Reply to requester
tickets-mode-note = Internal note
tickets-audience-internal = Internal note — not delivered to the requester
tickets-audience-reply = Reply — visible to the requester
tickets-note-placeholder = Write an internal note…
tickets-reply-placeholder = Write a reply to the requester…
tickets-sla-queue = SLA queue
tickets-sla-queue-hint = Breached and at-risk cases first. Open a case to reply in the pane.
tickets-sla-refresh = Refresh
tickets-queue-label = SLA queue
tickets-queue-all = All
tickets-queue-breached = Breached
tickets-queue-at-risk = At risk
tickets-queue-on-track = On track
tickets-queue-empty = Nothing in this queue
tickets-queue-response-due = Response due
tickets-queue-resolution-due = Resolution due
tickets-queue-due-now = Due now
tickets-queue-under-minute-left = Less than 1 minute left
tickets-queue-under-minute-late = Less than 1 minute overdue
tickets-queue-assigned = Assigned
tickets-send-reply = Send reply
tickets-save-note = Save note
tickets-saving = Saving…
tickets-reply-failed = Could not save the reply
tickets-reply-refresh-failed = Reply saved. Refresh the ticket to see it.
tickets-reply-uncertain = Could not confirm the reply. Your text is kept; send again to check.
social-inline-title = Write in this community
social-destination = Destination
social-audience = Audience
social-attach = Attach
social-attach-unavailable = Attachments are not supported by this server.
social-draft-restored = Draft restored
social-draft-empty = No draft yet
social-draft-saving = Saved locally
social-publish-denied = You no longer have permission to publish here.
social-content-required = Write something before publishing.
social-publishing = Publishing…
social-published = Published.
social-published-other = Published to {community}. Your current draft is untouched.
social-publish-failed = Could not publish. Your text is still here.
social-publish-failed-other = Could not publish to {community}. Your current draft is untouched.
social-publish = Publish
social-preview = Preview
social-assistant-question = Help refine this post
video-event-timeline = Event timeline
video-return-live = Return to live
video-state-live = Live
video-state-recorded = Recorded
video-state-offline = Offline
video-state-stale = Stale
video-no-confirmed-frame = No confirmed frame
video-last-confirmed = Last confirmed
video-timeline-no-events = No events recorded for this camera.
video-playback-unavailable = Recorded playback is unavailable for this time.
video-timeline-selected = Selected event at {time}
video-timeline-live = Showing the live edge. Choose an event to review the recording.
video-timeline-recorded = Showing recorded events for this camera.
video-connection-state = Connection state
video-assistant-question = Explain the playback controls and connection state

# #3479 — editable audience membership.
lists-unnamed = List
lists-members-title = Members
lists-members-search-label = Search members
lists-members-search-placeholder = Search this list by name or e-mail
lists-members-filters = Filters
lists-members-filter-all = All
lists-members-filter-subscribed = Subscribed
lists-members-filter-unsubscribed = Unsubscribed
lists-members-chip-query = Search: {query}
lists-members-count = {shown} shown · {unique} unique members
lists-members-undo = Undo ({count})
lists-members-ask = Ask why
lists-members-hint = Removing somebody from this list keeps their contact record and their other lists.
lists-members-no-match = No member matches this filter.
lists-members-empty = No members yet. Add contacts from the picker below.
lists-members-select = Select {name}
lists-members-subscribed = Subscribed
lists-members-unsubscribed = Unsubscribed
lists-members-remove-title = Remove from this list only; the contact stays
lists-members-remove = Remove from list
lists-members-remove-selected = Remove selected
lists-members-picker-title = Add contacts
lists-members-picker-label = Search contacts
lists-members-picker-placeholder = Search contacts by name or e-mail
lists-members-picker-empty = Type at least two characters to search contacts.
lists-members-already = Already in list
lists-members-add-selected = Add selected
lists-members-load-failed = Could not load this audience: {reason}
lists-members-change-failed = Could not update membership: {reason}
lists-members-undo-failed = Could not undo that change: {reason}
lists-members-add-failed = Could not add that contact: {reason}
lists-members-loading = Loading members…
lists-members-access = You no longer have access to this audience.
lists-members-fact-members = Members: {count}
lists-members-fact-selected = Selected: {count}
lists-members-fact-rule = Rule: {rule}
lists-members-question = Explain why this audience changed.
lists-import-preview-title = Preview
lists-import-preview-count = {valid} ready · {duplicates} duplicates · {invalid} invalid
lists-import-more = +{count} more
lists-import-invalid = Invalid rows ({count})
lists-import-line = Line {line}: no valid e-mail
lists-import-duplicates = Duplicates ({count})
lists-import-dup-file = repeated in the file
lists-import-dup-list = already in this list
lists-import-run = Import {count} rows
lists-import-result-title = Import result
lists-import-result = {imported} imported · {failed} failed · {unique} unique members
lists-import-retry = Retry failed rows
lists-import-read-failed = Could not read that file.

# ---------------------------------------------------------------------------
# #3533-#3547 utility app interaction improvements
# ---------------------------------------------------------------------------
minutes-live-notes = Live notes
minutes-live-notes-placeholder = Write notes for this meeting. Select a line to turn it into a decision or follow-up.
minutes-to-decision = Turn selection into decision
minutes-to-followup = Turn selection into follow-up
minutes-draft-followups = Draft follow-ups in Chat
minutes-draft-followups-question = Draft follow-up actions from this selected portion of the minutes. Require my approval before creating any task or sending anything.
minutes-followups-context = Minutes selection: {text}
minutes-notes-saved = Draft saved on this device.
minutes-notes-storage = Could not save the draft on this device.
minutes-select-line = Select a line in the live notes first.
minutes-convert-unavailable = The decision form is not available here.
minutes-converted-decision = Selection copied into the decision draft. Review it before recording.
minutes-converted-followup = Selection copied into the follow-up draft. Review owner and due date before assigning.
minutes-convert-replace-confirm = This form already has a draft. Replace it with the selected text? Choose Cancel to keep editing the current draft.
minutes-convert-kept = Draft kept. The selection was not applied.
minutes-convert-replaced = Draft replaced with the selection. Undo restores the previous values.
minutes-convert-undone = Previous draft restored.
minutes-convert-undo = Undo
minutes-chat-unavailable = Chat is not available here. Open Chat from the desktop to draft follow-ups.

# --- #3520 JukeBox transport labels ---
jukebox-chat-unavailable = Chat is unavailable right now. Open Chat from the desktop and try again.
jukebox-play = PLAY
jukebox-play-toggle-label = Play or pause the instrumental station
jukebox-queue-count = {count} READY
jukebox-queue-playing = PLAY
jukebox-queue-queued = QUEUE
jukebox-queue-ready = READY
jukebox-queue-rendering = RENDER
jukebox-status-offline = OFFLINE
jukebox-engine-unavailable-title = ENGINE UNAVAILABLE
jukebox-engine-unavailable-detail = Music generation is not configured. Press Retry when the engine is ready.
jukebox-engine-unavailable-message = The music engine is unavailable. Your station is preserved; retry when it is ready.
jukebox-status-online = ACE READY
jukebox-stop = STOP
jukebox-stop-label = Stop the instrumental station
jukebox-tune = TUNE {station}
jukebox-volume-down = Lower volume
jukebox-volume-up = Raise volume

# --- #3520 JukeBox station preview ---
jukebox-chat-context = Selected station: {station}. Supported stations: {stations}.
jukebox-no-track = The engine returned no track. Press retry.
jukebox-press-play-station = PRESS PLAY TO START {station}
jukebox-preview-differs = Preview: {station}. {playing} keeps playing until you tune.
jukebox-preview-ready = Preview: {station}. Press play to start this station.
jukebox-retrying = RETRYING {station} STATION
jukebox-stopped = STOPPED
jukebox-stopped-resume = STOPPED · PRESS PLAY TO RESUME
jukebox-tuning = TUNING {station} STATION
# #3998 — offline photographed-table review and selected-row export.
vision-table-extract = Extract table
vision-table-back = Back to analysis
vision-table-review-title = Reviewed table
vision-table-title = Page {page}, table {table}
vision-table-extracting = Extracting table…
vision-table-unavailable = Table extraction is unavailable.
vision-table-local-note = Edits and selections stay in this browser until you export.
vision-table-selected-count = {count} data row(s) selected
vision-table-undo = Undo
vision-table-split = Split cell
vision-table-merge = Merge right
vision-table-header = Use row as header
vision-table-copy = Copy selected
vision-table-export = Export selected rows
vision-table-view-grid = Grid
vision-table-view-source = Source
vision-table-cell-label = Row {row}, column {column}
vision-table-select-row = Select row {row}
vision-table-inferred = Some cell boundaries were inferred; review them before export.
vision-table-original = Original extraction
vision-table-copied = Selected rows copied.
vision-table-copy-failed = Could not copy selected rows.
vision-table-exported = Selected rows exported as UTF-8 CSV.
vision-table-updated = Table review updated.
vision-table-no-table = No structured table was returned
vision-table-text-fallback = The original text is preserved below; export is unavailable until a table is detected.

# #4062 — human inspection record for a damaged delivery.
vision-inspect-title = Inspection
vision-inspect-start = Start inspection
vision-inspect-resume = Resume draft
vision-inspect-empty = No inspection draft yet.
vision-inspect-reference = Reference
vision-inspect-reference-placeholder = Delivery or order reference
vision-inspect-add-view = Add a reference
vision-inspect-observation = Observation
vision-inspect-mark = Mark
vision-inspect-observation-placeholder = Describe only what you can see
vision-inspect-add-observation = Add observation
vision-inspect-report-title = Inspection report
vision-inspect-exported = Report exported to this device.
vision-inspect-replace = Start a new inspection? The current draft stays saved in this browser.
vision-inspect-saved = Draft saved in this browser
vision-inspect-save-failed = Could not save the draft in this browser
vision-inspect-status-pending = Needs review
vision-inspect-status-confirmed = Confirmed
vision-inspect-role = View
vision-inspect-rotate = Rotate view
vision-inspect-removed = View removed.
vision-inspect-remove-warning = {count} observation(s) are linked to this view. Remove the view and its observations?
vision-inspect-no-views = Add a front and a side view to begin.
vision-inspect-whole-view = Whole view
vision-inspect-mark-option = Mark {number} · {view}
vision-inspect-callout-number = Mark {number}
vision-inspect-role-front = Front view
vision-inspect-role-side = Side view
vision-inspect-role-other = Other view
vision-inspect-origin-human = Marked by a person
vision-inspect-origin-suggestion = Proposed automatically
vision-inspect-analysis-none = No automatic analysis was used. Pending observations are not confirmed.
vision-inspect-analysis-suggestions = Automatic suggestions are proposals. Only confirmed observations count.
vision-inspect-callout = Mark {number}: {text}
vision-inspect-mark-hint = Click the photo to mark what you observed.
vision-inspect-add-mark = Add mark at centre
vision-inspect-report-complete = Every view has been reviewed.
vision-inspect-report-incomplete = Some views still need review.
vision-inspect-no-observations = No observations recorded.
vision-inspect-summary = {confirmed} confirmed · {pending} pending · {views} view(s)
vision-inspect-disclaimer = This record describes what was observed. It does not decide liability, repair cost or a final outcome.
vision-inspect-original = Original
vision-inspect-annotated = Annotated
lists-import-source = Source: {source}
lists-import-calculated = Calculated {time}
lists-import-included = {count} included
lists-import-dupes = {count} duplicates
lists-import-suppressed = {count} suppressed
lists-import-invalids = {count} invalid
lists-import-counts-label = Import row counts
lists-import-dup-optout = already opted out; kept suppressed
lists-import-undo = Undo import ({count})
lists-import-undone = Import undone. Existing memberships were not changed.
social-retry-failed = Retry this destination
lists-detail-title = List details
lists-create-title = Create List
lists-edit-title = Edit List
lists-create-submit = Create List
lists-save-changes = Save Changes
lists-saving = Saving…
lists-save-failed = Could not save the list. Check the details and try again.
lists-create-success = List created.
lists-delete-success = List deleted.
lists-delete-failed = Delete failed.
lists-export-success = Export started.
lists-import-no-file = Choose a CSV file to import.
lists-import-no-list = Choose a target list.
lists-import-running = Importing…
lists-import-complete = Imported {added}
lists-import-complete-partial = Imported {added}, failed {failed}
lists-import-failed = Import failed.
lists-rule-label = Rule
lists-rule-manual = Manual membership
lists-member-count = {count} members
lists-updated = Updated {date}
lists-description-label = Description
lists-name-required = Enter a name for this list.

fraud-reports-unavailable = Report generation is unavailable in this build
fraud-error-refresh-reports = Reports could not be refreshed; showing the last loaded report list
lists-members-load-error = Error loading members.
lists-no-list-selected = No list selected

# #4858 — Brazilian tax compliance fragment fallbacks.
brazil-kpi-nfe-issued = NF-e issued
brazil-kpi-revenue = Revenue (R$)
brazil-events-title = Recent events
brazil-alerts-title = Tax alerts
brazil-col-series = Series
brazil-col-emitter = Issuer
brazil-col-recipient = Recipient
brazil-col-service-code = Service code
brazil-col-provider = Provider
brazil-col-sender = Sender
brazil-col-modality = Modality
brazil-col-period = Period
brazil-empty-mdfe = MDFe is in staging. No manifests registered.
brazil-empty-sped = No SPED file generated.
brazil-sefaz-pr-unstable = SEFAZ PR — unstable
brazil-environment-label = Environment:
brazil-env-production = Production
brazil-certificate-label = A1 certificate:
brazil-certificate-expires-days = expires in {days} days
brazil-event-nfe-authorized = NFe 4521 authorized — R$ 1,250.00
brazil-event-cte-issued = CTe 110 issued — cargo 1.2t
brazil-event-nfse-processed = NFSe 789 processed — R$ 480.00
brazil-event-sped-generated = SPED EFD generated for 05/2025
brazil-alert-nfe-pending = ⚠ 3 NFe pending authorization for over 24h
brazil-alert-cert-expiring = ℹ A1 certificate expires in 47 days — schedule renewal
brazil-alert-sefaz-intermittent = ⚠ SEFAZ PR intermittent — try again in 5 min
brazil-nfe-created = NFe {number} created — awaiting authorization.
brazil-nfe-authorized = ✓ Authorized
brazil-cte-created = CTe {number} created.
brazil-nfse-created = NFSe {number} created.
brazil-validation-valid = ✓ Valid
brazil-validation-invalid = ✗ Invalid
brazil-validation-unknown-kind = Unknown type: {kind}
brazil-validation-cnpj-length = CNPJ must have 14 digits (received {count})
brazil-validation-cnpj-repeated = CNPJ has repeated digits
brazil-validation-cnpj-empty = CNPJ is empty
brazil-validation-valid-value = {value} is valid
brazil-validation-cpf-length = CPF must have 11 digits (received {count})
brazil-validation-cep-length = CEP must have 8 digits (received {count})
brazil-validation-nfe-key-length = NFe key must have 44 digits (received {count})
brazil-validation-nfe-key-valid = Access key is valid
brazil-nfe-count = {count} NFe(s)
brazil-history-search-placeholder = Number / CNPJ

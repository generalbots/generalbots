# =============================================================================
# General Bots — en — Translation workspace (#3096)
#
# One topic file for the suite translation panel: source and target language,
# the strategy picker in plain language, the segment review table, approval and
# the budget. English is the source of truth: author a key here first and never
# define the same key in another file.
# =============================================================================

# -----------------------------------------------------------------------------
# Shell
# -----------------------------------------------------------------------------
translation-title = Translation
translation-subtitle = Translate a document, review every segment and approve a version.
translation-refresh = Refresh
translation-new-draft = New draft
translation-review = Review
translation-drafts = Drafts
translation-drafts-empty = No draft yet.
translation-segments = Segments
translation-segments-empty = This draft has no segment.
translation-segments-count = Segments: { $count }
translation-review-empty = Start a draft or pick one from the list.
translation-versions = Versions
translation-versions-empty = No approved version yet.
translation-export-empty = Nothing to export yet.

# -----------------------------------------------------------------------------
# Compose panel
# -----------------------------------------------------------------------------
translation-field-title = Title
translation-field-title-placeholder = Untitled draft
translation-field-source = Source text
translation-field-source-placeholder = Paste the text to translate
translation-field-source-language = Source language
translation-field-target-language = Target language
translation-field-strategy = Strategy
translation-field-mode = Mode
translation-field-glossaries = Glossaries
translation-field-glossary-name = Glossary name
translation-field-glossary-terms = Terms
translation-field-glossary-terms-placeholder = One term per line: source = target
translation-mode-fast = Fast
translation-mode-faithful = Faithful
translation-mode-hint = Fast translates in one pass. Faithful enforces a glossary on every segment.
translation-glossary-new = Add terminology
translation-glossary-none = No glossary yet.
translation-glossary-required = Faithful mode needs a glossary or at least one term.
translation-glossary-skipped = Lines skipped: { $count }
translation-source-lang-auto = Detect automatically

# -----------------------------------------------------------------------------
# Actions
# -----------------------------------------------------------------------------
translation-action-detect = Detect language
translation-action-start = Start draft
translation-action-translate = Translate
translation-action-cancel = Cancel run
translation-action-approve = Approve version
translation-action-save = Save
translation-action-restore = Restore
translation-action-create-glossary = Save glossary
translation-action-export-csv = Export CSV
translation-action-export-text = Export text

# -----------------------------------------------------------------------------
# Review
# -----------------------------------------------------------------------------
translation-col-position = Position
translation-col-source = Source
translation-col-target = Target
translation-col-status = Status
translation-detected = Detected: { $language } ({ $confidence }%)
translation-detected-none = Language not detected yet.
translation-approve-note = Approval note
translation-approve-note-placeholder = What changed, for the audit trail
translation-meta-pair = { $source } to { $target }
translation-meta-version = Version { $version }
translation-meta-cost = Cost: { $cost } { $unit }
translation-unit-usd = USD

# -----------------------------------------------------------------------------
# Budget
# -----------------------------------------------------------------------------
translation-budget-unlimited = Budget: unlimited
translation-budget-left = Budget left: { $amount }
translation-budget-reached = Budget reached

# -----------------------------------------------------------------------------
# Segment and run states
# -----------------------------------------------------------------------------
translation-status-pending = Pending
translation-status-translated = Translated
translation-status-edited = Edited
translation-status-draft = Draft
translation-status-approved = Approved
translation-run-queued = Queued
translation-run-running = Running
translation-run-done = Done
translation-run-failed = Failed
translation-run-cancelled = Cancelled

# -----------------------------------------------------------------------------
# Notices and refusals
# -----------------------------------------------------------------------------
translation-notice-started = Draft created.
translation-notice-translating = Translating. Each segment appears as it is ready.
translation-notice-translated = Translation finished.
translation-notice-approved = Version approved.
translation-notice-restored = Version restored.
translation-notice-saved = Segment saved.
translation-notice-glossary = Glossary saved.
translation-empty-source = Paste a text to translate first.
translation-empty-glossary = No terminology pair could be read from that text.
translation-error-generic = The workspace could not complete that request.
translation-error-access-denied = You do not have access to this translation workspace.
translation-error-no-provider = No translation provider is configured for this bot.
translation-error-budget = The translation budget for this run is exhausted.
translation-error-nothing-pending = Every segment of this draft is already translated.

# -----------------------------------------------------------------------------
# Glossary review (#3544)
# -----------------------------------------------------------------------------
translation-glossary-differences = Glossary differences
translation-glossary-difference = { $source } should read { $target }
translation-action-resolve = Apply term
translation-notice-resolved = Glossary term applied.
translation-error-difference = That glossary difference no longer applies.

# ---------------------------------------------------------------------------
# #3533-#3547 utility app interaction improvements
# ---------------------------------------------------------------------------
translation-next-unreviewed = Next unreviewed
translation-direction = { $source } → { $target }
translation-estimate-done = No paid operation pending.
translation-estimate-usage = Estimated usage: ~{ $tokens } tokens for { $count } segment(s)
translation-review-complete = Review complete. No unreviewed segments remain.
translation-review-wrap = End of review reached. Back to the first unreviewed segment.

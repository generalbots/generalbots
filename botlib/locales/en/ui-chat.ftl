# =============================================================================
# General Bots — en — Chat
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Chat
# -----------------------------------------------------------------------------
chat-title = Chat
chat-placeholder = Type your message...
chat-send = Send
chat-new-conversation = New Conversation
chat-history = Chat History
chat-clear = Clear Chat
chat-export = Export Chat
chat-typing = { $name } is typing...
chat-online = Online
chat-offline = Offline
chat-last-seen = Last seen { $time }
chat-mention-title = Reference Entity
chat-mention-placeholder = Message... (type @ to mention)
chat-mention-search = Search entities...
chat-mention-no-results = No results found
chat-mention-type-hint = Type : to search

# Additional Chat translations
chat-camera = Camera
chat-camera-title = Take a photo
chat-camera-capture = Take photo
chat-camera-cancel = Cancel
chat-camera-waiting = Waiting for the camera to start…
chat-camera-waiting-frames = Permission granted; waiting for video frames
chat-camera-ready = Camera ready. Take the photo or cancel.
chat-camera-started = Camera started — tap Take photo.
chat-camera-sent = Photo sent.
chat-camera-denied = Camera permission was denied. Allow camera access for the desktop app in your system settings to take photos.
chat-camera-missing = No camera was found on this device.
chat-camera-no-device = no video device
chat-camera-device = video device
chat-camera-no-frames = The camera preview did not start. Choose a photo from the system picker instead.
chat-camera-timeout = The camera did not answer. Choose a photo from the system picker instead.
chat-camera-error = Could not start the camera.
chat-camera-unsupported = This desktop app does not provide camera access.
voice-mode-title = Voice conversation
voice-mode-listening = Listening… speak naturally
voice-mode-thinking = Thinking…
voice-mode-speaking = Speaking…
voice-mode-idle = Voice conversation
voice-mode-end = End voice conversation
chat-message-placeholder = Message...

# Chat message controls and notices
chat-copy-message = Copy message
chat-copied = Copied
chat-message-copied = Message copied
chat-copy-failed = Copy failed
chat-listen-tts = Listen (TTS)
chat-listen-message = Listen to this message
chat-image-unavailable = image unavailable
chat-open = Open
chat-expand = Expand
chat-collapse = Collapse
chat-preview = Preview
chat-consent-affected-count = Affected records
chat-consent-project = Project
chat-consent-scope = Scope
chat-consent-operation = Operation
chat-consent-intent = Intent
chat-consent-vibe-declined = Declined — no run was started for this project.
chat-consent-vibe-expired = This consent request expired, so no run was started. Ask again to retry.
chat-consent-vibe-not-approved = This request could not be approved (it may have expired). No run was started.
chat-consent-vibe-project-changed = The selected project changed after review, so no run was started.
chat-consent-vibe-missing-intent = The reviewed request is missing its intent, so no run was started.
chat-consent-vibe-chat-unavailable = Chat is not available to confirm the run, so no run was started.
chat-consent-vibe-run-checking = Run #{ $id } — checking status…
chat-consent-vibe-run-queued = Run #{ $id } — queued
chat-consent-vibe-run-waiting = Run #{ $id } — waiting for consent
chat-consent-vibe-run-running = Run #{ $id } — running
chat-consent-vibe-run-completed = Run #{ $id } — finished
chat-consent-vibe-run-failed = Run #{ $id } — failed
chat-consent-vibe-run-cancelled = Run #{ $id } — cancelled
chat-consent-vibe-run-unknown = Run #{ $id } — status unavailable, open Run Logger
chat-consent-vibe-run-stale = Run #{ $id } — status unavailable, open Run Logger
chat-consent-open-run-logger = Open Run Logger
chat-close-preview = Close preview
chat-preview-load-failed = Could not load the preview.
chat-attachment-owner-unrecorded = This file was uploaded before attachment ownership was recorded, so it cannot be previewed or downloaded. Upload it again to open it.
chat-show-more = Show more
chat-show-less = Show less
chat-tool = tool
chat-param = param
chat-params = params
chat-tool-result = Tool result
chat-retry = Retry
chat-open-as-document = Open as document
chat-show-more-history = show more…
chat-disconnected-reconnecting = Chat disconnected. Reconnecting...
chat-connect-retrying = Could not reach the chat server. Retrying...
chat-connection-lost = Connection lost. Trying to reconnect...
chat-attachment-sent = Attachment sent: 
chat-attachments-sent = Attachments sent: 
chat-message-not-delivered = Message not delivered — reconnecting
chat-attachment-read-failed = Could not read an attachment. Attach it again.
chat-attachment-queued = Connection is back shortly — attachment queued
chat-reconnecting-queued = Reconnecting — your message will be sent when the connection is back.
chat-bot-private-signin = This bot is private — sign in to continue
chat-approved-plan = Approved plan: 
chat-retrying-attachment = Retrying attachment
chat-expanded-preview = Expanded preview

# #2362 — chat code/artifact control labels
chat-code-show-all = Show all
chat-code-lines = lines
chat-artifact-save-drive = Save to Drive
chat-artifact-download-svg = Download SVG
chat-artifact-download-png = Download PNG
chat-artifact-open-canvas = Open in Canvas
chat-artifact-folder = Folder (optional)
chat-artifact-kind-markdown = Markdown document
chat-artifact-kind-html = HTML page
chat-artifact-kind-code = Code
chat-artifact-words = words

# #2362 — attachment action label
chat-open-in-app = Open in app
# Assistant-look chat: transcript export and answer feedback
chat-export-actions = Conversation actions
chat-export-md = Export conversation as Markdown
chat-export-print = Print or save as PDF
chat-export-done = Conversation exported
chat-export-empty = Nothing to export yet
chat-export-untitled = Conversation
chat-export-user = You
chat-export-assistant = Assistant
chat-feedback-label = Answer feedback
chat-feedback-good = Good answer
chat-feedback-bad = Bad answer
chat-feedback-comment = What could be better?
chat-feedback-send = Send
chat-staged-files = Attached files
chat-staged-close = Close preview

# Chat engineer status strip (#2342)
chat-status-bot = Bot
chat-status-session = Session
chat-status-model = Model
chat-status-state = State
chat-status-no-session = —
chat-status-copy-session = Copy session id
chat-status-copied = Copied
chat-status-idle = Idle
chat-status-streaming = Streaming
chat-status-thinking = Thinking
chat-status-error = Error
chat-status-stopped = Stopped

chat-response-ready = Response ready
chat-response-started = Assistant is responding
chat-tool-result-ready = Tool result available

# semantic i18n key (#2542)
chat-no-suggestions-available = No suggestions available

# #4734 — deterministic sample chat fixture suggestions (no external model)
chat-fixture-suggestion-notes = Summarize the sample notes
chat-fixture-suggestion-tool = Run the sample workspace tool
chat-fixture-tool-description = Check that the deterministic sample workspace tool answers locally without an external model.

# semantic i18n key (#2542)
chat-start-conversation = Start a conversation

# semantic i18n key (#2542)
chat-empty-hint = Type a message below or use voice input

# semantic i18n key (#2542)
chat-no-conversations-yet = No conversations yet

# semantic i18n key (#2542)
chat-context-label = Context:

# semantic i18n key (#2542)
chat-select-context = Select context...

# semantic i18n key (#2542)
chat-no-contexts-configured = No contexts configured

# semantic i18n key (#2542)
projector-title = Content Viewer

# semantic i18n key (#2542)
projector-loading-content = Loading content...

# semantic i18n key (#2542)
projector-slide-info = Slide 1 of 1

# semantic i18n key (#2542)
projector-code-info = code.rs

# Projector viewer control (#2542)
chat-projector-rotate = Rotate
projector-input-destination = the content viewer

# Chat header / app chrome (#2542)
chat-conversation-active = Active conversation: { $title }
chat-conversation-clear = Clear context
chat-conversation-cleared = Conversation context cleared
chat-conversation-copy-link = Copy link
chat-conversation-delete = Delete
chat-conversation-delete-confirm = Delete this conversation?
chat-conversation-delete-failed = Failed to delete conversation
chat-conversation-delete-title = Delete conversation
chat-conversation-delete-unavailable = Confirmation dialog unavailable
chat-conversation-deleted = Conversation deleted
chat-conversation-export-json = Export transcript (.json)
chat-conversation-export-md = Export transcript (.md)
chat-conversation-exported = Conversation exported
chat-conversation-link-copied = Conversation link copied
chat-conversation-link-copy-failed = Failed to copy link
chat-conversation-menu = Conversation menu
chat-conversation-rename = Rename
chat-conversation-rename-failed = Failed to rename conversation
chat-conversation-renamed = Conversation renamed
chat-conversation-title = Conversation title
chat-conversation-untitled = Untitled conversation

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
chat-empty-title = Start the conversation
chat-empty-desc = Type a message below, or pick a suggestion when your bot offers one.
chat-empty-action = Write the first message

chat-empty-plan = Plan a goal
chat-plan-goal-title = Plan a goal
chat-plan-goal-context = Goal planning
chat-plan-goal-prompt = Help me break down a goal
chat-plan-goal-question = What goal should we break down?
chat-plan-goal-open = Plan in Chat
chat-plan-goal-unavailable = Goal planning is unavailable in Chat right now. Your draft was kept.

# -----------------------------------------------------------------------------
# #2342 — chat engineer UX: slash commands, help, inspect/copy-markdown
# -----------------------------------------------------------------------------
chat-cmd-menu-title = Commands
chat-cmd-help = Show keyboard shortcuts
chat-cmd-new = Start a new conversation
chat-cmd-clear = Clear this conversation
chat-cmd-stop = Stop generating
chat-stop = Stop
chat-cmd-failed = Command failed
chat-help = Keyboard shortcuts
chat-inspect = Inspect
chat-inspect-title = Message details
chat-inspect-sender = Sender
chat-inspect-id = Message id
chat-inspect-no-id = none
chat-inspect-length = Characters
chat-copy-markdown = Copy as Markdown
chat-copied-markdown = Copied as Markdown

# Model attribution on each bot answer
chat-model-written-by = Answer written by

# Assistant parity in chat
assistant-parity-block-allow = Allow
assistant-parity-block-allowed = Allowed
assistant-parity-block-api-command = API command
assistant-parity-block-attachment-read = Attachment read
assistant-parity-block-chars = characters
assistant-parity-block-command = Command
assistant-parity-block-decision-failed = Could not record the decision
assistant-parity-block-denied = Denied
assistant-parity-block-deny = Deny
assistant-parity-block-detail = Detail
assistant-parity-block-drive-list = Drive listing
assistant-parity-block-drive-read = Drive file read
assistant-parity-block-drive-search = Drive search
assistant-parity-block-elapsed = Elapsed
assistant-parity-block-error = Error
assistant-parity-block-file = File
assistant-parity-block-kb-search = Knowledge search
assistant-parity-block-notice = Notice
assistant-parity-block-path = Path
assistant-parity-block-permission = Permission requested
assistant-parity-block-query = Query
assistant-parity-block-read = Read
assistant-parity-block-reason = Reason
assistant-parity-block-result = Result
assistant-parity-block-retry = Retry
assistant-parity-block-seconds = s
assistant-parity-block-size = Size
assistant-parity-block-status-done = Done
assistant-parity-block-status-failed = Failed
assistant-parity-block-status-needs-you = Needs your input
assistant-parity-block-status-running = Running
assistant-parity-block-step = Step
assistant-parity-block-thinking = Thinking
assistant-parity-block-tool = Tool
assistant-parity-block-tool-run = Tool run
assistant-parity-block-total = Total
assistant-parity-block-truncated = truncated
assistant-parity-block-type = Type
assistant-parity-block-yes = Yes
chat-parity-attach-title = Attachment preview
chat-parity-attach-unavailable = Content unavailable - use Download to open this file.
chat-parity-attach-download-failed = Could not download the attachment.
chat-parity-model-tiers = Auto & tiers
chat-parity-model-accounts = Provider accounts
chat-parity-model-local = Local & free
chat-drive-parity-attaching = Attaching...
chat-drive-parity-cancel = Cancel
chat-drive-parity-close = Close
chat-drive-parity-copy-failed = Could not copy the link to the clipboard.
chat-drive-parity-delete = Delete
chat-drive-parity-deleted = Deleted
chat-drive-parity-delete-failed = Could not delete the file.
chat-drive-parity-delete-question = Delete this file?
chat-drive-parity-delete-title = Delete file
chat-drive-parity-deleting = Deleting...
chat-drive-parity-download = Download
chat-drive-parity-download-failed = Could not download the file.
chat-drive-parity-downloading = Downloading...
chat-drive-parity-link-copied = Link copied to clipboard
chat-drive-parity-link-creating = Creating link...
chat-drive-parity-link-denied = You do not have permission to share this file.
chat-drive-parity-link-failed = Could not create the share link.
chat-drive-parity-more = More actions
chat-drive-parity-new-name = New name
chat-drive-parity-preview = Preview
chat-drive-parity-preview-failed = Could not preview the file.
chat-drive-parity-previewing = Opening preview...
chat-drive-parity-rename = Rename
chat-drive-parity-renamed = Renamed
chat-drive-parity-rename-failed = Could not rename the file.
chat-drive-parity-rename-title = Rename file
chat-drive-parity-renaming = Renaming...
chat-drive-parity-share-link = Copy share link
chat-drive-parity-unavailable = This action is unavailable in this deployment.
chat-drive-parity-use-in-chat = Use in conversation
chat-drive-parity-versions = Version history
chat-drive-parity-versions-denied = You do not have permission to see this file's history.
chat-drive-parity-versions-empty = No previous versions recorded. Versions are saved when you overwrite a file.
chat-drive-parity-versions-failed = Could not load the version history.
chat-drive-parity-versions-loading = Loading versions...
chat-drive-parity-versions-restore = Restore
chat-drive-parity-versions-restore-denied = You do not have permission to restore this version.
chat-drive-parity-versions-restore-failed = Could not restore this version.
chat-drive-parity-versions-restored = Version restored
chat-drive-upload = Upload
chat-drive-upload-done = Uploaded { $count } file(s) to Drive.
chat-drive-upload-error-forbidden = You cannot write to this folder. Ask its owner for edit access.
chat-drive-upload-error-network = Could not reach the server. Check the connection and try again.
chat-drive-upload-error-read = This computer could not read the file.
chat-drive-upload-error-rejected = The server refused the file: { $detail }
chat-drive-upload-error-server = The server could not save the file. Try again in a moment.
chat-drive-upload-error-too-large = The server refused the file: it is larger than the Drive upload limit.
chat-drive-upload-error-unauthorized = Your session has expired. Sign in again to upload files.
chat-drive-upload-failed = Could not upload { $count } file(s):
chat-drive-upload-partial = { $done } of { $total } uploaded. Not uploaded:
chat-drive-upload-progress = Uploading { $done } of { $total }: { $name }
chat-drive-upload-rejected = { $name } is { $size }; the Drive limit is { $max } MB per file.
chat-parity-agent-does = The agent does it
chat-parity-back = Back
chat-parity-checked-now = Checked just now
chat-parity-close = Close
chat-parity-coming-soon = Coming soon
chat-parity-cost-contract = Per your contract
chat-parity-cost-free = Free
chat-parity-cost-free-limit = Free, with usage limits
chat-parity-cost-sub = Your subscription
chat-parity-cuda-no = No suitable GPU detected
chat-parity-cuda-yes = Graphics card detected
chat-parity-depends-agent = Depends on the agent
chat-parity-driver = Driver
chat-parity-engine = Engine in use
chat-parity-feature-docs = Documents
chat-parity-feature-ocr = Text in images
chat-parity-feature-photos = Photos and charts
chat-parity-feature-web = Web search
chat-parity-features = Features on
chat-parity-gains = Your gains
chat-parity-go-agent = Goes to the agent's provider
chat-parity-go-ext = Goes to an external provider
chat-parity-go-net = Stays in your organization's network
chat-parity-go-server = Goes to the server you set
chat-parity-guide = Not sure which to pick?
chat-parity-guide-sub = Answer two questions.
chat-parity-in-use = In use
chat-parity-load-failed = Could not load this information.
chat-parity-loading = Loading...
chat-parity-machine = This computer
chat-parity-machine-ok = This computer has: %d, %v GB
chat-parity-machine-slow = This computer has no suitable graphics card: it would be slow
chat-parity-need-acp = Install the agent and sign in to your account
chat-parity-need-free = Nothing
chat-parity-need-local = A graphics card with 6 GB or more and a 4 to 6 GB download
chat-parity-need-own = The server address and a key
chat-parity-no-read = Does not read
chat-parity-no-work = Does not work
chat-parity-none-found = None found
chat-parity-not-yet = Not yet
chat-parity-only-net = Only with a server on your network
chat-parity-optional = Optional, you turn it on
chat-parity-pick = Pick an option
chat-parity-priv-ext = Your conversations are sent to an external host (%h).
chat-parity-priv-local = Your conversations stay on this computer.
chat-parity-priv-net = Your conversations are sent to your organization's server (%h).
chat-parity-privacy = Privacy
chat-parity-q1 = Can what you write leave this computer?
chat-parity-q1-help = Think about confidential or personal information.
chat-parity-q1-no = No, it must stay here
chat-parity-q1-no-desc = Only local processing is acceptable.
chat-parity-q1-yes = Yes, it can leave
chat-parity-q1-yes-desc = An external service may process it.
chat-parity-q2-no = No, or I don't know
chat-parity-q2-no-desc = No company server or key available.
chat-parity-q2-open = Does your organization offer an AI server or key?
chat-parity-q2-open-help = Check with your IT area if unsure.
chat-parity-q2-secret = Does your organization allow external AI?
chat-parity-q2-secret-help = Some data policies forbid external services.
chat-parity-q2-secret-no-desc = External AI is not allowed.
chat-parity-q2-secret-yes-desc = External AI is allowed.
chat-parity-q2-yes = Yes
chat-parity-q2-yes-desc = A company server or key is available.
chat-parity-reads = Reads
chat-parity-ready = Ready
chat-parity-rec-free = Start with the free model: no setup needed. For confidential matters, prefer on this computer.
chat-parity-rec-local = Use on this computer: nothing leaves here and this machine has a graphics card.
chat-parity-rec-local-slow = This machine has no suitable graphics card for a local model. Use your organization's server inside its network.
chat-parity-rec-local-tight = A local model will work but may be slow with this graphics card.
chat-parity-rec-own = Use your organization's server or key: the contract defines cost and limits.
chat-parity-rec-own-net = Use your organization's server inside its network to keep the data private.
chat-parity-restart = Start over
chat-parity-retry = Retry
chat-parity-row-cost = Cost
chat-parity-row-docs = Documents
chat-parity-row-needs = You need
chat-parity-row-ocr = Text in images
chat-parity-row-offline = Without internet
chat-parity-row-photos = Photos and charts
chat-parity-row-privacy = Your text
chat-parity-row-web = Web search
chat-parity-rule = Rule
chat-parity-show-me = See how to turn it on
chat-parity-stay-here = Stays on this computer
chat-parity-step = Question %n of 2
chat-parity-sub-acp = Your agent subscription
chat-parity-sub-free = Ready to use
chat-parity-sub-local = Private and offline
chat-parity-sub-own = Your organization's
chat-parity-suggested = Suggested
chat-parity-system-memory = System memory
chat-parity-verdict-bad-gpu = No suitable graphics card
chat-parity-verdict-bad-gpu-long = No NVIDIA graphics card with CUDA was found. Local models would run on the processor, much slower: one answer can take minutes. To keep your text inside your network, prefer your organization's server.
chat-parity-verdict-capacity = This card runs models that need up to %v of video memory.
chat-parity-verdict-good = Comfortable
chat-parity-verdict-low-vram = Card with too little memory (%v)
chat-parity-verdict-low-vram-long = The card has %v of video memory; the smallest local model needs %m.
chat-parity-verdict-mid = Tight but usable
chat-parity-verdict-none = This computer could not be examined
chat-parity-video-memory = Video memory
chat-parity-where = Choose the engine
chat-parity-where-acp = Agent (ACP)
chat-parity-where-free = Free model
chat-parity-where-local = On this computer
chat-parity-where-own = Own server or key
chat-parity-where-sub = Compare the four ways to use the assistant. Click one to see details and turn it on.
chat-parity-works = Works
chat-parity-workshop = Assistant workshop
chat-parity-workshop-lead = Tune where and how your assistant thinks.
chat-parity-workshop-title = Assistant workshop
chat-parity-graphics-card = Graphics card

# --- #2921 missing keys added to every locale catalogue ---
chat-confirm-title = Confirm action
chat-confirm-unavailable = Confirmation unavailable
chat-copy = Copy
chat-delete = Delete
chat-delete-message-confirm = Delete this message from the conversation?
chat-delete-title = Delete message
chat-edit = Edit
chat-edit-answer = Edit message
chat-edit-cancel = Cancel
chat-edit-save = Save
chat-edit-saved = Answer updated
chat-edit-undo = Undo
chat-edit-unavailable = Editing is unavailable here
chat-message-actions = Message actions
chat-regenerate = Regenerate
chat-regenerate-no-source = No previous user message to regenerate
chat-regenerate-unavailable = Cannot regenerate this turn
chat-voice-capture-silent = No audio captured
chat-voice-duplex-audio = Audio
chat-voice-duplex-closed = Voice session closed
chat-voice-duplex-connect = Connect voice
chat-voice-duplex-connected = Voice connected
chat-voice-duplex-disabled = Voice disabled
chat-voice-duplex-error = Voice error
chat-voice-duplex-fallback = Falling back to text
chat-voice-duplex-live = Live voice
chat-voice-duplex-lost = Connection lost
chat-voice-duplex-timeout = Voice session timed out
chat-voice-duplex-unavailable = Voice unavailable
chat-voice-mic-failed = Microphone unavailable
chat-web-title = Web search
voice-mode-connecting = Connecting...
voice-mode-fallback-idle = Idle
voice-mode-fallback-listening = Listening
voice-mode-fallback-speaking = Speaking
voice-mode-fallback-thinking = Thinking
voice-mode-live-listening = Listening
voice-mode-live-ready = Ready
voice-mode-live-speaking = Speaking

# gbgov assistant parity: busy-send and actionable engine refusals (#2563)
chat-busy-send-head = The answer is still being written
chat-busy-send-text = Wait for the answer to finish, or stop it and send your message now.
chat-busy-send-wait = Keep waiting
chat-busy-send-stop = Stop and send
chat-engine-error-not-linked = Your %label account is not connected. Choose another model or connect the account in Settings.
chat-engine-error-switch-off = %label needs the Agent switch on in this conversation.
chat-engine-error-unavailable = Subscription agents are not available on this computer. Choose another model.
chat-engine-error-model-unavailable = The model %model is not available on %label. Choose another model.
chat-engine-error-workspace-failed = The agent's virtual machine could not be started. Check its status and try again.
chat-engine-error-account-model-off = The model %model is not enabled for %label. Choose another model.
chat-engine-error-free-unavailable = The free model is unavailable right now. Try again later or choose another model.
chat-engine-error-limit-reached = You reached your plan's usage limit on %label. %when Choose another model.
chat-engine-error-unsafe-version = This version of %label (%version) was blocked because it did not ask permission before acting. Choose another model.
chat-engine-error-choose-model = Choose another model
chat-engine-error-back-at = It comes back %when.

# #3007 — region name for the chat composer
chat-message-composer = Message composer

# -----------------------------------------------------------------------------
# Connect a provider from the conversation (#3289)
# -----------------------------------------------------------------------------
chat-connect-title = Connect an integration
chat-connect-title-name = Connect { $name }
chat-connect-loading = Loading the provider's fields…
chat-connect-unsupported = This provider cannot be connected from chat yet. Open the Integrations app for its setup.
chat-connect-no-workspace = There is no workspace with an active bot yet, so the credential has nowhere to go.
chat-connect-unavailable = The integration catalogue did not respond. Open the Integrations app to continue.
chat-connect-invalid = The values were rejected. Review the fields and try again.
chat-connect-expired = Your session expired. Sign in again and retry.
chat-connect-forbidden = This workspace does not allow you to connect this provider.
chat-connect-exists = This provider is already connected.
chat-connect-vault = The credential vault is unavailable. Nothing was stored; try again shortly.
chat-connect-missing = Please fill in: { $list }
chat-connect-storing = Storing the credential…
chat-connect-display-name = { $name } connection
chat-connect-failed = The connection could not be created. Try again.
chat-connect-submit = Connect securely
chat-connect-submit-done = Connected
chat-connect-done = Connected. Connection { $id } is ready.
chat-connect-done-plain = Connected and ready.
chat-connect-oauth = This provider connects on its own consent screen; no key is typed here.
chat-connect-authorize = Authorize { $name }
chat-connect-cancel = Cancel
chat-connect-cancelled = Connection setup cancelled. Nothing was saved.
chat-connect-forbidden-role = Your role ({ $role }) cannot connect integrations in this workspace. Ask an administrator.
chat-connect-verifying = Verifying the connection…
chat-connect-verified = Connection created. Last test status: { $status }.
chat-connect-verify-failed = Verification failed ({ $status }). Nothing was kept; try again.
chat-connect-verify-unavailable = Connection created, but verification could not run. Continue in chat.
chat-connect-unverified = unverified
chat-connect-continue = The { $name } connection is ready (verification: { $status }). Continue my original request: { $request }
chat-connect-continue-plain = The { $name } connection is ready (verification: { $status }). Continue with the next step.
chat-connected-status = connected

# #3228 — conversational AutoTask draft consent card (chat-goals.js).
chat-autotask-draft-title = AutoTask draft
chat-autotask-draft-goal = Binds to
chat-autotask-draft-program = Program source
chat-autotask-draft-actions = Draft actions
chat-autotask-draft-approve = Approve
chat-autotask-draft-edit = Edit
chat-autotask-draft-discard = Discard
chat-autotask-draft-save = Update draft
chat-autotask-draft-cancel-edit = Cancel edit
chat-autotask-draft-editor-hint = Edit the program; saving creates a new draft.
chat-autotask-draft-edit-hint = New draft. Approve again to bind it.
chat-autotask-draft-approved = Program approved and bound. The first checkpoint is scheduled.
chat-autotask-draft-saved = Program approved and saved.
chat-autotask-draft-discarded = Draft discarded. Nothing was saved.
chat-autotask-draft-expired = This draft expired. Request a new draft before approving.
chat-autotask-draft-bound = This key result already has a running AutoTask.
chat-autotask-draft-refused = The program was refused: it does not parse.
chat-autotask-draft-forbidden = You are not allowed to bind a program to this key result.
chat-autotask-draft-repo-required = This bot has no repository, so the program cannot be committed.
chat-autotask-draft-failed = The approval could not be sent. Try again.
chat-autotask-draft-open-runs = Open the Runs tab
chat-drive-parity-share-link-title = Share link
chat-drive-parity-copy-link = Copy link

# -----------------------------------------------------------------------------
# OAuth return banner (#3289): provider connection outcome
# -----------------------------------------------------------------------------
chat-oauth-connected = Provider connected successfully.
chat-oauth-not-completed = Provider connection was not completed.
chat-oauth-retry = Try again

# #3465 — active selection handed to Chat without sending or losing the draft
selection-context-label = { $app } · { $type } · { $title }
selection-context-remove = Remove context
selection-context-announce = Context added: { $title }. Your draft was kept.
selection-context-cleared = Context removed.
selection-prefill-line = [Context: { $app } · { $type } · { $title } · #{ $id }]
selection-type-text = text
selection-type-item = item

# #3490 — ask about a message without losing the draft
chat-ask-about = Ask about this
chat-ask-about-context = About {author}: “{excerpt}”
chat-ask-about-unavailable = This message is no longer available.
chat-ask-about-audience = Audience: {audience}
chat-ask-about-jump = Jump back
chat-ask-about-remove = Remove quote
chat-ask-about-insert = Insert question
chat-ask-about-removed = Quote removed.
chat-ask-about-added = Quote added. Your draft was kept.
chat-ask-about-reply = Reply quote added. Your draft was kept.
chat-ask-about-question = What does this message mean?

chat-ask-about-notes-included = Speaker notes included
chat-ask-about-notes-remove = Remove speaker notes
chat-ask-about-notes-remove-short = Remove
chat-ask-about-notes-removed = Speaker notes removed.
chat-ask-about-notes-added = Speaker notes added to the draft. Nothing is sent.
chat-reply = Reply
chat-you = You
chat-assistant = Assistant
chat-this-conversation = This conversation
chat-message = message
chat-ask-about-notes-label = Speaker notes (private draft):
chat-controls-web-hint = Use web/search for current info

# #3707 — Chat response-options popup
chat-controls-options = Options
chat-controls-summary-web = Web
chat-controls-summary-agent = Agent
chat-controls-summary-live = Live
chat-controls-summary-fast = Fast
chat-controls-model-section = Model and destination
chat-controls-model-change = Change model
chat-controls-model-unknown = Model not loaded
chat-controls-response-section = Response settings
chat-controls-web-label = Web search
chat-controls-agent-label = Agent (VM)
chat-controls-agent-hint = Allow workspace/VM execution
chat-controls-live-label = Live generation
chat-controls-live-hint = Generate in apps (docs/canvas) via UI hints, independent of Agent (VM)
chat-controls-media-label = Media type
chat-controls-media-hint = Desired output/artifact
chat-controls-usage-section = Usage and speed
chat-controls-tools-section = More tools
chat-parity-where-browser = Browser Plugin · Free AI
chat-parity-sub-browser = Paired browser extension
chat-parity-browser-title = Browser Plugin · Free AI
chat-parity-browser-desc = The browser extension connects your free providers; credentials stay in the browser and prompts go only to the provider you choose.
chat-parity-browser-connected = Browser extension connected.
chat-parity-browser-unpaired = The browser extension is not connected for this account.
chat-parity-browser-connect = Open Settings → AI accounts
chat-parity-browser-no-models = No enabled provider or model was announced by the browser extension.
chat-parity-browser-use = Use in chat
chat-parity-browser-used = Chat now uses the browser extension model {model}.
chat-parity-browser-error = Could not check the browser extension: {error}
chat-parity-browser-auto = Auto (extension chooses)
chat-parity-need-browser = The paired General Bots browser extension with an enabled provider
chat-parity-go-browser = Goes to the provider enabled in your browser extension

# #4302 — deterministic Tasks deadline chat turns.
tasks-chat-no-date = No deadline
tasks-chat-read-only = Read-only: 0 sends, 0 writes, 0 AutoTask executions.
tasks-chat-status-title = Overdue tasks ({count}) — {scope}
tasks-chat-status-empty = No matching tasks.
tasks-chat-open-task = Open task
tasks-chat-has-more = More tasks exist; narrow the scope to see the rest.
tasks-chat-ambiguous-project = More than one project matches ({names}). Which project should I use? No change was made.
tasks-chat-scope-required = Select a task, project or owner before listing deadlines. I will not default to the whole branch. No change was made.
tasks-chat-scope-mine = my tasks
tasks-chat-scope-project = project tasks
tasks-chat-ambiguous-task = Several tasks match that title ({count}). Select or name the task by ID; nothing was changed.
tasks-chat-select-task = Select a task first (or include its task ID). No follow-up policy or transfer was created.
tasks-chat-preview-title = Follow-up preview — no message sent yet
tasks-chat-preview-owner = Affected owner: {owner}
tasks-chat-unassigned = unassigned
tasks-chat-preview-mode = Mode: {mode} (no transfer)
tasks-chat-preview-timezone = Time zone: {timezone}
tasks-chat-preview-grace = Grace period: {minutes} minutes
tasks-chat-preview-escalation = Escalation path: {path}
tasks-chat-preview-no-escalation = owner, then lead review
tasks-chat-preview-stop = Stop date: {stop}
tasks-chat-preview-no-expiry = until paused or cancelled
tasks-chat-preview-stats = Preview writes: {writes}; sends: {sends}
tasks-chat-preview-actions = Reply "aprovar" to approve this preview, "cancelar" to discard it, or "pausar" to pause later. Approval schedules at most one follow-up for this preview.
tasks-chat-redistribute-title = Redistribution preview — nothing transferred
tasks-chat-redistribute-questions = Unresolved conditions: which task/scope, the backup candidate, and whether a transfer is allowed. Default rule: follow up the current owner first; no automatic transfer without explicit approval.
tasks-chat-redistribute-rule = Proposed rule: trigger {trigger}; grace {grace} business day(s); transfer mode {mode}.
tasks-chat-redistribute-result = Proposed owner: {owner}; eligible backups: {count}; requires approval: {approval}; capacity before → after: {before} → {after}; writes: {writes}; transfers: {transfers}
tasks-chat-none = none
tasks-chat-yes = yes
tasks-chat-no = no
tasks-chat-paused = Follow-up paused. Pending sends are suppressed and the pause is visible in Tasks. No transfer was executed.
tasks-chat-no-preview = No follow-up preview is waiting for approval. No change was made.
tasks-chat-already-approved = This preview is already approved with the same request ID; no duplicate follow-up was scheduled.
tasks-chat-approved = Follow-up policy approved (status: {status}, mode: {mode}). Only this one follow-up rule is bound to request {request}. Confirmed by the service; no transfer was executed.
tasks-chat-cancelled-preview = Preview cancelled. No policy was approved, no message was sent and no transfer was made.
tasks-chat-not-handled = I can list overdue/due-soon tasks read-only, preview a follow-up, or preview redistribution. No change was made.
tasks-chat-failed = The task service did not confirm the operation ({detail}). No success is claimed and nothing was changed.
tasks-chat-working = Checking Tasks…

# #3680 work item / narrow / review strings
chat-conversation-search-label = Search conversations
chat-conversation-search-placeholder = Search conversations…
chat-conversation-search-loading = Searching conversations…
chat-conversation-search-empty = No conversations match “{query}”
chat-conversation-search-failed = Conversation search failed
chat-conversation-search-open = Open conversation: {title}

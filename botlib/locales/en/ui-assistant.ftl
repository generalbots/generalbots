# Assistant shell — chrome, chat, consent, Drive and Sources (#3293)
#
# The shell asks for its strings with dotted keys (`assistant.new-chat`,
# `settings.account`); a Fluent message id cannot carry a dot, so the shell
# rewrites `.` to `-` before reading the catalogue (modules/01_state.js, A.t).
# Every key below is the dashed form of the key the module already calls.
#
# The four bundled dictionaries (botui/ui/suite/assistant/i18n/*.js) stay as a
# first-paint/offline fallback; the catalogue is the source for all ten
# locales. The `assistant-shell-*`, `assistant-drive-close` and
# `assistant-drive-folders` keys exist because the same-named shared entry
# carried the English word in the six locales without a bundle; SHELL_ALIAS in
# modules/01_state.js points the shell here.

# ─── Sidebar, chat header, composer

assistant-new-chat = New chat
assistant-search = Search…
assistant-drive = Drive
assistant-settings = Settings
assistant-placeholder = How can I help you?
assistant-good-morning = Good morning
assistant-good-afternoon = Good afternoon
assistant-good-evening = Good evening
assistant-today = Today
assistant-yesterday = Yesterday
assistant-earlier = Earlier
assistant-untitled = Untitled
assistant-user = User
assistant-copy = Copy
assistant-copied = Copied
assistant-wrap = Wrap
assistant-code-lang = Code
assistant-text-lang = Text
assistant-nowrap = No wrap
assistant-rename = Rename
assistant-delete = Delete
assistant-delete-confirm = Delete this conversation?
assistant-connected = Connected
assistant-connecting = Connecting…
assistant-disconnected = Disconnected
assistant-on-this-computer = on this computer
assistant-on-your-network = on your network
assistant-external = external
assistant-send = Send
assistant-stop = Stop generating
assistant-attach = Attach file
assistant-sign-out = Sign out
assistant-drive-error = Could not load Drive.
assistant-reasoning = Reasoning
assistant-thinking = Thinking…
assistant-thought-for = Thought for
assistant-reconnecting = Reconnecting…
assistant-reconnected = Connection restored
assistant-scroll-bottom = Go to end
assistant-sources = Sources
assistant-details = Details
assistant-tool-unavailable = Tool unavailable in this edition
assistant-save-send = Save & send
assistant-wait-response = Wait for the response to finish
assistant-cancel = Cancel
assistant-confirm-continue = Continue
assistant-export = Export
assistant-export-md = Export Markdown
assistant-export-error = Could not export the conversation
assistant-print = Print / PDF

# ─── Errors

assistant-error-generic = An error occurred. Please try again.
assistant-error-model-unreachable = Could not reach the language model.
assistant-error-model-auth = The model credentials were rejected.
assistant-error-model-rate-limited = The model is rate-limiting requests. Wait a moment.
assistant-error-model-error = The model returned an error.
assistant-error-timeout = The request timed out.
assistant-error-context-exceeded = This conversation is longer than the model can read at once. Start a new conversation or send a smaller file.
assistant-open-model-settings = Open model settings
assistant-retry = Try again
assistant-load-error = Could not load this conversation.

# ─── Consent and the Virtual Machine permission cards

assistant-consent-title = Permission request
assistant-consent-allow = Allow once
assistant-consent-deny = Deny
assistant-consent-granted = Allowed
assistant-consent-denied = Denied
assistant-consent-failed = Could not record decision
assistant-consent-expired = This request expired.
assistant-consent-forbidden = This decision could not be recorded here.
assistant-consent-open-row = Open request
assistant-vm-agent-chat = Assistant
assistant-vm-wants-file-read = { $agent } wants to read a file in the Virtual Machine
assistant-vm-wants-file-write = { $agent } wants to change a file in the Virtual Machine
assistant-vm-wants-file-delete = { $agent } wants to delete a file in the Virtual Machine
assistant-vm-wants-browser = { $agent } wants to access the internet from the Virtual Machine
assistant-vm-wants-network = { $agent } wants to install packages from the internet in the Virtual Machine
assistant-vm-wants-drive-save = { $agent } wants to save files from the Virtual Machine to your Drive
assistant-vm-wants-external-save = { $agent } wants to send files from the Virtual Machine to an external drive ({ $provider })
assistant-vm-repair = Corrected version of the program
assistant-vm-background = Runs in the background
assistant-vm-language = Language:
assistant-vm-packages = Installs from the internet:
assistant-vm-from = From:
assistant-vm-protected = This request touches the agent's credentials: it can only be allowed once.
assistant-vm-allow-once = Allow once
assistant-vm-allow-conversation = Allow in this conversation
assistant-vm-allow-all = Allow all
assistant-vm-deny = Deny
assistant-vm-allowed-once = Allowed once
assistant-vm-allowed-conversation = Allowed in this conversation
assistant-vm-allowed-all = Full permission in this conversation
assistant-vm-chip = Full permission: { $agent }
assistant-vm-revoke = Revoke
assistant-vm-revoked = Full permission revoked
assistant-vm-agent-chat-subject = The assistant
assistant-vm-agent-subject = { $name }
assistant-vm-send-head = Confirmation
assistant-vm-send-confirm = Sending now cancels the open permission request. Send anyway?
assistant-vm-send-go = Send
assistant-vm-send-back = Back to the request
assistant-vm-kicker = Needs your permission
assistant-vm-where = Where:
assistant-vm-where-vm = Virtual Machine
assistant-vm-dest = Destination:
assistant-vm-where-drive = your Drive
assistant-vm-where-external = external drive ({ $provider })
assistant-vm-all-note = Allow all: every action of this agent in this conversation, inside the Virtual Machine only.
assistant-vm-outside-note = Leaves the Virtual Machine: “Allow all” does not cover this action.
assistant-vm-denied = Denied by you: nothing ran
assistant-vm-shown-typing = { $title }. Press Alt+P to answer.
assistant-vm-still-open = The permission request is still open.
assistant-vm-esc-open = A permission request is open. Choose an option; Deny runs nothing.
assistant-vm-waiting-row = Waiting for your permission
assistant-vm-all-scope = inside the Virtual Machine only

# ─── Settings chrome

settings-back = Back to conversation
settings-model = Model
settings-agent-runtime = Agent Mode
settings-current-model = Current model
settings-bg-opacity = Opacity
settings-bg-scale = Scale
settings-frost = Frost layer (blur)
settings-slider-reset = Default
settings-retry = Try again
settings-text-small = Small
settings-text-default = Default
settings-text-large = Large
settings-text-xlarge = Very large
settings-preview-windowed = Windowed suite
settings-preview-windowed-title = Windowed suite (Preview)
settings-preview-windowed-desc = Open the classic suite window manager with Chat in a window and every app available. The assistant stays your default.
settings-preview-windowed-open = Open windowed suite
assistant-agent-label = Agent
assistant-agent-on-tip = Agent on: the assistant can run commands on this computer
assistant-agent-off-tip = Agent off: the assistant answers with text only
assistant-agent-unavailable = Agent mode is not available on this computer. See what is needed in Settings › Model › Subscription agent.

# ─── Drive

drive-name = Name
drive-size = Size
drive-modified = Modified
drive-root = Drive
drive-loading = Loading...
drive-empty-title = No files yet
drive-empty-desc = Upload files using the button above or drag them here.
drive-empty-search-title = Nothing found
drive-empty-search-desc = No file with “{ $query }” in its name.
drive-empty-inbox-desc = Files you attach in a conversation show up here.
drive-empty-desc-long = Upload files with the button above or drag them here. Then use any of them in a conversation.
drive-empty-limit = PDF · WORD · EXCEL · IMAGES · UP TO
drive-error-title = Failed to load
drive-error-desc = Check the connection and try again.
drive-uploading = Uploading...
drive-upload-done = Upload complete
drive-replaced = replaced
drive-upload-failed = failed
drive-upload-failed-title = Upload not completed
drive-search-empty = No results found
drive-folder-prompt = New folder name:
drive-folder-error = Failed to create folder
drive-folder-exists = An item with that name already exists
drive-delete-confirm = Delete
drive-rename-exists = An item with that name already exists
drive-rename-error = Rename failed
drive-download-error = Download failed
drive-preview-error = Preview failed
drive-fetching = Loading file...
drive-attached = File attached to conversation
drive-chat-attachments = Chat attachments
drive-conversation-files = Conversation files
drive-storage-unavailable = Storage is currently unavailable.
drive-version-history = Version history
drive-share-link = Copy share link
drive-copy-link = Copy link
drive-versions-loading = Loading versions...
drive-versions-empty = No previous versions recorded. Versions are saved automatically when you overwrite a file.
drive-versions-restore = Restore
drive-versions-restored = Version restored
drive-versions-denied = You do not have permission to see this file's history.
drive-versions-restore-denied = You do not have permission to restore this version.
drive-link-creating = Creating link...
drive-link-denied = You do not have permission to share this file.
attach-pdf-no-preview = PDF preview is not available in this browser.
attach-pasted-text = pasted-text
attach-unavailable = Content unavailable
panel-close = Close panel
suggestion-remove = Remove suggestion
key-models-empty = The provider returned no models.
key-models-no-match = No model by that name.

# ─── Sources (MCP servers and Agent Skills)

settings-sources = Sources
settings-sources-heading = Servers and skills
settings-sources-desc = What this assistant can call in every conversation: MCP servers that add tools, and Agent Skills that add procedures.
settings-sources-mcp-title = MCP servers
settings-sources-mcp-hint = Servers the agent can call over the Model Context Protocol; each one adds tools and UI resources.
settings-sources-loading-mcp = Loading MCP servers…
settings-sources-mcp-empty = No MCP servers registered
settings-sources-mcp-empty-hint = Add an MCP server in the Sources app to give the agent more tools.
settings-sources-mcp-count = %n configured
settings-sources-active = Active
settings-sources-inactive = Disabled
settings-sources-enable = Enable
settings-sources-disable = Disable
settings-sources-tool-single = %n tool
settings-sources-tool-count = %n tools
settings-sources-skills-title = Agent Skills
settings-sources-skills-hint = Paste a SKILL.md package to teach this bot a reusable procedure.
settings-sources-skills-placeholder = Paste a SKILL.md document
settings-sources-skills-import = Import skill
settings-sources-loading-skills = Loading skills…
settings-sources-skills-empty = No skills installed
settings-sources-skills-empty-hint = Import the first SKILL.md document above.
settings-sources-skills-count = %n installed
settings-sources-agent = From the agent
settings-sources-importing = Importing…
settings-sources-imported = %n imported
settings-sources-import-failed = Import failed: %n
settings-sources-paste-first = Paste a SKILL.md document first
settings-sources-toggled = %n updated
settings-sources-toggle-failed = Update failed: %n
settings-sources-remove = Remove
settings-sources-removed = %n removed
settings-sources-remove-failed = Removal failed: %n
settings-sources-remove-confirm = Delete skill %n? This cannot be undone.
settings-sources-unavailable = Sources unavailable
settings-sources-unavailable-hint = The sources service did not respond.
settings-sources-load-failed = Could not load: %n

# ─── Machine, patterns and file kinds

assistant-loading = Loading…
file-kind-archive = Archive
file-kind-data-json = Data (JSON)
file-kind-presentation-pptx = Presentation (PPTX)
file-kind-spreadsheet-ods = Spreadsheet (ODS)
file-kind-spreadsheet-xlsx = Spreadsheet (XLSX)
file-kind-text = Text
file-kind-text-document-odt = Text document (ODT)
machine-configure = Configure agents
machine-disk-used = Disk used
machine-image = Image
machine-no-accounts = No subscription agent connected.
machine-no-activity = No operations in this session.
machine-no-snaps = No restore points.
machine-snap-count = Restore points
machine-snaps-off = Restore points unavailable.
memory-delete = Delete
pattern-none = None
quota-no-usage-30-days = No usage in the last 30 days.
shell-sidebar = Sidebar
stay-on-local-model = Stay on the local model
vm-reason-file-not-found = File not found in Drive
vm-reason-too-large = File over the 100 MB limit
vm-verb-drive-save = Save to Drive
vm-verb-external-save = Send to external drive
vm-verb-file = File

# ─── Login recovery and file naming (carried over from the original file)

login-recovery-save = Save and sign in
login-recovery-saving = Saving…
login-recovery-back = Back to sign in
download-failed = Download failed
no-file-named = No file with “{$q}” in its name.

# ─── Shared keys with a shell-specific wording

assistant-shell-conversations = Conversations
assistant-shell-machine = Virtual machine
assistant-shell-close = Close
assistant-drive-close = Close
assistant-drive-folders = Folders

# Composer (#3293)
assistant-engine = Engine
assistant-enter-sends = Enter sends · Shift+Enter adds a line
assistant-use-drive-file = Use a Drive file

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-auth-retry = Reconnecting to your workspace. Retrying automatically — check your connection.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-title = Assistant

# =============================================================================
# General Bots — en — Settings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Settings
# -----------------------------------------------------------------------------
settings-title = Settings
settings-general = General
settings-account = Account
settings-notifications = Notifications
settings-privacy = Privacy
settings-security = Security

# -----------------------------------------------------------------------------
# Settings navigation of the assistant shell (#3293)
# -----------------------------------------------------------------------------
settings-persona = Persona
settings-back-to-chat = Back to conversation
settings-sign-out = Sign out
settings-language = Language
settings-theme = Theme
settings-theme-light = Light
settings-theme-dark = Dark
settings-theme-system = System
settings-save = Save Changes
settings-saved = Settings saved successfully
settings-create-api-key = Create API Key
settings-api-key-name = Key Name
settings-api-key-scopes = Scopes (comma-separated)
settings-api-key-scopes-hint = Leave empty for the default "user" scope.
settings-api-key-expiry = Expires in (days)
settings-api-key-expiry-hint = Leave empty for no expiration.
settings-add-webhook = Add Webhook
settings-webhook-url = Webhook URL
settings-webhook-events = Events (comma-separated)
settings-webhook-events-hint = Leave empty to receive all events.
settings-timezone = Timezone
settings-date-format = Date Format
settings-time-format = Time Format

# -----------------------------------------------------------------------------
# Settings - Language & Localization
# -----------------------------------------------------------------------------
settings-language-desc = Choose your preferred language
settings-display-language = Display Language
settings-language-affects = Affects all text in the application
settings-date-format-desc = How dates are displayed
settings-time-format-desc = 12-hour or 24-hour clock
settings-language-changed = Language changed successfully
settings-reload-required = Page reload required to apply changes

# Settings - Profile
settings-profile-desc = Manage your personal information and preferences
settings-profile-photo = Profile Photo
settings-profile-photo-desc = Your profile photo is visible to other users
settings-upload-photo = Upload Photo
settings-remove-photo = Remove
settings-basic-info = Basic Information
settings-display-name = Display Name
settings-username = Username
settings-email-address = Email Address
settings-bio = Bio
settings-bio-placeholder = Tell us about yourself...
settings-contact-info = Contact Information
settings-phone-number = Phone Number
settings-location = Location
settings-website = Website

# Settings - Security
settings-security-desc = Protect your account with enhanced security
settings-change-password = Change Password
settings-change-password-desc = Update your password regularly for better security
settings-current-password = Current Password
settings-new-password = New Password
settings-confirm-password = Confirm New Password
settings-update-password = Update Password
settings-2fa = Two-Factor Authentication
settings-2fa-desc = Add an extra layer of security to your account
settings-authenticator-app = Authenticator App
settings-authenticator-desc = Use an authenticator app for 2FA codes
settings-enable-2fa = Enable 2FA
settings-disable-2fa = Disable 2FA
settings-active-sessions = Active Sessions
settings-active-sessions-desc = Manage your active login sessions
settings-this-device = This device
settings-terminate-session = Terminate
settings-terminate-all = Terminate All Other Sessions

# Settings - Appearance
settings-appearance = Appearance
settings-appearance-desc = Customize how the application looks
settings-theme-selection = Theme
settings-theme-selection-desc = Choose your preferred color theme
settings-theme-blue = Blue
settings-theme-purple = Purple
settings-theme-green = Green
settings-theme-orange = Orange
settings-layout-preferences = Layout Preferences
settings-compact-mode = Compact Mode
settings-compact-mode-desc = Reduce spacing for more content
settings-show-sidebar = Show Sidebar
settings-show-sidebar-desc = Always show navigation sidebar
settings-animations = Animations
settings-animations-desc = Enable UI animations and transitions

# Settings - Notifications
settings-notifications-title = Notifications
settings-notifications-desc = Control how you receive notifications
settings-email-notifications = Email Notifications
settings-direct-messages = Direct Messages
settings-direct-messages-desc = Receive email for new direct messages
settings-mentions = Mentions
settings-mentions-desc = Receive email when someone mentions you
settings-weekly-digest = Weekly Digest
settings-weekly-digest-desc = Get a weekly summary of activity
settings-marketing = Marketing
settings-marketing-desc = Receive news and product updates
settings-push-notifications = Push Notifications
settings-enable-push = Enable Push Notifications
settings-enable-push-desc = Receive browser push notifications
settings-notification-sound = Sound
settings-notification-sound-desc = Play sound for notifications
settings-in-app-notifications = In-App Notifications

# Settings - Storage
settings-storage = Storage
settings-storage-desc = Manage your storage usage
settings-storage-usage = Storage Usage
settings-storage-used = { $used } of { $total } used
settings-storage-upgrade = Upgrade Storage

# Settings - Privacy
settings-privacy-title = Privacy
settings-privacy-desc = Control your privacy settings
settings-data-collection = Data Collection
settings-analytics = Analytics
settings-analytics-desc = Help us improve by sending anonymous usage data
settings-crash-reports = Crash Reports
settings-crash-reports-desc = Automatically send crash reports
settings-download-data = Download Your Data
settings-download-data-desc = Get a copy of all your data
settings-delete-account = Delete Account
settings-delete-account-desc = Permanently delete your account and all data
settings-delete-account-warning = This action cannot be undone

# Settings - Billing
settings-billing = Billing
settings-billing-desc = Manage your subscription and payment methods
settings-current-plan = Current Plan
settings-free-plan = Free Plan
settings-pro-plan = Pro Plan
settings-enterprise-plan = Enterprise Plan
settings-upgrade-plan = Upgrade Plan
settings-payment-methods = Payment Methods
settings-add-payment = Add Payment Method
settings-billing-history = Billing History

# -----------------------------------------------------------------------------
# OAuth Account Linking (Settings)
# -----------------------------------------------------------------------------
oauth-connected-accounts = Connected Accounts
oauth-connect = Connect
oauth-unlink = Unlink
oauth-not-connected = Not connected
oauth-linked = Linked
oauth-no-accounts = No accounts linked yet.
oauth-loading = Loading linked accounts…

## Payment cards (Stripe SetupIntent)
cards-title = Payment & Cards
cards-saved = Saved cards
cards-hint = Cards are stored securely by our payment provider. Card numbers never reach our servers.
cards-add = Add card
cards-add-first = Add your first card
cards-none = No cards saved yet
cards-empty-hint = Add a card to enable automatic billing and faster checkouts. You will be redirected to our secure payment provider to enter your card details.
cards-default = Default
cards-set-default = Set default
cards-default-btn = Default card
cards-remove = Remove
cards-remove-confirm = Remove this card?
cards-expires = Expires
cards-load-error = Could not load saved cards.
cards-add-error = Could not add a card
cards-default-error = Could not update default
cards-remove-error = Could not remove card
cards-default-updated = Default card updated
cards-removed = Card removed

# Settings → Model (#2568)
mdl-title = Model
mdl-subtitle = Where the bot thinks. Choose a model that runs on this machine, your own provider endpoint, the free hosted model, or your subscription agent.
mdl-current = Current model
mdl-where = Where the bot thinks
mdl-local = On this computer
mdl-own = Your server or provider key
mdl-free = Free hosted model
mdl-active = In use
mdl-endpoint = Endpoint URL
mdl-model = Model
mdl-key = API key
mdl-key-stored = key stored
mdl-test = Test
mdl-save = Save
mdl-test-ok = Reachable, latency %ms ms
mdl-test-fail = Failed: %e
mdl-testing = Testing…
mdl-saving = Saving…
mdl-saved = Saved. Takes effect from the next message.
mdl-swapped = Ready. The new model is now active.
mdl-restart = Saved. Restart the app to use the new model.
mdl-admin-only = Only the administrator can change the model.
mdl-loading = Loading…
mdl-local-active = Active local model: %m
mdl-local-hint = Pick a model on the On-device AI page, then it can be used here.
mdl-local-open = Open On-device AI
mdl-free-note = Everything you write and attach is sent to %h.
mdl-inconsistent = The model configuration is inconsistent.
mdl-restore-free = Restore free model
mdl-confirm-external = What you write and attach will be sent to %h, outside this computer. Continue?
mdl-scope-machine = On this computer
mdl-scope-network = Your organization's server (%h)
mdl-scope-external = An external host (%h)
mdl-unavailable = This server does not expose the model API.
mdl-acp = Subscription agent
mdl-acp-hint = The agent runs apart from the rest of the system, in an isolated virtual machine on this computer. Your subscription answers through it, and you pick it in the chat engine menu.
mdl-acp-none = No subscription account is connected yet.
mdl-acp-connect = Connect an account
mdl-acp-use = Use in chat
mdl-acp-used = The chat now uses %a.

mdl-acp-scope = In use in the chat, in the isolated space on this computer.
mdl-acp-retry = Try again
mdl-acp-store-fail = This browser does not let the page save the chat engine choice.
mdl-local-failed = The local model %m failed to start. %e
mdl-fail-too-old = The inference engine is older than this model. Update the local engine on the On-device AI page and try again.
mdl-fail-memory = There is not enough free memory for this model. Pick a smaller one on the On-device AI page.
mdl-fail-integrity = The engine files changed since the install. Reinstall the local engine on the On-device AI page.
mdl-fail-generic = The model could not be started.
mdl-local-retry = Try local again
mdl-local-retrying = Starting the local model again…
mdl-local-retry-ok = The local model is running again.
mdl-local-use-free = Use free model
# Settings → Model: sampling, response cache and the engine values (#3236)
mdl-cache-title = Response cache
mdl-cache-subtitle = Reuse an answer for the same question instead of paying for it twice.
mdl-cache-enabled = Cache answers
mdl-cache-semantic = Match similar questions, not only identical text
mdl-cache-semantic-note = Needs the embedding engine installed on this computer.
mdl-cache-threshold = Similarity threshold
mdl-cache-threshold-hint = A question at least this similar to a cached one reuses its answer. Default: %v.
mdl-cache-ttl = Keep an answer for (seconds)
mdl-cache-save = Save cache
mdl-cache-saved = Cache saved. Takes effect from the next message.
mdl-cache-invalid-threshold = The threshold must be above 0 and at most 1.
mdl-cache-invalid-ttl = The lifetime must be between %min and %max seconds.
mdl-temp-title = Generation
mdl-temp-label = Temperature
mdl-temp-hint = 0 keeps answers close to the source, 2 makes them vary more (default %v). The chat request still sends the provider default until the pipeline reads this value.
mdl-temp-invalid = The temperature must be between 0 and 2.
mdl-temp-save = Save generation
mdl-temp-saved = Generation saved.
mdl-derived-title = Advanced: values the engine sets
mdl-derived-subtitle = These come from the installed engine and this computer, not from a setting. They help diagnose the local model and cannot be edited here.
mdl-derived-source-engine = installed engine
mdl-derived-source-host = this computer
mdl-derived-source-model = the model file
mdl-derived-source-limits = run limits
mdl-derived-source-stack = installer stack layout
mdl-tuning-loading = Loading…
mdl-tuning-unavailable = This server does not expose the model settings API.
# Settings → Model — provider picker and per-key models (#2568)
mdl-prov-intro = Pick the provider. The address fills itself in; you only choose the model and paste the key.
mdl-prov-search = Search providers
mdl-prov-connect = Connect
mdl-prov-none = No provider by that name.
mdl-prov-org-title = Your organization's server
mdl-prov-org-desc = Any server compatible with the OpenAI API (vLLM, Ollama, LM Studio, Azure…)
mdl-prov-add = Add
mdl-prov-back = All providers
mdl-prov-address = Address
mdl-prov-auto = automatic
mdl-prov-url-ph = https://server.example/v1/chat/completions
mdl-prov-model-list = Model list
mdl-prov-other = Other model…
mdl-prov-other-ph = Exact model name
mdl-prov-get-key = Where to get it
mdl-prov-key-ph = Paste the key here
mdl-prov-key-opt = Leave empty if the server needs no key.
mdl-prov-key-again = A key is stored. Paste the key again to save.
mdl-prov-sent = What you write and attach goes to %h, outside this computer.
mdl-prov-said = The provider said:
mdl-prov-test = Test connection
mdl-prov-use = Use this provider
mdl-prov-url-needed = Enter the server address.
mdl-prov-model-needed = Choose the model.
mdl-prov-key-needed = Paste the API key.
mdl-err-key-refused = the key was refused
mdl-err-provider-refused = the provider refused the request: check the key and the model
mdl-err-not-found = model or address not found
mdl-err-limit = usage limit reached
mdl-err-no-answer = the server did not answer
mdl-err-timeout = the server took too long
mdl-prov-desc-openai = GPT models
mdl-prov-desc-xai = Grok models
mdl-prov-desc-kimi = Kimi models
mdl-prov-desc-zhipu = GLM models
mdl-prov-desc-hunyuan = Hunyuan models
mdl-prov-desc-minimax = MiniMax models
mdl-prov-desc-anthropic = Claude Opus, Sonnet and Haiku
mdl-prov-desc-gemini = Gemini through Google AI Studio
mdl-prov-desc-meta = Llama through Meta's API
mdl-prov-desc-mistral = Mistral Large and Small (Europe)
mdl-prov-desc-deepseek = DeepSeek Chat and Reasoner
mdl-prov-desc-qwen = Qwen through Model Studio
mdl-prov-desc-openrouter = Hundreds of models with one key
mdl-prov-desc-groq = Open models with very fast answers
mdl-km-title = Models for this key
mdl-km-fetch = Fetch models
mdl-km-hint = Fetch the models this key unlocks and switch on the ones that should appear in the chat menu.
mdl-km-unavailable = Model discovery is not available on this server.
mdl-km-no-match = No model by that name.
mdl-km-filter = Filter models
mdl-km-count = %n of %t on
mdl-km-save = Save models
mdl-km-fetch-fail = Could not fetch the models (%e).
mdl-km-empty = The provider returned no models.
mdl-km-fetching = Fetching models…
mdl-km-saving = Saving…
mdl-km-saved = Models saved. The ones switched on appear in the chat menu.
mdl-km-save-fail = Could not save (%e).
mdl-km-stored = With the key field empty, the search uses the stored key.

# Settings → Instructions, Shortcuts, Text size (#2568)
instr-title = Custom instructions
instr-subtitle = Tell the assistant about yourself and how you want it to respond.
instr-enabled = Enable custom instructions
instr-enabled-desc = When off, the assistant answers without these instructions.
instr-about = What should the assistant know about you?
instr-about-placeholder = Role, language, context, preferences…
instr-response = How should the assistant respond?
instr-response-placeholder = Tone, level of detail, format…
instr-save = Save
instr-saving = Saving…
instr-saved = Saved.
instr-save-failed = Could not save: %e
instr-loading = Loading…
instr-load-failed = Could not load: %e
instr-unavailable = This server does not expose custom instructions.

# Settings → Persona identity + memory master switch (#3261)
# Same payload as the assistant shell: name, icon, photo, about, response, enabled.
persona-title = Assistant identity
persona-subtitle = The name and face the assistant shows in the conversation header, in every new conversation.
persona-name = Assistant name
persona-name-placeholder = E.g. Department assistant
persona-icon-label = Icon or photo
persona-icon-robot = Robot
persona-icon-spark = Spark
persona-icon-building = Public building
persona-icon-book = Book
persona-icon-shield = Shield
persona-icon-feather = Feather
persona-icon-leaf = Leaf
persona-icon-compass = Compass
persona-photo-hint = A PNG, JPEG or WebP image up to 10 MB. The photo is cropped to a square and stored with your profile.
persona-photo-upload = Upload photo
persona-photo-change = Change photo
persona-photo-invalid = Choose a PNG, JPEG or WebP image up to 10 MB.
persona-styles = Start from a style
persona-style-professional = Professional
persona-style-friendly = Friendly
persona-style-direct = Direct
persona-style-teaching = Teaching
persona-style-technical = Technical
persona-style-professional-text = Answer in formal, objective English, with bullet points when they help. Cite the source when you use a document.
persona-style-friendly-text = Be warm and approachable, with a conversational, positive tone, without losing usefulness.
persona-style-direct-text = Get straight to the point. Short answers, no padding, no repeating the question.
persona-style-teaching-text = Explain step by step, with simple examples, as if to someone learning the subject.
persona-style-technical-text = Use technical terms precisely and show the reasoning when the answer depends on a calculation or a rule.
memory-master-title = Use memory
memory-master-desc = When off, the assistant neither reads nor saves memories.
memory-master-off-note = Memory is off: new conversations start with no remembered facts and nothing new is saved. Nothing was deleted — the facts below stay stored and come back when you turn memory on again.
memory-master-saving = Saving…
memory-master-saved-on = Memory is on: the assistant reads and saves memories again.
memory-master-saved-off = Memory is off: nothing is read or saved, stored facts are kept.
memory-master-failed = Could not change the memory setting. Try again.
memory-syncing = Syncing…
memory-synced = Synced
memory-sync-signed-out = Not signed in
memory-empty = Nothing remembered yet. The assistant adds facts as you chat; search or filter above.
memory-edit = Edit
memory-forget = Forget
memory-edit-value-aria = Edit memory value
memory-scope-aria = Memory scope
memory-clear-confirm = Forget every remembered fact, on the server and in this browser?
sc-subtitle = Press Shift + ? anywhere in the suite to open this list.
sc-group-general = General
sc-group-drive = Drive
sc-note = Shortcuts are ignored while you are typing in a field, so they never interrupt a message or a form.
ts-title = Text size
ts-desc = Choose how large text appears across the suite
ts-small = Small
ts-default = Default
ts-large = Large
ts-xlarge = Extra large
# Settings → Appearance: chat background pattern
chatbg-title = Chat background
chatbg-desc = Choose the pattern behind your conversations
chatbg-none = None
chatbg-image = Paper
chatbg-dots = Dots
chatbg-microdots = Micro dots
chatbg-grid = Grid
chatbg-blueprint = Blueprint
chatbg-weave = Weave
chatbg-mosaic = Mosaic

# semantic i18n key (#2542)
settings-network-participation-desc = Control whether this installation participates in the peer network

# semantic i18n key (#2542)
settings-p2p-network = P2P Network

# semantic i18n key (#2542)
settings-network-mode-label = Network mode

# semantic i18n key (#2542)
settings-network-mode-p2p = P2P (recommended)
settings-network-p2p-description = Offline mode keeps every connection on <code>127.0.0.1</code> and shared links work on your local network only.<br />P2P enables future features such as free shared-link relaying and peer discovery. No data leaves this machine until you explicitly share something.
settings-network-p2p-restart-hint = This preference is saved locally and takes effect after the app restarts. The relay endpoint is fixed (<code id="network-relay-host">peer.generalbots.org</code>); peer and home-site resolution always uses it, so no manual configuration is required.

# semantic i18n key (#2542)
settings-role-viewer = Viewer

# semantic i18n key (#2542)
settings-register-dns-hostname = Register DNS Hostname

# semantic i18n key (#2542)
settings-dns-aaaa-ipv6 = AAAA (IPv6)

# semantic i18n key (#2542)
settings-dns-cname = CNAME

# semantic i18n key (#2542)
settings-create-token = Create token

# semantic i18n key (#2542)
settings-system-preview-desc = Preview mode and version information for this deployment

# semantic i18n key (#2542)
settings-system-preview-surface-desc = Controls how much surface is revealed, not what is installed.

# semantic i18n key (#2542)
settings-system-preview-toggle-desc = Reveals apps in preview and the full settings tree. Off keeps only the essential settings for this edition.

# semantic i18n key (#2542)
settings-component-versions = Component versions

# semantic i18n key (#2542)
settings-component-versions-desc = BotServer, BotUI and service versions for this installation

# semantic i18n key (#2542)
settings-open-versions = Open Versions

# semantic i18n key (#2542)
settings-on-device-ai = On-device AI

# semantic i18n key (#2542)
settings-operating-system = Operating System

# semantic i18n key (#2542)
settings-ledger = Ledger

# semantic i18n key (#2542)
settings-updates = Updates

# semantic i18n key (#2542)
settings-this-workspace = This workspace

# semantic i18n key (#2542)
settings-loading-identity = Loading identity…

# semantic i18n key (#2542)
settings-plan-placeholder = Plan: —

# semantic i18n key (#2542)
settings-preview-placeholder = Preview: —

# semantic i18n key (#2542)
settings-oda-subtitle = Models that run on this machine. Download a model that fits the hardware and activate it: the local engine loads it right away. No API keys are used here.

# semantic i18n key (#2542)
settings-oda-detecting-hardware = Detecting hardware…

# semantic i18n key (#2542)
settings-oda-recommended-for-machine = Recommended for this machine

# semantic i18n key (#2542)
settings-oda-activate = Activate

# semantic i18n key (#2542)
settings-oda-models = Models

# semantic i18n key (#2542)
settings-oda-model = Model

# semantic i18n key (#2542)
settings-oda-params = Params

# semantic i18n key (#2542)
settings-oda-quant = Quant

# semantic i18n key (#2542)
settings-oda-min-vram = Min VRAM

# semantic i18n key (#2542)
settings-oda-loading-models = Loading models…

# semantic i18n key (#2542)
settings-date-format-mm-dd-yyyy-us = MM/DD/YYYY (US)

# semantic i18n key (#2542)
settings-date-format-dd-mm-yyyy-eu-br = DD/MM/YYYY (EU/BR)

# semantic i18n key (#2542)
settings-date-format-yyyy-mm-dd-iso = YYYY-MM-DD (ISO)

# semantic i18n key (#2542)
settings-timezone-america-new-york = New York (GMT-5)

# semantic i18n key (#2542)
settings-timezone-america-los-angeles = Los Angeles (GMT-8)

# semantic i18n key (#2542)
settings-timezone-europe-london = London (GMT+0)

# semantic i18n key (#2542)
settings-timezone-europe-paris = Paris (GMT+1)

# semantic i18n key (#2542)
settings-timezone-asia-tokyo = Tokyo (GMT+9)

# semantic i18n key (#2542)
settings-desktop-wallpaper = Desktop Wallpaper

# semantic i18n key (#2542)
settings-desktop-wallpaper-desc = Choose the background displayed on your desktop

# semantic i18n key (#2542)
settings-organizations-bots = Organizations & Bots

# semantic i18n key (#2542)
settings-organizations-bots-desc = Manage your organizations and bot hierarchy

# semantic i18n key (#2542)
settings-current-organization = Current Organization

# semantic i18n key (#2542)
settings-current-organization-desc = Select the organization you want to manage

# semantic i18n key (#2542)
settings-loading-organizations = Loading organizations...

# semantic i18n key (#2542)
settings-bot-tree = Bot Tree

# semantic i18n key (#2542)
settings-bot-tree-desc = Bots belonging to the selected organization

# semantic i18n key (#2542)
settings-loading-bots = Loading bots...

# semantic i18n key (#2542)
settings-storage-sync-desc = Manage your storage and sync settings

# semantic i18n key (#2542)
settings-knowledge = Knowledge

# semantic i18n key (#2542)
settings-drive-files-as-context = Use all Drive files as knowledge context

# semantic i18n key (#2542)
settings-drive-files-as-context-desc = When enabled (the default), the names of your recent Drive files travel with each chat turn so the assistant can use them as context. Turn it off to keep Drive out of the prompt.

# semantic i18n key (#2542)
settings-loading-storage-information = Loading storage information...

# semantic i18n key (#2542)
settings-connected-cloud-storage = Connected Cloud Storage

# semantic i18n key (#2542)
settings-loading-storage-connections = Loading storage connections...

# semantic i18n key (#2542)
settings-os-subtitle = Low-level host settings and tools for this shell installation

# semantic i18n key (#2542)
settings-os-host-identity-desc = Host identity, kernel and timezone

# semantic i18n key (#2542)
settings-os-kernel = Kernel

# semantic i18n key (#2542)
settings-os-architecture = Architecture

# semantic i18n key (#2542)
settings-os-host-readonly-hint = Hostname and timezone are read-only in this phase. Use the Terminal app or the host tools in the kiosk image to change them.

# semantic i18n key (#2542)
settings-os-services-desc = Start, stop and restart host services

# semantic i18n key (#2542)
settings-os-load-services-hint = Open the panel to load services.

# semantic i18n key (#2542)
settings-os-disk-usage-desc = Disk usage for mounted filesystems

# semantic i18n key (#2542)
settings-os-load-storage-hint = Open the panel to load storage.

# semantic i18n key (#2542)
settings-os-log-files = Log files

# semantic i18n key (#2542)
settings-os-log-files-desc = Files this installation writes, with location and size

# semantic i18n key (#2542)
settings-os-load-log-files-hint = Open the panel to load log files.

# semantic i18n key (#2542)
settings-os-tail-log-desc = Tail the last 200 lines of a service log

# semantic i18n key (#2542)
settings-os-reload = Reload

# semantic i18n key (#2542)
settings-os-restart-service-title = Restart service

# semantic i18n key (#2542)
settings-os-the-service = the service

# semantic i18n key (#2542)
settings-os-service-name = Service name

# semantic i18n key (#2542)
settings-os-restart-action = Restart

# semantic i18n key (#2542)
settings-os-restart-confirm-message = Restart <strong id="os-restart-service-name" data-i18n="settings-os-the-service">the service</strong>? Type the service name to confirm; the restart is written to the audit log.

# semantic i18n key (#2542)
settings-profile-directory-managed = Managed by the Zitadel directory

# semantic i18n key (#2542)
settings-profile-open-directory-profile = Open directory profile

# semantic i18n key (#2542)
settings-profile-public-title = Public Profile

# semantic i18n key (#2542)
settings-profile-public-desc = How you appear on your General Bots home page

# semantic i18n key (#2542)
settings-profile-public-display-name = Public Display Name

# semantic i18n key (#2542)
settings-profile-public-url-label = Your profile URL will be

# semantic i18n key (#2542)
settings-profile-coming-soon = Coming soon

# semantic i18n key (#2542)
settings-profile-public-bio = Public Bio

# semantic i18n key (#2542)
settings-profile-public-url-placeholder = your-name.generalbots.org

# semantic i18n key (#2542)
settings-profile-language-region = Language & region

# semantic i18n key (#2542)
settings-profile-public-url-hint-html = The page will be live at <strong><span id="public-profile-url-hint" data-i18n="settings-profile-public-url-placeholder">your-name.generalbots.org</span></strong> once the General Bots home-site relay ships (#1867).

# semantic i18n key (#2542)
settings-security-directory-note = Identity, sessions and 2FA live in the Zitadel directory

# semantic i18n key (#2542)
settings-security-open-directory-security = Open directory security

# semantic i18n key (#2542)
settings-security-connected-devices = Connected Devices

# semantic i18n key (#2542)
settings-security-connected-devices-desc = Devices that have accessed your account

# semantic i18n key (#2542)
settings-security-local-data = Local data

# semantic i18n key (#2542)
settings-security-local-data-desc = This installation keeps everything on this device.

# semantic i18n key (#2542)
settings-security-export-local-data = Export local data

# semantic i18n key (#2542)
settings-security-export-local-data-desc = Download the data stored on this device

# semantic i18n key (#2542)
settings-security-clear-local-cache = Clear local cache

# semantic i18n key (#2542)
settings-security-clear-local-cache-desc = Removes cached settings and drafts stored in this browser profile

# semantic i18n key (#2542)
settings-security-clear-cache-action = Clear cache

# semantic i18n key (#2542)
settings-shared-links-subtitle = Choose how a public file link reaches the person you send it to

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-title = Only this machine is reachable right now.

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-body-html = A copied loopback link (<code>127.0.0.1</code>) opens on the recipient's own computer, not yours. Use a LAN address, set a domain, or wait for the free General Bots address before sharing a link outside this machine.

# semantic i18n key (#2542)
settings-shared-links-lan-title = This network

# semantic i18n key (#2542)
settings-shared-links-lan-desc = Anyone on your Wi-Fi or wired network

# semantic i18n key (#2542)
settings-shared-links-on-this-computer = On this computer

# semantic i18n key (#2542)
settings-shared-links-on-this-network = On this network

# semantic i18n key (#2542)
settings-shared-links-lan-detail = Works for anyone on the same network. Nothing leaves this machine.

# semantic i18n key (#2542)
settings-shared-links-lan-config-title = Configuration

# semantic i18n key (#2542)
settings-shared-links-lan-config-body-html = This tier is on by default: the local server listens on all interfaces. Open the network address from another device on the same network. If device-to-device traffic is blocked, allow inbound TCP port <code id="shared-links-port">8080</code> on this computer.

# semantic i18n key (#2542)
settings-shared-links-lan-config-local-html = If the <code>.local</code> name does not resolve, use this computer's IPv4 address instead (for example <code>http://192.168.1.20:8080</code>).

# semantic i18n key (#2542)
settings-shared-links-domain-title = My own domain

# semantic i18n key (#2542)
settings-shared-links-domain-desc = A name you control, reachable from the internet

# semantic i18n key (#2542)
settings-shared-links-public-link = Public link

# semantic i18n key (#2542)
settings-shared-links-domain-not-configured = Not configured — new links fall back to the local address above.

# semantic i18n key (#2542)
settings-shared-links-domain-config-title = How to configure

# semantic i18n key (#2542)
settings-shared-links-domain-config-dns-html = Point a DNS record (for example <code>files.example.com</code>) at this computer's public address.

# semantic i18n key (#2542)
settings-shared-links-domain-config-url-html = Set the public base URL for this installation: <pre><code>PUBLIC_BASE_URL=https://files.example.com</code></pre> or, in the product file: <pre><code>public_base_url=https://files.example.com</code></pre>

# semantic i18n key (#2542)
settings-shared-links-domain-config-restart = Restart the desktop app so new share links are composed against the domain; existing links keep their tokens.

# semantic i18n key (#2542)
settings-shared-links-domain-config-hint = The registrar token stays in the local vault and is never written to logs. Automatic DNS refresh and TLS certificates are part of the domain-provider work tracked in this issue; until that lands, keep the record updated at your registrar.

# semantic i18n key (#2542)
settings-shared-links-free-title = Free General Bots address

# semantic i18n key (#2542)
settings-shared-links-free-desc = A name provided by General Bots, no domain needed

# semantic i18n key (#2542)
settings-shared-links-free-unavailable-html = Not available yet. The desktop works offline, so this tier needs a free DNS zone and a relay for machines that cannot be reached directly. It ships disabled with the <code>botpublic</code> work tracked in #1864.

# semantic i18n key (#2542)
settings-shared-links-free-what-title = What it will do

# semantic i18n key (#2542)
settings-shared-links-free-what-body-html = The free account will hold a name — not your files. When a machine cannot be reached directly, the managed relay (<code id="shared-links-relay-host">peer.generalbots.org</code>) keeps only an encrypted copy of the shared file and that copy expires. No manual relay configuration is required.

# semantic i18n key (#2542)
settings-shared-links-peer-title = Master peer switch

# semantic i18n key (#2542)
settings-shared-links-peer-desc-html = Stop all P2P traffic for this installation. Offline mode keeps every connection on <code>127.0.0.1</code>.

# semantic i18n key (#2542)
settings-shared-links-offline-default = Offline (default)

# semantic i18n key (#2542)
settings-shared-links-p2p-opt-in = P2P (opt-in)

# semantic i18n key (#2542)
settings-shared-links-relay-hint-html = The relay endpoint is fixed (<code>peer.generalbots.org</code>). Changing this setting may require restarting the app to take full effect.

# semantic i18n key (#2542)
settings-shared-links-check-again = Check again

# semantic i18n key (#2542)
settings-admin-bots-loading = Loading bots...

# semantic i18n key (#2542)
settings-admin-domain-configuration = Domain Configuration

# semantic i18n key (#2542)
settings-admin-audit-loading = Loading audit log...

# semantic i18n key (#2542)
settings-updates-subtitle = Check the latest GitHub release and jump to the official download

# semantic i18n key (#2542)
settings-updates-desktop-title = Desktop updates

# semantic i18n key (#2542)
settings-updates-desktop-checks-html = The app checks <code>github.com/generalbots/generalbots/releases/latest</code>. Installing is always opt-in.

# semantic i18n key (#2542)
settings-updates-check-startup = Check for updates at startup

# semantic i18n key (#2542)
settings-updates-check-startup-desc = Runs at most once a day and only shows a notification. You can still use “Check now” when this is off.

# semantic i18n key (#2542)
settings-updates-current-version = Current version

# semantic i18n key (#2542)
settings-updates-never = Never

# semantic i18n key (#2542)
settings-updates-check-now = Check now

# semantic i18n key (#2542)
settings-updates-view-release-notes = View release notes

# semantic i18n key (#2542)
settings-updates-not-checked-yet = Not checked yet.

# semantic i18n key (#2542)
settings-versions-subtitle = Component versions and update availability

# semantic i18n key (#2542)
settings-versions-loading = Loading version information...

# semantic i18n key (#2542)
settings-ledger-description = Every terminal and browser action, with the consent decision, outcome and screenshot path.

# semantic i18n key (#2542)
settings-ledger-actions-title = Actions ledger

# semantic i18n key (#2542)
settings-ledger-tab-terminal = Terminal

# semantic i18n key (#2542)
settings-ledger-tab-browser = Browser

# semantic i18n key (#2542)
settings-ledger-tab-budgets = Budgets

# semantic i18n key (#2542)
settings-ledger-tab-ttft = TTFT

# semantic i18n key (#2542)
settings-integrations-subtitle = Connect external services and manage API access

# semantic i18n key (#2542)
settings-open-integrations = Open Integrations

# semantic i18n key (#2542)
settings-personal-access-tokens = Personal access tokens

# semantic i18n key (#2542)
settings-personal-tokens-desc = Tokens you mint for calling the API as yourself (<code>gb_…</code>). Model-provider keys live in the Integrations app.

# semantic i18n key (#2542)
settings-no-api-keys = No API keys created yet

# semantic i18n key (#2542)
settings-webhooks-title = Webhooks

# semantic i18n key (#2542)
settings-no-webhooks = No webhooks configured

# semantic i18n key (#2542)
settings-full-catalog = Full catalog

# semantic i18n key (#2542)
settings-loading-mcp-servers = Loading MCP servers

# semantic i18n key (#2542)
settings-agent-skills = Agent Skills

# semantic i18n key (#2542)
settings-import-skill = Import skill

# semantic i18n key (#2542)
settings-loading-skills = Loading skills

# semantic i18n key (#2542)
settings-ai-accounts-subtitle = Claude Code and ChatGPT plan subscriptions are per user. Credentials stay in your agent VM or the local vault; only the status and display metadata are stored here.

# semantic i18n key (#2542)
settings-subscription-accounts = Subscription accounts

# semantic i18n key (#2542)
settings-ai-accounts-desc = Connect an account, then assign it to a Vibe agent type

# semantic i18n key (#2542)
settings-loading-ai-accounts = Loading AI accounts…

# Per-agent model toggles and "use in chat" (#3260)
settings-ai-accounts-models-hint = Connected agents list the models that appear in the chat menu.
settings-ai-models-title = Models in the chat menu
settings-ai-models-tip = Switch on the models of this agent that should appear in the chat menu.
settings-ai-models-count = { $on } of { $total } on
settings-ai-models-agent-default = Agent default
settings-ai-models-default-chip = Default
settings-ai-models-loading = Reading the agent's models…
settings-ai-models-empty = The agent reported no models.
settings-ai-models-read-failed = Could not read the agent's models:
settings-ai-models-saving = Saving…
settings-ai-models-saved = Saved.
settings-ai-models-save-failed = Could not save:
settings-ai-models-not-linked = No account is linked for this agent yet. Connect it above and its models will appear here.
settings-ai-models-off-hint = A model switched off leaves the chat menu; a conversation that still has it selected is refused as switched off and points back here.
settings-ai-models-preview-title = Models this agent offers
settings-ai-models-preview-tip = Connect the account above to choose which of these models appear in the chat menu.
settings-ai-models-preview-hint = Read-only for now: the chat menu only lists models of a connected agent. These are the models it will offer once you connect it above.
settings-ai-use-chat = Use in chat
settings-ai-use-chat-done = In use in the chat: new conversations start with this agent, and the Agent switch turns on.
settings-ai-use-chat-failed = Could not set the chat model:
settings-ai-use-for-vibe = Use for Vibe
settings-ai-status-linked = Connected
settings-ai-status-connecting = Connecting…
settings-ai-status-expired = Expired
settings-ai-status-error = Connection failed
settings-ai-status-off = Not connected
settings-ai-no-providers = No AI account providers are available in this build.
settings-ai-unavailable = AI accounts unavailable:
settings-ai-none-connected = No subscription account is connected yet.
settings-ai-connect-starting = Starting the sign-in…
settings-ai-code-message = Code: { $code } — open the URL and enter this code in your browser.
settings-ai-pair-code = Pairing code: { $code } — open the General Bots browser extension → Free AI Router and enter it.
settings-ai-code-placeholder = Paste the authorization code
settings-ai-submit-code = Submit code
settings-ai-no-active-bot = No active bot; open a bot first.
settings-ai-vibe-assigned = { $provider } assigned to the { $agent } Vibe slot ({ $model }).
settings-ai-desc-claude = Runs the Claude Code CLI inside your agent VM; the credential never leaves it.
settings-ai-desc-chatgpt = Uses your ChatGPT plan through the local OAuth loopback; the token lives in Vault.
settings-ai-desc-codex = Codex CLI subscription flow (setup in progress).
settings-ai-desc-antigravity = Antigravity account flow (setup in progress).
settings-ai-desc-free = Uses free AI providers through the General Bots browser extension; credentials stay in your browser.
settings-ai-desc-generic = AI account subscription.
settings-ai-vibe-reasoning = Reasoning
settings-ai-vibe-agentic = Agentic
settings-ai-vibe-fast = Fast

# semantic i18n key (#2542)
settings-vibe-subtitle = Assign an LLM provider to each Vibe agent type. Providers are defined in Integrations → Model providers (BYOK) or the Cloud store.

# semantic i18n key (#2542)
settings-agent-llm-providers = Agent LLM Providers

# semantic i18n key (#2542)
settings-agent-llm-providers-desc = Each agent type routes its runs to the provider selected here for this branch

# semantic i18n key (#2542)
settings-loading-agent-providers = Loading agent providers…

# semantic i18n key (#2542)
settings-privacy-subtitle = Manage your data and privacy settings

# semantic i18n key (#2542)
settings-privacy-preferences = Privacy Preferences

# semantic i18n key (#2542)
settings-profile-visibility = Profile Visibility

# semantic i18n key (#2542)
settings-profile-visibility-desc = Who can see your profile

# semantic i18n key (#2542)
settings-contacts-only = Contacts Only

# semantic i18n key (#2542)
settings-online-status = Online Status

# semantic i18n key (#2542)
settings-online-status-desc = Show when you're online

# semantic i18n key (#2542)
settings-read-receipts = Read Receipts

# semantic i18n key (#2542)
settings-read-receipts-desc = Let others know when you've read messages

# semantic i18n key (#2542)
settings-your-data = Your Data

# semantic i18n key (#2542)
settings-export-data = Export Data

# semantic i18n key (#2542)
settings-export-data-desc = Download all your data in a portable format

# semantic i18n key (#2542)
settings-delete-account-title = Permanently delete your account and all associated data

# semantic i18n key (#2542)
settings-delete-my-account = Delete My Account

# semantic i18n key (#2542)
settings-memory-subtitle = What the assistant remembers about you across conversations

# semantic i18n key (#2542)
settings-remembered-facts = Remembered facts

# semantic i18n key (#2542)
settings-memory-facts-desc = These facts are sent with every message so answers stay consistent between conversations. Remove anything you no longer want the assistant to use.

# semantic i18n key (#2542)
settings-memory-all-scopes = All scopes

# semantic i18n key (#2542)
settings-memory-global-all-bots = Global (all bots)

# semantic i18n key (#2542)
settings-memory-bot-specific = Bot-specific

# semantic i18n key (#2542)
settings-default-scope = default

# semantic i18n key (#2542)
settings-manage-memories = Manage memories

# semantic i18n key (#2542)
settings-manage-memories-desc = Memories are created by the assistant. Edit or remove them here.

# semantic i18n key (#2542)
settings-no-plan-info = No plan information is managed by this deployment.

# semantic i18n key (#2542)
settings-manage-plan-on-cloud = Manage plan on Cloud

# semantic i18n key (#2542)
settings-add-method = Add Method

# semantic i18n key (#2542)
settings-no-payment-method = No payment method on file.

# semantic i18n key (#2542)
settings-add-method-on-cloud = Add Method on Cloud

# semantic i18n key (#2542)
settings-no-invoices = No invoices for this account.

# semantic i18n key (#2542)
settings-view-invoices-on-cloud = View invoices on Cloud

# semantic i18n key (#2542)
settings-skills-placeholder =
    Paste a SKILL.md package:
    ---
    name: deploy-check
    description: Verify a deploy before announcing it
    ---
    1. …
settings-memory-search-placeholder = Search memories…
settings-notification-recipient-placeholder = you@example.com

# semantic i18n key (#2542)
settings-profile-placeholder-display-name = John Doe
settings-profile-placeholder-username = johndoe
settings-profile-placeholder-email = john@example.com
settings-profile-placeholder-public-display-name = Your Name
settings-profile-placeholder-public-bio = A short description visible on your public profile...
settings-profile-placeholder-phone = +1 (555) 000-0000
settings-profile-placeholder-location = City, Country
settings-profile-placeholder-website = https://example.com

# semantic i18n key (#2542)
settings-placeholder-dns-hostname = mybot.example.com
settings-placeholder-dns-target = 192.168.1.1 or target.domain.com
settings-placeholder-api-key-name = Production key
settings-placeholder-api-key-scopes = user, admin
settings-placeholder-api-key-expiry = 90
settings-placeholder-webhook-url = https://example.com/hooks/gb
settings-placeholder-webhook-events = user.created, order.completed
os-update-channel = Channel
os-update-size = Download size
os-update-usb = Install from USB stick
os-update-slot = Active slot: {slot} · channel: {channel} · rollback: {rollback}
weba-title = Site Builder
weba-subtitle = Publish pages with forms to the XRM
weba-site-name = Site name
weba-slug = Slug
weba-create = Create site
weba-refresh = Refresh
weba-domain = Custom domain
weba-domain-save = Set domain
weba-campaign = Campaign link
weba-campaign-save = Create link
weba-publish = Publish
weba-unpublish = Unpublish
weba-preview = Preview
weba-domain-pending = Domain verification pending: 
weba-campaign-created = Campaign link: 
weba-created = Site created: 
weba-published = Site published.
weba-unpublished = Site unpublished.
weba-error = Could not load sites: 
weba-submissions-count = Submissions: 
weba-submissions-campaign = Campaign: 
theme-high-contrast = High contrast
theme-load-failed-title = Theme not changed
theme-load-failed-body = The theme "{ $theme }" could not be loaded. The previous theme was kept.
theme-updated = Theme updated

# Shell switching (assistant / windowed suite)
settings-shell-assistant = Assistant mode
settings-shell-assistant-desc = Return to the chat-first assistant shell. Your conversations stay here.
settings-shell-assistant-open = Open assistant

# Settings → Usage & limits (.ftl keys added for the Settings port)
eng-short-local = Local
eng-short-free = Free
eng-short-own-key = Own key
eng-short-acp = Subscription
eng-group-local = Local models
eng-group-free = Free model
eng-group-own-key = Own keys
eng-group-acp = Subscriptions
eng-detail-acp = Subscription agent
settings-limits = Usage & limits
lim-title = Usage & limits
lim-subtitle = How much each engine can use.
lim-intro = Each engine type has a different limit: subscription quota, your key's spending, the free service limit or this computer's capacity.
lim-engine-types = Engine types
lim-refresh = Refresh
lim-refresh-tip = Read the limits again now
lim-updated = Updated at
lim-refreshing = Refreshing…
lim-refresh-fail = Could not refresh now.
lim-loading = Loading limits…
lim-unavailable = This server does not expose usage limits.
lim-load-fail = Could not load limits: %e
lim-no-data = This engine has not reported limits yet.
lim-none-acp = The agent has not reported the plan quota. Check the agent's account.
lim-none-key = The provider does not report the key's spending. Check the provider's dashboard.
lim-none-free = The free service sets its allowance and does not report it.
lim-none-local = The local model has no usage quota. The limit is this computer's capacity.
lim-local-capacity-live = Generation slots: { $slots }; active: { $active }; waiting: { $interactive } interactive and { $agent } background; average queue wait: { $wait } ms.
lim-w-5h = 5-hour window
lim-w-weekly = Weekly limit
lim-w-daily = Daily limit
lim-w-requests = Requests
lim-w-tokens = Tokens
lim-w-input = Input tokens
lim-w-output = Output tokens
lim-w-plan = Plan quota
lim-within = Within the limit
lim-close = Close to the limit
lim-full = Quota used up
lim-left = %n of %t left
lim-remaining = %n left
lim-limit = Limit %n
lim-renew = RENEWS %s
lim-renews-midnight = RENEWS AT MIDNIGHT
lim-renews-today = RENEWS AT %s

# #3099 — learned skills (agent-authored badge, review, accept)
settings-skills-unavailable = Skills unavailable
settings-skills-unavailable-hint = The sources service did not respond.
settings-skills-load-failed = Could not load skills: { $error }
settings-skills-empty = No skills installed
settings-skills-empty-hint = Paste a SKILL.md package above to teach this bot a reusable procedure.
settings-skills-count = { $installed } skills installed, { $learned } learned from runs
settings-skills-paste-first = Paste a SKILL.md document first
settings-skills-importing = Importing…
settings-skills-imported = Imported { $name }
settings-skills-import-failed = Import failed: { $error }
settings-skill-agent-authored = Authored by agent
settings-skill-run = Learned from run { $run }
settings-skill-version = Version { $version }
settings-skill-review = Review
settings-skill-review-title = Review learned skill
settings-skill-draft = Learned skill document
settings-skill-diff-summary = { $added } added, { $removed } removed
settings-skill-diff-truncated = … { $count } more lines
settings-skill-accept = Accept changes
settings-skill-accepted = Accepted { $name } as version { $version }
settings-skill-accept-failed = Could not accept the review: { $error }
settings-skill-enabled = Enabled
settings-skill-disabled = Disabled
settings-skill-enable = Enable
settings-skill-disable = Disable
settings-skill-remove = Remove
settings-skill-delete = Delete
settings-skill-remove-confirm = Delete skill { $name }? This cannot be undone.
settings-skill-confirm-title = Confirm
settings-skill-removed = Skill { $name } removed
settings-skill-remove-failed = Skill removal failed: { $error }
settings-skill-update-failed = Skill update failed: { $error }
settings-skill-close = Close

# Local inference engine card (#3087) — install, verify and reinstall the
# engine that runs on-device models, ported from the gblite shell.
settings-engine-title = Local engine
settings-engine-checking = Checking…
settings-engine-loading = Checking the local engine…
settings-engine-state-not-installed = Not installed
settings-engine-state-installing = Installing
settings-engine-state-updating = Updating
settings-engine-state-running = Running
settings-engine-state-stopped = Installed, stopped
settings-engine-state-damaged = Files changed
settings-engine-state-update = Update available
settings-engine-state-stalled = Stalled
settings-engine-state-failed = Install failed
settings-engine-needed = Needed to run models on this computer. A download of about { $size } from { $host }.
settings-engine-install = Install the local engine
settings-engine-reinstall = Reinstall the local engine
settings-engine-update = Update the local engine
settings-engine-verify = Verify files
settings-engine-verifying = Verifying the engine files…
settings-engine-verified = The engine files match the installation.
settings-engine-verified-recorded = The engine files were recorded as the baseline for future verification.
settings-engine-build = Engine version: { $build }
settings-engine-update-hint = A newer version of the engine is available ({ $build }). Recent models only open with it. A download of about { $size } from { $host }.
settings-engine-damaged-hint = The engine files changed since the install. Reinstall it to use local models.
settings-engine-progress = { $stage } · { $elapsed }
settings-engine-stalled-hint = The install has not finished after { $elapsed }. It may still be running in the background; reload the page to check again.
settings-engine-started = The install started. It continues even if you leave this page.
settings-engine-blocked-running = An install is already running. Wait for it to finish.
settings-engine-blocked-disk = Not enough disk space: at least 500 MB is needed.
settings-engine-blocked = The install cannot start: { $reason }
settings-engine-start-failed = The install could not start ({ $code }).
settings-engine-confirm = Download about { $size } from { $host } and install the local engine? Models on this computer do not run without it.
settings-engine-confirm-update = Download about { $size } from { $host } and replace the local engine? The model in use stops during the swap. If the new engine fails, the previous one is restored.
settings-engine-confirm-title = Local engine
settings-engine-fail-in-use = The engine in use could not be stopped for the swap. Close other programs that use the local model and try again.
settings-engine-fail-download = The new engine download failed. The previous engine is still installed.
settings-engine-fail-new = The new engine could not start the model in use. The previous engine was restored.
settings-engine-fail-install = The local engine could not be installed. Check the internet connection and try again.
settings-engine-fail-integrity = The engine files changed since the install, so it was not started. Reinstall the local engine.
settings-engine-fail-generic = The engine install failed.
settings-engine-fail-reason = Last attempt: { $reason }
settings-engine-fail-not-installed = The local engine is not installed yet.
settings-engine-fail-already = The local engine is already installed.
settings-engine-load-failed = Cannot read the local engine state: { $error }
settings-engine-stage-stopping = Stopping the engine in use…
settings-engine-stage-downloading = Downloading and installing the engine…
settings-engine-stage-starting = Starting the model with the new engine…
settings-engine-stopped-hint = Installed. It starts when you choose a model on this computer.
settings-engine-running-hint = The engine is running.

# Starting the chosen local model from the engine card (#3087) — the
# failure sentence names the code a refused start answers with.
settings-engine-start = Start the local model
settings-engine-start-again = Start the local model again
settings-engine-starting = Starting the local model…
settings-engine-start-ok = The local model is running.
settings-engine-model-failed = The local model could not start.
settings-engine-start-too-old = The engine is older than this model. Update the local engine and start it again.
settings-engine-start-memory = There is not enough free memory for this model. Pick a smaller one on this page.
settings-engine-start-missing = The model file is missing on this computer. Download it again and start it.
settings-engine-start-no-model = Choose a model on this computer first, then start it again.
settings-engine-loaded = Model loaded: { $model }
settings-oda-activated = { $model } is the on-device model and it is running.
settings-oda-activated-restart = { $model } is the on-device model. Restart the app to use it.
settings-oda-activate-failed = The model could not be activated. { $reason }
settings-oda-confirm-switch = Switch the on-device model? The engine restarts now with the new model.
settings-sandbox-backends = Available command backends
settings-sandbox-saving = Saving session backend…

# #3246 — Vibe limits: the branch policy record (cap / run timeout / price)
# and the per-project run limits the Settings → Vibe panel edits.
settings-vibe-limits-title = Vibe limits
settings-vibe-limits-desc = How many projects a branch keeps, how long one run may take and the price of a model missing from the price table. Stored in the branch record, not in the environment.
settings-vibe-limits-cap = Projects per kind
settings-vibe-limits-cap-desc = How many projects of one kind this branch may keep.
settings-vibe-limits-timeout = Run timeout (seconds)
settings-vibe-limits-timeout-desc = Hard cap on one agent run.
settings-vibe-limits-price = Price per 1M tokens
settings-vibe-limits-price-desc = Used for a model that has no price in the table.
settings-vibe-limits-range-cap = between 1 and 100
settings-vibe-limits-range-timeout = between 30 and 86400 seconds (24 hours)
settings-vibe-limits-range-price = zero or more
settings-vibe-limits-ceiling = Allowed: { $range }
settings-vibe-limits-number = Enter a number for { $field }.
settings-vibe-limits-out-of-range = { $field } must be { $range }.
settings-vibe-limits-save = Save branch limits
settings-vibe-limits-saving = Saving…
settings-vibe-limits-saved = Branch limits saved.
settings-vibe-limits-save-fail = Could not save the limits: { $error }
settings-vibe-limits-admin-only = Only an organization admin can change branch limits.
settings-vibe-limits-forbidden = You do not have permission to view or change these limits.
settings-vibe-limits-loading = Loading Vibe limits…
settings-vibe-limits-load-fail = Could not load the Vibe limits: { $error }
settings-vibe-limits-no-branch = No Vibe project yet, so the branch limits show the code defaults. Create a project to edit them.
settings-vibe-limits-project-title = Project limits
settings-vibe-limits-project-desc = Per-project overrides for run timeout and price. The project cap belongs to the branch.
settings-vibe-limits-project = Project
settings-vibe-limits-project-none = No projects yet
settings-vibe-limits-project-save = Save project limits
settings-vibe-limits-project-saved = Project limits saved.

# Assistant › Account and password surface (#3293).
# The assistant settings pages paint Portuguese/English text; the shell maps
# the English value back to one of these keys (A.settingsKeyFor, in
# botui/ui/suite/assistant/modules/01_state.js) so the surface reads in all
# ten locales. Keep the English value identical to the string in
# 09d_settings_profile.js: the index matches by exact text.
settings-account-title = Account
settings-account-subtitle = Who’s using the assistant.
settings-account-appearance = How you appear in chat
settings-account-name-placeholder = What should we call you
settings-account-avatar-colour = Avatar colour
settings-account-preview = Preview
settings-account-preview-message = Summarise this letter in three points.
settings-account-name = Name
settings-account-email = Email
settings-account-access = Access
settings-account-created = Created on this computer’s first run
settings-account-save-fail = Could not save your profile.
settings-account-role-user = User
settings-account-swatch-graphite = Graphite
settings-account-swatch-accent = Accent
settings-password-change = Change password
settings-password-current = Current password
settings-password-new = New password
settings-password-confirm = Confirm new password
settings-password-hint = At least 8 characters, with an uppercase letter, a lowercase letter, a number and a symbol. Other sessions will be signed out.
settings-password-show = Show passwords
settings-password-changed = Password changed. Use the new password next time you sign in.
settings-password-changed-mailboxes = Password updated for login and { $count } mailbox(es).
settings-password-error-too-short = The new password needs at least 8 characters.
settings-password-error-too-long = The new password can have at most 128 characters.
settings-password-error-needs-lowercase = The new password needs a lowercase letter.
settings-password-error-needs-uppercase = The new password needs an uppercase letter.
settings-password-error-needs-digit = The new password needs a number.
settings-password-error-needs-symbol = The new password needs a symbol, such as ! or #.
settings-password-error-unchanged = The new password must be different from the current one.
settings-password-error-current-wrong = The current password is not correct.
settings-password-error-refused = The directory refused this password. Choose a different one.
settings-password-error-directory-unavailable = The password service is not available right now. Try again in a moment.
settings-password-error-not-saved = The new password could not be saved.
settings-password-error-mismatch = The new password and its confirmation are not the same.
settings-password-error-generic = Could not change the password. Try again.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
settings-profile-saved = Profile updated

# Hardcoded UI strings moved to the catalogue (#i18n gate)
settings-theme-default = default
error-save-failed = Could not save changes.
settings-ai-pair-qr-alt = Pairing QR code
settings-ai-pair-open = Open pairing page
settings-ai-pair-expires = Code expires in { $minutes } minutes.
settings-pair-device-title = Pair a device
settings-pair-device-desc = Generate a QR code or short code to sign in on another device without typing your password.
settings-pair-device-action-title = Sign in on another device
settings-pair-device-action-desc = Open the login page on that device and scan the QR code or enter the code below.
settings-pair-device-start = Generate code
settings-pair-device-regenerate = Generate new code
settings-pair-device-code-label = Pairing code
settings-pair-device-open = Open pairing page
settings-pair-device-expires = Code expires in { $minutes } minutes.
settings-pair-device-expired = This code expired. Generate a new one.
settings-pair-device-inactive = This code is no longer active. Check the other device.
settings-pair-device-claimed = Device paired. The other device is now signed in.
settings-pair-device-error = Could not generate a pairing code: { $error }
settings-pair-device-unavailable = Pairing is unavailable right now.
settings-pair-device-qr-alt = QR code to pair a device
settings-pair-device-cancel = Cancel request
settings-pair-device-approved = Request approved. Waiting for the other device.
settings-pair-device-denied = Pairing request denied.
settings-pair-device-cancelled = Pairing request cancelled.
settings-pair-device-request-device = Requesting device: { $device }
settings-pair-device-purpose = Purpose: { $purpose }

# Settings MVP: app permissions, directory policy, account preferences (#4773)
settings-app-permissions-title = App permissions
settings-app-permissions-subtitle = Apps the assistant may act in without asking again. Revoke a permission to require approval the next time.
settings-app-permissions-list-title = Granted permissions
settings-app-permissions-hint = Revoking removes the stored grant; the next action asks for consent again.
settings-app-permissions-loading = Loading app permissions…
settings-app-permissions-scope-always = Always
settings-app-permissions-scope-run = This run
settings-app-permissions-scope-workspace = This workspace
settings-app-permissions-scope-conversation = This conversation
settings-app-permissions-revoked-status = Revoked
settings-app-permissions-active = Active
settings-app-permissions-expired = Expired
settings-app-permissions-no-expiry = No expiry
settings-app-permissions-expires = Expires {date}
settings-app-permissions-empty = No app permissions are stored for your account.
settings-app-permissions-scope = Scope
settings-app-permissions-revoke = Revoke
settings-app-permissions-denied = You do not have permission to view app permissions.
settings-app-permissions-sign-in = Sign in again to manage app permissions.
settings-app-permissions-error = App permissions are unavailable right now. Try again.
settings-app-permissions-revoking = Revoking permission…
settings-app-permissions-revoked = Permission revoked. The next action will ask for consent again.
settings-app-permissions-not-found = That permission is already gone.
settings-app-permissions-revoke-failed = Could not revoke the permission. Try again.
settings-directory-policy-title = Directory policy
settings-directory-policy-subtitle = Password rules applied by the identity directory, and the MFA policy currently in force.
settings-directory-policy-open-directory = Open directory console
settings-directory-policy-password-title = Password policy
settings-directory-policy-password-desc = Saving pushes these rules into the identity directory and uses them the next time a password is set.
settings-directory-policy-min-length = Minimum length
settings-directory-policy-max-length = Maximum length
settings-directory-policy-require-lowercase = Require lowercase letters
settings-directory-policy-require-uppercase = Require uppercase letters
settings-directory-policy-require-digit = Require a number
settings-directory-policy-require-symbol = Require a symbol
settings-directory-policy-max-length-note = The directory has no maximum-length field; the maximum is enforced by General Bots when a password is set.
settings-directory-policy-save = Save password policy
settings-directory-policy-mfa-title = Multi-factor authentication
settings-directory-policy-mfa-desc = The effective MFA policy read from the directory login policy.
settings-directory-policy-loading = Loading directory policy…
settings-directory-policy-mfa-note = MFA is read-only here on purpose: enforcing it before accounts enrol a factor can lock them out. Change it in the directory console.
settings-directory-policy-unavailable = The directory MFA policy is unavailable.
settings-directory-policy-yes = Yes
settings-directory-policy-no = No
settings-directory-policy-unknown = Unknown
settings-directory-policy-mfa-force = MFA required
settings-directory-policy-mfa-second = Second factors
settings-directory-policy-mfa-multi = Multi factors
settings-directory-policy-source-directory = Directory policy
settings-directory-policy-source-local = Local defaults (directory unavailable)
settings-directory-policy-source-unavailable = Unavailable
settings-directory-policy-denied = Administrator access is required for directory policy.
settings-directory-policy-sign-in = Sign in again to view directory policy.
settings-directory-policy-load-failed = Directory policy could not be loaded.
settings-directory-policy-invalid-min = Minimum length must be at least 8.
settings-directory-policy-invalid-max = Maximum length must be between the minimum and 128.
settings-directory-policy-invalid-classes = Require at least one character class.
settings-directory-policy-saving = Saving password policy…
settings-directory-policy-saved = Password policy saved.
settings-directory-policy-invalid = The directory refused these rules. Check the values and try again.
settings-directory-policy-save-failed = Could not save the password policy. Try again.
settings-preferences-saved = Saved to your account.
settings-preferences-save-failed = Could not save your preferences. Try again.
settings-preferences-load-failed = Saved preferences could not be loaded; this browser's choices are kept.

# #4638 — paired device revocation in Settings → Security.
settings-pair-device-list-title = Paired devices
settings-pair-device-list-empty = No paired devices.
settings-pair-device-unknown = Unknown device
settings-pair-device-purpose-login = Browser sign-in
settings-pair-device-purpose-free-ai = Free AI Router
settings-pair-device-last-seen = Last seen: { $time }
settings-pair-device-revoke = Revoke
settings-pair-device-revoked = Device revoked.
settings-pair-device-load-failed = Could not load paired devices.

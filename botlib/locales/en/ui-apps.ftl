# =============================================================================
# General Bots — en — Office and business apps
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# VDI (remote desktop)
vdi-title = Virtual Desktop
vdi-new-connection = New Connection
vdi-connection-name = Connection Name
vdi-host = Host
vdi-port = Port
vdi-protocol = Protocol
vdi-rdp-password = RDP Password
vdi-rdp-domain = RDP Domain (optional)
vdi-save-connect = Save & Connect
vdi-cancel = Cancel
vdi-connect = Connect
vdi-delete = Delete
vdi-no-connections = No connections yet
vdi-create-first = Create a new connection to get started
vdi-connecting = Connecting...
vdi-connected = Connected
vdi-disconnected = Disconnected
vdi-error = Error
vdi-clipboard-sent = Clipboard sent
vdi-ctrl-alt-del-sent = Ctrl+Alt+Del sent
vdi-rdp = RDP
vdi-vnc = VNC
attendant-attach = Attach file
attendant-emoji = Emoji
attendant-uploading = Uploading...
attendant-attach-error = Upload failed
attendant-emoji-search = Search emoji...
meet-record-title = Record Meeting
meet-recordings = Recordings
meet-recordings-empty = No recordings yet
meet-recording-join-first = Join a meeting to record
meet-recording-started = Recording started
meet-recording-saved = Recording saved
meet-recording-capture-unavailable = This browser cannot capture meeting audio
meet-recording-failed = Recording failed: { $error }
meet-recording-state-recording = Recording
meet-recording-state-processing = Processing
meet-recording-state-ready = Ready
meet-recording-state-failed = Failed
meet-recording-item = Meeting recording
meet-recording-transcribe = Transcribe
meet-recording-transcribing = Transcribing…
meet-recording-transcript-empty = No speech was recognized in this recording
meet-recording-transcribe-failed = Transcription failed: { $error }
meet-recording-no-ready = Stop a recording before transcribing
meet-recording-load-failed = Failed to load recordings
meet-recording-open-failed = Allow pop-ups to play the recording
meet-recording-delete-confirm = Delete this recording?
meet-recording-deleted = Recording deleted
player-playlists = Playlists
player-playlist-new = New playlist
player-playlist-name = Playlist name
player-playlist-create = Create
player-playlist-rename = Rename
player-playlist-delete = Delete playlist
player-playlist-add = Add to playlist
player-playlist-remove = Remove
player-playlist-play = Play
player-playlist-empty = No playlist created
player-playlist-empty-items = Empty playlist
player-playlist-add-current = + Add current media
player-playlist-created = Playlist created
player-playlist-deleted = Playlist deleted
player-playlist-renamed = Playlist renamed
player-playlist-item-added = Added to playlist
player-playlist-item-removed = Removed from playlist
player-playlist-error = Failed to load playlists

# -----------------------------------------------------------------------------
# Billing & ERP
# -----------------------------------------------------------------------------
billing-account = Account *
billing-col-account = Account
billing-col-actions = Actions
billing-col-amount = Amount
billing-col-date = Date
billing-col-invoice = Invoice
billing-col-method = Method
billing-col-opportunity = Opportunity
billing-col-payment-id = Payment ID
billing-col-quote-number = Quote #
billing-col-status = Status
billing-col-valid-until = Valid Until
billing-contact = Contact
billing-create-send = Create & Send
billing-currency = Currency
billing-details = Invoice Details
billing-discount-fixed = Fixed Amount
billing-discount-none = No Discount
billing-discount-percent = Percentage (%)
billing-discount-type = Discount Type
billing-discount-value = Discount Value
billing-invoice-amount = Invoice Amount
billing-invoice-date = Invoice Date *
billing-invoice-details = Invoice Details
billing-item-description = Description
billing-item-price = Price
billing-item-qty = Qty
billing-item-total = Total
billing-method-all = All Methods
billing-method-bank = Bank Transfer
billing-method-boleto = Boleto
billing-method-card = Credit Card
billing-method-cash = Cash
billing-method-check = Check
billing-method-other = Other
billing-method-pix = PIX
billing-opportunity = Opportunity
billing-payment-date = Payment Date *
billing-payment-details = Payment Details
billing-payment-method = Payment Method *
billing-quote-accepted = Accepted
billing-quote-all = All Quotes
billing-quote-date = Quote Date *
billing-quote-details = Quote Details
billing-quote-draft = Draft
billing-quote-expired = Expired
billing-quote-name = Quote Name
billing-quote-rejected = Rejected
billing-quote-sent = Sent
billing-record = Record Payment
billing-reference = Reference Number
billing-save-draft = Save as Draft
billing-search-placeholder = Search invoices, quotes...
billing-select-account = Select account...
billing-select-contact = Select contact...
billing-select-invoice = Select invoice...
billing-select-method = Select method...
billing-select-opportunity = Select opportunity...
billing-terms = Terms & Conditions
billing-terms-immediate = Due on Receipt
billing-terms-net15 = Net 15
billing-terms-net30 = Net 30
billing-terms-net45 = Net 45
billing-terms-net60 = Net 60
billing-valid-until = Valid Until *
erp-gl = GL
erp-inventory = Inventory
erp-procurement = Procurement
player-sign-in-drive-media = Sign in to view your Drive media.
player-sign-in-recent-media = Sign in to view recent media.
player-load-drive-media-error = Could not load your Drive media.
player-load-recent-media-error = Could not load recent media.
player-filter-video = Filter videos
player-filter-audio = Filter audio
player-filter-document = Filter documents
player-filter-image = Filter images
player-fullscreen = Fullscreen
player-toggle-playlist = Toggle playlist panel

# semantic i18n key (#2542)
vdi-placeholder-quick-connect = host:port (e.g., 10.0.0.1:5900)
vdi-placeholder-host = 10.0.0.1
# semantic i18n key (#2542)
billing-quote-name-placeholder = e.g., Q1 Software License Proposal
billing-item-description-placeholder = Product or service description
billing-terms-placeholder = Payment terms, delivery conditions, etc.

# --- #2921 missing keys added to every locale catalogue ---
billing-filter-all = All
billing-filter-draft = Draft
billing-filter-sent = Sent
billing-filter-paid = Paid
billing-filter-overdue = Overdue
billing-filter-cancelled = Cancelled
billing-period-all = All periods
billing-period-month = Month
billing-period-quarter = Quarter
billing-period-year = Year
billing-export = Export
billing-col-number = Number
billing-col-due = Due date

# #3362 — audit fixes
vdi-connections-denied = You do not have access to these connections.
vdi-connections-error = Could not load connections ({status}).
vdi-connections-retry = Retry
player-remove-failed = Could not remove the item: {error}
player-reorder-failed = Could not save the new order: {error}

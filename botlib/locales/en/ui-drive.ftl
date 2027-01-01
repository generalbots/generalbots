# =============================================================================
# General Bots — en — Drive and files
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Drive / Files
# -----------------------------------------------------------------------------
drive-title = Drive
drive-upload = Upload
drive-new-folder = New Folder
drive-empty = No files yet. Upload something!
drive-search = Search files...
drive-sort-name = Name
drive-sort-date = Date
drive-sort-size = Size
drive-sort-type = Type
drive-view-grid = Grid View
drive-view-list = List View
drive-selected = { $count ->
    [one] { $count } item selected
   *[other] { $count } items selected
}
drive-file-size = { $size ->
    [bytes] { $value } B
    [kb] { $value } KB
    [mb] { $value } MB
    [gb] { $value } GB
   *[other] { $value } bytes
}
drive-drop-files = Drop files here to upload

# Drive translations
drive-my-drive = My Drive
drive-shared = Shared with me
drive-recent = Recent
drive-starred = Starred
drive-trash = Trash
drive-loading-storage = Loading storage...
drive-storage-used = { $used } of { $total } used
drive-empty-folder = This folder is empty

# Drive → Use in chat (#2568)
drive-use-in-chat = Use in chat
drive-use-in-chat-preparing = Preparing %n…
drive-use-in-chat-attached = Attached to the conversation: %n
drive-use-in-chat-failed = Could not attach the file to the conversation.
drive-use-in-chat-timeout = Open the chat to attach the file.
# Share intake (PWA share target)
drive-share-intake-title = Save shared files to Drive
drive-share-intake-intro = Review the shared items below, then save them to your Drive. You may need to sign in before saving.
drive-share-intake-heading = Shared items
drive-share-intake-loading = Loading shared items…
drive-share-intake-auth-hint = If saving fails, sign in to General Bots and try again. Shared files are stored temporarily in this browser until saved or cleared.
drive-share-intake-save = Save to Drive
drive-share-intake-open-drive = Open Drive
drive-share-intake-no-shared = No shared files were found. You can still open Drive and upload manually.
drive-share-intake-no-files = No files were shared.
drive-share-intake-text-shown = Shared text/link shown above.
drive-share-intake-unavailable = unavailable
drive-share-intake-read-error = Could not read shared items.
drive-share-intake-read-failed = Shared files could not be read. Open Drive to upload manually.
drive-share-intake-sign-in-required = Sign in required to save files to Drive.
drive-share-intake-uploading = Uploading
drive-share-intake-saved = Saved files to Drive.
drive-share-intake-saved-partial = Some files could not be saved. You can retry.

# semantic i18n key (#2542)
drive-my-files = My Files
drive-root-tab = Root

# semantic i18n key (#2542)
drive-loading-files = Loading files...

# semantic i18n key (#2542)
drive-drop-hint = Drop files or folders here to upload

# semantic i18n key (#2542)
drive-search-all-placeholder = Search all files…
drive-search-all-aria-label = Search all files by name and content

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
drive-starred-empty-title = No starred files
drive-starred-empty-desc = Star any file, or use its ⋮ menu, to keep it one click away.
drive-shared-empty-title = No shared files
drive-shared-empty-desc = Files shared with you appear here. Share one of yours to start a review.
drive-list-error-title = This list could not be loaded
drive-list-error-desc = Drive did not answer in time. Check your connection and try again.
drive-file-too-big = exceeds the 75 MB per-file Drive limit
drive-upload-summary-failed = {done} uploaded, {failed} failed
drive-upload-not-completed = Upload not completed
drive-upload-target-fixed = Upload continues to { $path }. Switching folders does not change the destination.
drive-close = Close

# Shared folder grant (#3033, #3100)
drive-recipient-email = Recipient email
drive-permission = Permission
drive-shared-with = Shared with { $recipient } as { $role }.

# Shared folder grant roles (#3033, #3100)
drive-can-edit = Can edit
drive-can-view = Can view

# Attach from Drive in the composer (#3290)
assistant-attach-from-drive = Attach from Drive
drive-picker-title = Attach from Drive
drive-picker-search = Search this folder
drive-picker-loading = Loading…
drive-picker-empty = This folder is empty.
drive-picker-no-match = No files match your search.
drive-picker-list-error = Could not list Drive
drive-picker-attaching = Attaching
drive-picker-attach-error = Could not attach
drive-picker-folder = folder
drive-picker-too-big = File too large (50 MB per file limit)
drive-picker-no-target = The message box is not available.

# #3291 — inline version history and share links in the Drive views
drive-versions-failed = Could not load the version history.
drive-versions-restore-failed = Could not restore this version.
drive-version-restored = Version restored
drive-link-copied = Link copied to clipboard
drive-copy-failed = Could not copy the link to the clipboard.
drive-link-failed = Could not create the share link.
drive-share-link-title = Share link

# #3730 — next bounded page of immediate children
drive-load-more = Load more

# #3718 — derived Office artifact classification
artifact-classification-downgrade = Label shown; the full watermark applies to the preview and export.
artifact-classification-missing = The source document has no classification; the preview is unavailable.
artifact-classification-expired = This hosted preview has expired. Reopen the source document for a fresh preview.
artifact-classification-level-public = Public
artifact-classification-level-internal = Internal
artifact-classification-level-confidential = Confidential
artifact-classification-level-restricted = Restricted
artifact-classification-unknown = The source classification is not recognised; the artifact was not produced.
artifact-classification-view-denied = You do not have permission to view this document.
artifact-classification-expiry-missing = A temporary export needs an expiry policy before it can be produced.
artifact-classification-label-missing = The source classification label is missing; the artifact was not produced.
artifact-classification-label-missing-alt = Ask the document owner to set the classification label, then retry.
artifact-classification-search-excerpt = A search excerpt would strip the required label and watermark.
artifact-classification-search-excerpt-alt = Open the labeled preview instead of indexing an excerpt.
artifact-classification-reshare-policy = The source policy does not allow resharing this derivative.
artifact-classification-reshare-audience = The source policy records no approved audience for this derivative.
artifact-classification-print-denied = Printing is a separate permission from viewing or exporting.
artifact-classification-download-denied = A durable copy requires explicit download permission.
artifact-classification-export-denied = Export is a separate permission from viewing, printing or resharing.
artifact-classification-export-policy = The source classification policy does not authorize export.
artifact-classification-export-policy-alt = Ask the document owner for an export-approved copy.

# #4661 — Drive format registry and metadata/preview cards
drive-format-metadata = Metadata
drive-format-open = Open
drive-format-open-new-tab = Open in new tab
drive-format-retry = Retry metadata
drive-format-unknown-format = Format not catalogued
drive-format-spoofed = Extension does not match the file content.
drive-format-encrypted-title = Encrypted file
drive-format-encrypted-detail = This file is encrypted or password-protected. Content preview is not available.
drive-format-truncated-title = File is truncated
drive-format-truncated = The file is truncated or damaged; metadata is partial.
drive-format-corrupt-title = File may be corrupt
drive-format-corrupt = The file appears corrupt; metadata may be incomplete.
drive-format-empty-detail = This file has no content to preview.
drive-format-no-preview-title = Preview not available for this format
drive-format-no-preview-detail = This file type is catalogued, but the browser cannot render its content. Download or open it with its own application.
drive-format-uncatalogued-title = Format not catalogued
drive-format-uncatalogued-detail = This format is not in the Drive format registry. Generic file facts are shown.
drive-format-partial-detail = Some metadata could not be read within the bounded metadata limits.
drive-format-metadata-failed = Metadata could not be read. Generic facts are shown; retry or download the file.
drive-format-archive-title = Archive metadata
drive-format-archive-no-listing = Listing is unavailable for this archive format; metadata is shown instead.
drive-format-archive-contents = Archive contents
drive-format-entries-label = entries
drive-format-archive-name = Name
drive-format-archive-size = Size
drive-format-archive-compressed = Compressed
drive-format-archive-modified = Modified
drive-preview-reading = Reading file...
drive-preview-reading-metadata = Reading file metadata...
drive-format-status-ok = OK
drive-format-status-partial = Partial
drive-format-status-encrypted = Encrypted
drive-format-status-truncated = Truncated
drive-format-status-corrupt = Corrupt
drive-format-status-empty = Empty
drive-format-status-not-catalogued = Not catalogued
drive-format-status-failed = Metadata error
drive-format-category-archive = Archive
drive-format-category-document = Document
drive-format-category-spreadsheet = Spreadsheet
drive-format-category-presentation = Presentation
drive-format-category-image = Image
drive-format-category-audio = Audio
drive-format-category-video = Video
drive-format-category-code = Code
drive-format-category-data = Data
drive-format-category-config = Configuration
drive-format-category-font = Font
drive-format-category-email = Email
drive-format-category-calendar = Calendar
drive-format-category-contact = Contact
drive-format-category-disk-image = Disk image
drive-format-category-installer = Installer
drive-format-category-executable = Executable
drive-format-category-database = Database
drive-format-category-3d = 3D model
drive-format-category-cad = CAD
drive-format-category-text = Text
drive-format-category-unknown = Unknown
drive-format-fact-format = Format
drive-format-fact-category = Category
drive-format-fact-mime = MIME type
drive-format-fact-extension = Extension
drive-format-fact-size = Size
drive-format-fact-sha256 = SHA-256
drive-format-fact-detection = Detection
drive-format-fact-confidence = Confidence
drive-format-fact-spoofed = Extension mismatch
drive-format-fact-entry-count = Entries
drive-format-fact-total-uncompressed = Uncompressed size
drive-format-fact-total-compressed = Compressed size
drive-format-fact-ratio = Compression ratio
drive-format-fact-encrypted = Encrypted
drive-format-fact-original-name = Original name
drive-format-fact-top-level-names = Top level entries
drive-format-fact-dimensions = Dimensions
drive-format-fact-color-space = Color space
drive-format-fact-depth = Bit depth
drive-format-fact-animated = Animated
drive-format-fact-pages = Pages
drive-format-fact-sheets = Sheets
drive-format-fact-slides = Slides
drive-format-fact-title = Title
drive-format-fact-author = Author
drive-format-fact-duration = Duration
drive-format-fact-codec = Codec
drive-format-fact-sample-rate = Sample rate
drive-format-fact-channels = Channels
drive-format-fact-encoding = Encoding
drive-format-fact-line-count = Lines
drive-format-fact-valid = Valid
drive-format-fact-format-version = Format version
drive-format-fact-tables = Tables
drive-format-fact-family = Family
drive-format-fact-style = Style
drive-format-fact-architecture = Architecture
drive-format-fact-bits = Bits
drive-format-fact-page-size = Page size
drive-format-fact-triangles = Triangles
drive-format-fact-vertices = Vertices
drive-format-fact-subject = Subject
drive-format-fact-from = From
drive-format-fact-date = Date
drive-format-fact-modified = Modified
drive-format-preview-of = Preview of { $name }
drive-format-fact-blocks = Blocks
drive-format-fact-stream-check = Integrity check
drive-format-fact-compression-level = Compression level
drive-format-fact-container = Container
drive-format-fact-volume-id = Volume ID
drive-format-fact-system-id = System ID
drive-format-fact-volume-set-id = Volume set ID
drive-format-fact-publisher = Publisher
drive-format-fact-preparer = Data preparer
drive-format-fact-application = Application
drive-format-fact-block-count = Block count
drive-format-fact-block-size = Block size
drive-format-fact-volume-set-size = Volume set size
drive-format-fact-volume-sequence = Volume sequence
drive-format-method-magic = Magic bytes
drive-format-method-text-extension = Text + extension
drive-format-method-sniff = Content sniffing
drive-format-method-text = Text content
drive-format-method-extension = Extension only
drive-format-method-none = None
drive-format-confidence-high = High
drive-format-confidence-medium = Medium
drive-format-confidence-low = Low
drive-format-value-yes = Yes
drive-format-value-no = No

# #4740 — Drive MVP fixture, archive preview/compression and localized states
drive-add-starred = Add to starred
drive-archive-compress-prompt = Archive name:
drive-archive-compressed = Created { $name }
drive-archive-compressed-col = Compressed
drive-archive-downloaded = Archive downloaded
drive-archive-empty = This archive is empty.
drive-archive-loading = Loading archive...
drive-archive-name-col = Name
drive-archive-preview-unavailable = Archive preview is not available for this location.
drive-archive-size-col = Size
drive-archive-truncated = Showing the first { $count } entries.
drive-archive-unreadable = This archive could not be read.
drive-ask-ai-action = Ask AI
drive-back-to-files = Back to files
drive-building-archive = Building archive...
drive-building-archive-for = Building archive for { $name }...
drive-cached-offline = Showing cached files (offline)
drive-clipboard-copied = Copied { $count } item(s)
drive-clipboard-cut = Cut { $count } item(s)
drive-clipboard-moved = Moved { $count } item(s)
drive-clipboard-paste-failed = { $count } item(s) failed and were kept for retry
drive-comments-action = Comments
drive-confirm-title = Confirm
drive-copied-to-clipboard = Copied to clipboard
drive-copy-path = Copy path
drive-copy-path-failed = Copy path failed: { $error }
drive-create-link = Create link
drive-cut = Cut
drive-cut-to-clipboard = Cut to clipboard
drive-delete-failed = Delete failed: { $error }
drive-downloaded-name = Downloaded { $name }
drive-duplicate-failed = Duplicate failed: { $error }
drive-duplicated-as = Duplicated as "{ $name }"
drive-empty-folder-desc = Upload files or create a new folder to get started.
drive-empty-trash = Empty Trash
drive-empty-trash-failed = Empty trash failed: { $error }
drive-export-failed = Export failed for { $errors }
drive-folder-created = Folder "{ $name }" created
drive-item-restored = Item restored
drive-link-revoked = Link revoked
drive-moved-to-trash = Moved to Trash
drive-new-folder-prompt = Enter folder name:
drive-open = Open
drive-open-failed = Failed to open file
drive-open-folder = Open folder
drive-paste-into-folder = Paste into folder
drive-path-copied = Path copied
drive-preview-action = Preview
drive-recent-empty-desc = Files you open or upload show up here, from every Drive location.
drive-remove-starred = Remove from starred
drive-rename-failed = Rename failed: { $error }
drive-rename-prompt = Enter new name:
drive-renamed-to = Renamed to "{ $name }"
drive-restore-failed = Restore failed: { $error }
drive-revoke = Revoke
drive-revoke-failed = Revoke failed: { $error }
drive-root-requires-org = Root tab requires an org (.gborg) bucket
drive-search-found = Found { $count } result(s)
drive-search-hint = Search covers file names and the text inside text, PDF, DOCX and XLSX files.
drive-search-no-matches = No matches for "{ $query }"
drive-select-download-first = Select files or a folder to download
drive-share-email-to-placeholder = name@example.com, other@example.com
drive-share-expires = Link expires
drive-share-expiry-1 = In 1 day
drive-share-expiry-30 = In 30 days
drive-share-expiry-7 = In 7 days
drive-share-expiry-never = Never (not recommended)
drive-share-failed-generic = Could not share the folder.
drive-share-folder = Share folder
drive-share-folder-title = Share folder "{ $name }"
drive-share-link-action = Share link
drive-share-modal-title = Share "{ $name }"
drive-share-optional-message = Optional message
drive-share-reach-host = Anyone who can reach { $host } can open this link.
drive-share-reach-local = Only this machine can open this link.
drive-share-recipient-placeholder = Email or username
drive-share-send-email-heading = Send the link by email
drive-share-send-link = Send link
drive-share-with-person = Share with a person
drive-shared-actions-heading = Actions
drive-shared-owner-heading = Owner
drive-shared-path-heading = Path
drive-shared-permissions-heading = Permissions
drive-sharing = Sharing…
drive-star-action = Star
drive-star-added = Added to starred
drive-star-failed = Star failed: { $error }
drive-star-removed = Removed from starred
drive-storage-available = { $size } available
drive-storage-of = { $used } of { $total }
drive-trash-confirm-file = Move "{ $name }" to Trash? It can be restored for 30 days.
drive-trash-confirm-many = Move { $count } item(s) to Trash? They can be restored for 30 days.
drive-trash-days-left = { $count } day(s) left
drive-trash-deleted = Deleted { $date }
drive-trash-emptied = Trash emptied
drive-trash-folder-tag = (folder)
drive-trash-moved-summary = Moved { $moved } of { $total } item(s) to Trash
drive-trash-purge-due = purge due
drive-unstar-action = Unstar
drive-upload-failed-for = Upload failed for { $name }: { $error }
drive-uploaded-name = Uploaded { $name }
drive-uploading-pasted = Uploading { $count } pasted file(s)...

# #4740 — localized Drive error states
drive-error-generic = Something went wrong. Please try again.
drive-error-network = Could not reach the server. Check your connection.
drive-error-unauthorized = You need to sign in to access this.
drive-error-forbidden = You don't have permission for this action.
drive-error-not-found = The file or folder was not found.
drive-error-unavailable = The server is temporarily busy. Try again shortly.
drive-error-server = Something went wrong on the server.

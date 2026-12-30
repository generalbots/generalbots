# Transactional email text (#2094). Subject and body only; MIME and envelope stay untouched.

email-greeting = Hello { $name },
email-signoff = Best regards,
email-team = General Bots Team
email-welcome-subject = Welcome to General Bots Cloud — { $plan } Plan
email-welcome-body = Welcome to General Bots Cloud! Your { $plan } plan is now active. You can start creating bots and managing your workspace at { $url }
email-invoice-subject = Invoice #{ $invoice } — General Bots Cloud
email-invoice-body = A new invoice has been created. Invoice: { $invoice }. Amount: { $amount } { $currency }. View the details at { $url }
email-payment-success-subject = Payment Confirmed — General Bots Cloud
email-payment-success-body = Your payment of { $amount } { $currency } has been confirmed. Plan: { $plan }. Thank you for your subscription!
email-subscription-activated-subject = Subscription Activated — General Bots Cloud
email-subscription-activated-body = Your { $plan } subscription is now active. You can manage it at { $url }
email-recurring-charge-subject = Recurring Charge — Invoice #{ $invoice }
email-recurring-charge-body = Your recurring subscription has been charged. Invoice: { $invoice }. Amount: { $amount } { $currency }. View the details at { $url }
email-payment-failed-subject = Payment Failed — Action Required
email-payment-failed-body = Your payment of { $amount } { $currency } has failed. Invoice: { $invoice }. Please update your payment method at { $url }
email-subscription-cancelled-subject = Subscription Cancelled — General Bots Cloud
email-subscription-cancelled-body = Your { $plan } subscription has been cancelled. If you would like to reactivate it, visit { $url }
email-grace-warning-subject = Payment Overdue — Service Suspension Warning
email-grace-warning-body = Your payment is overdue. Your service will be suspended in { $days } days. Please update your payment method immediately at { $url }
email-invitation-subject = Invitation to join { $org }
email-invitation-body = You have been invited to join { $org }. Accept your invitation at { $url }. This invitation expires at { $expires }.
email-quota-limit-reached = You have reached your { $metric } quota limit.
email-quota-threshold = You have used { $current }% of your { $metric } quota (threshold: { $threshold }%).
email-metric-messages = messages
email-metric-storage = storage
email-metric-api-calls = API calls
email-metric-bots = bots
email-metric-users = users
email-metric-kb-documents = knowledge base documents
email-metric-apps = apps
email-metric-emails-per-day = emails per day
email-metric-builds-per-day = builds per day
email-metric-uploads-per-hour = uploads per hour

# Sharing and mention notifications (#2094)
email-share-subject = { $sender } shared "{ $file }" with you
email-share-download = Download { $file }
email-share-link-expires = This link expires on { $date }. You can revoke it at any time.
email-share-link-no-expiry = This link does not expire. You can revoke it at any time.
email-mention-subject = { $author } mentioned you in a comment
email-mention-body = { $author } mentioned you on { $resource_type } ({ $resource_id }). "{ $preview }" Open the app to view and reply.

# semantic i18n key (#2542)
mail-new-message = New Message

# semantic i18n key (#2542)
mail-cc-bcc = Cc/Bcc

# semantic i18n key (#2542)
mail-subject-label = Subject:

# semantic i18n key (#2542)
mail-track-opens = Track opens

# semantic i18n key (#2542)
mail-request-read-receipt = Request read receipt

# semantic i18n key (#2542)
mail-priority-normal = Normal priority

# semantic i18n key (#2542)
mail-priority-high = High priority

# semantic i18n key (#2542)
mail-priority-low = Low priority

# semantic i18n key (#2542)
mail-dialog-templates-title = Email Templates

# semantic i18n key (#2542)
mail-dialog-new-template = + New Template

# semantic i18n key (#2542)
mail-dialog-signatures-title = Email Signatures

# semantic i18n key (#2542)
mail-dialog-new-signature = + New Signature

# semantic i18n key (#2542)
mail-dialog-rules-title = Email Rules

# semantic i18n key (#2542)
mail-dialog-new-rule = + New Rule

# semantic i18n key (#2542)
mail-dialog-automatic-replies-title = Automatic Replies

# semantic i18n key (#2542)
mail-dialog-send-automatic-replies = Send automatic replies

# semantic i18n key (#2542)
mail-dialog-start-date = Start date

# semantic i18n key (#2542)
mail-dialog-end-date = End date

# semantic i18n key (#2542)
mail-autoreply-error-date-invalid = Enter a valid start and end date.

# semantic i18n key (#2542)
mail-autoreply-error-end-before-start = Choose an end date after the start date.

# semantic i18n key (#2542)
mail-autoreply-error-body = Write the reply people will receive.

# semantic i18n key (#2542)
mail-autoreply-saving = Saving…

# semantic i18n key (#2542)
mail-autoreply-saved = Automatic reply settings saved.

# semantic i18n key (#2542)
mail-autoreply-save-failed = Could not save the automatic reply. Try again.

# semantic i18n key (#2542)
mail-dialog-reply-only-org = Send only to people in my organization

# semantic i18n key (#2542)
mail-dialog-add-account-title = Add Email Account

# semantic i18n key (#2542)
mail-dialog-account-name = Account Name

# semantic i18n key (#2542)
mail-dialog-imap-server = IMAP Server

# semantic i18n key (#2542)
mail-dialog-imap-port = IMAP Port

# semantic i18n key (#2542)
mail-dialog-smtp-server = SMTP Server

# semantic i18n key (#2542)
mail-dialog-smtp-port = SMTP Port

# semantic i18n key (#2542)
mail-dialog-use-ssl-tls = Use SSL/TLS

# semantic i18n key (#2542)
mail-dialog-add-account-action = Add Account

# semantic i18n key (#2542)
mail-dialog-schedule-send-title = Schedule Send

# semantic i18n key (#2542)
mail-dialog-schedule-action = Schedule

# semantic i18n key (#2542)
mail-manage-labels-title = Manage Labels

# semantic i18n key (#2542)
mail-label-name = Label Name

# semantic i18n key (#2542)
mail-label-color = Color

# semantic i18n key (#2542)
mail-new-signature-title = New Email Signature

# semantic i18n key (#2542)
mail-signature-name = Signature Name

# semantic i18n key (#2542)
mail-html-content = HTML Content

# semantic i18n key (#2542)
mail-new-rule-title = New Email Rule

# semantic i18n key (#2542)
mail-rule-name = Rule Name

# semantic i18n key (#2542)
mail-condition-sender-contains = Condition (Sender contains)

# semantic i18n key (#2542)
mail-action-star = Star

# semantic i18n key (#2542)
mail-new-template-title = New Email Template

# semantic i18n key (#2542)
mail-template-name = Template Name

# semantic i18n key (#2542)
mail-body-html = Body HTML

# semantic i18n key (#2542)
mail-placeholder-label-name = e.g. Work
mail-placeholder-signature-name = e.g. Professional Signature
mail-placeholder-signature-content = Best regards,<br><b>Your Name</b>

# semantic i18n key (#2542)
mail-placeholder-rule-name = e.g. Archive Newsletters
mail-placeholder-rule-condition = e.g. newsletter
mail-placeholder-template-name = e.g. Welcome Email
mail-placeholder-template-subject = Standard Welcome Subject
mail-placeholder-template-body = Hello {{name}}, welcome to our platform!
mail-placeholder-autoreply-subject = Reply subject
mail-placeholder-autoreply-message = Your automatic reply message...

# semantic i18n key (#2542)
mail-placeholder-search-emails = Search emails...
mail-placeholder-recipients = Recipients
mail-placeholder-carbon-copy = Carbon copy
mail-placeholder-blind-carbon-copy = Blind carbon copy
mail-placeholder-subject = Subject
mail-placeholder-compose-message = Write your message...
mail-placeholder-account-name = Work, Personal, etc.

# semantic i18n key (#2542)
mail-placeholder-imap-server = imap.example.com
mail-placeholder-smtp-server = smtp.example.com
mail-placeholder-username-or-email = username or email
mail-placeholder-password = ••••••••

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
mail-state-empty-title = This folder is empty
mail-state-empty-desc = New messages arrive here. Write one yourself if you need to start the conversation.
mail-state-empty-action = Write a message
mail-state-loading = Loading emails…
mail-templates-empty-title = No templates yet
mail-templates-empty-desc = A template saves a subject and a body you send often, so you never retype it.
mail-templates-empty-action = Create a template
mail-signatures-empty-title = No signatures yet
mail-signatures-empty-desc = A signature is appended to the messages you send. Add your name, role and contact details once.
mail-signatures-empty-action = Create a signature
mail-rules-empty-title = No rules yet
mail-rules-empty-desc = A rule files, stars or deletes incoming mail automatically, for example everything from a given sender.
mail-rules-empty-action = Create a rule
mail-rules-error-title = Could not load your rules
mail-rules-error-desc = The rules list could not be loaded. Check your connection and try again.
mail-rule-updating = Updating…
mail-rule-enabled = Rule enabled
mail-rule-disabled = Rule disabled
mail-rule-update-failed = Could not update the rule. Try again.

mail-rule-name-required = Give the rule a name.
mail-rule-sender-required = Enter part of the sender address, e.g. @company.com.
mail-rule-scope-hint = Only new incoming mail is checked. Messages already in your mailbox are not changed.
mail-rule-effect = Matching new mail will be handled as: { $action }.
mail-rule-created = Rule “{ $name }” created
mail-rule-create-failed = Could not create the rule. Try again.

mail-recipient-suggestions = Recipient suggestions

# Compose attachment action (#3100)
mail-remove-attachment = Remove attachment

# Message list marker for a message that carries parts (#3075)
mail-has-attachment = Has attachments

# Chat SEND MAIL configuration and delivery notices (#3083)
mail-send-not-configured = Outbound e-mail is not configured: missing { $keys }. Add the mailbox settings in Settings › Mail.
mail-send-no-mailbox = No mailbox account is connected: add your e-mail account in Settings › Mail so messages are sent from your own address, not the shared bot relay.
mail-send-mailbox-credential = The mailbox { $account } has no usable credential: reconnect it in Settings › Mail.
mail-send-delivery-failed = The e-mail could not be delivered: the mail server did not accept it. An administrator can check the server log.
mail-send-disabled = Outbound e-mail is not available in this build (the mail feature is not enabled).

# Mailbox sync failure banner in the message list (#3206)
mail-sync-banner-title = Mailbox could not be synced
mail-sync-banner-last-sync = Last successful sync:
mail-sync-banner-never = never
mail-sync-banner-retry = Retry
mail-sync-banner-stale = Showing the last downloaded messages.

# Plain reason shown instead of the server's raw error text (#3230)
# The raw text stays in user_email_accounts.last_error and the log.
mail-sync-reason-auth = The mail server rejected the username or password.
mail-sync-reason-connect = The mail server could not be reached.
mail-sync-reason-unknown = The mailbox could not be synced. Check the account settings.
mail-sync-badge-error = Sync error

mail-send-sent = Email sent: { $id }

# Conversation view (#3232): one row per thread.
mail-thread-message-count = { $count } messages
mail-thread-unread-count = { $count } unread
mail-thread-senders-more = +{ $count } more
mail-thread-show-quoted = Show quoted text
mail-thread-empty = No messages in this conversation
mail-thread-mark-read = Mark read
mail-thread-mark-unread = Mark unread
mail-thread-star = Star
mail-thread-unstar = Unstar
mail-thread-starred = Starred
mail-thread-archive = Archive
mail-thread-actions = Conversation actions
mail-thread-signin-required = Sign in to change this conversation
mail-thread-action-failed = The conversation could not be updated
mail-conversation-empty = No conversations yet
mail-list-error-title = Unable to load emails
mail-list-error-desc = There was an error. Please try again later.
mail-thread-refresh = Refresh conversation

# #3298 — a queued message states how long it has waited and when it retries.
mail-queue-title = Outbox — waiting to be sent
mail-queue-to = to { $recipients }
mail-queue-waiting = queued { $age } · retry in { $wait }
mail-queue-waiting-due = queued { $age } · retry now
mail-queue-attempts-none = not tried yet
mail-queue-attempts-one = 1 failed attempt
mail-queue-attempts-many = { $count } failed attempts
mail-queue-dead = not sent — see the log
mail-queue-dead-count = { $count } messages were not sent — see the log
mail-queue-duration-seconds = { $count } s
mail-queue-duration-minutes = { $count } min
mail-queue-duration-hours = { $count } h
mail-queue-duration-days = { $count } d

# #3370/#3371 share notifications
email-share-invite-subject = { $sender } shared an item with you
email-share-invite-body = { $sender } gave you { $role } access to a shared item in General Bots.
email-share-invite-open = Open in General Bots

# #3487 — shared Send email action: Mail compose draft from an app record
mail-record-subject = About { $label }
mail-record-context = Regarding { $label }
mail-record-draft-ready = Draft ready in Mail — review it and send when you are ready. Nothing was sent.
mail-record-draft-waiting = Another draft is open. Finish or discard it, then choose Send email again.
mail-record-draft-denied = You do not have permission to send email.
mail-record-no-recipient = This record has no email address.

# #3483 / #3484 — recipient chips, drafts and the signature designer
mail-recipient-source-xrm = Contact
mail-recipient-source-recent = Recent
mail-recipient-source-directory = Directory
mail-recipient-scope = Suggestions for { $account }
mail-recipient-invalid = { $address } is not a valid email address.
mail-recipient-domain-unknown = { $address } is not a full email address and no organization domain is configured.
mail-recipient-duplicate = { $address } is already a recipient.
mail-recipient-count = { $count } recipients selected
mail-recipient-added = { $count } addresses added
mail-recipient-pasted = { $count } addresses pasted
mail-recipient-removed = Removed { $address }
mail-recipient-moved = Moved { $address } to { $field }.
mail-recipient-move = Move recipient
mail-recipient-move-to = Move to
mail-recipient-move-heading = Move { $address } to…
mail-recipient-remove = Remove { $address }
mail-recipient-required = Add at least one recipient.
mail-recipient-fix-invalid = Fix the highlighted address before sending: { $address }
mail-compose-minimize = Minimize
mail-attachment-inline = Inline
mail-attachment-unreadable = { $name } could not be read. The message was not sent: remove this attachment or select the file again.
mail-attachment-unreadable-generic = An attachment could not be read. The message was not sent: remove it or select the file again.
mail-schedule-date-required = Please select a date and time
mail-schedule-datetime-invalid = Please select a valid date and time
mail-schedule-future-required = Choose a future date and time
mail-schedule-unavailable = Scheduling is unavailable. The message stays in Drafts.
mail-schedule-created = Scheduled for { $when }
mail-draft-kept = Draft kept on this device
mail-draft-restored = Draft restored

mail-compose-discard-title = Discard this draft?
mail-compose-discard-message = This closes the composer and removes the recipient, subject, text and attachments you have not sent, including the copy kept on this device.
mail-compose-discard-confirm = Discard draft
mail-compose-discard-cancel = Keep editing
mail-draft-unsent = An unsent draft is available.
mail-draft-restore-action = Restore draft
mail-draft-replace-title = Replace the reply you are writing?
mail-draft-replace-message = Restore “{ $subject }”? It replaces the recipient, subject and text in this composer. Your reply stays if you keep writing.
mail-draft-replace-confirm = Replace with draft
mail-draft-replace-cancel = Keep writing reply
mail-draft-attachment-missing = Reattach { $name }: it was too large to keep.
mail-draft-local-failed = The draft stays in this window only: browser storage is full.
mail-signature-editor-title = Signature designer
mail-signature-content = Content
mail-signature-layout = Layout
mail-signature-layout-stacked = Stacked
mail-signature-layout-inline = Side by side
mail-signature-display-name = Display name
mail-signature-role = Role
mail-signature-email = Email
mail-signature-phone = Phone
mail-signature-links = Links
mail-signature-add-link = Add link
mail-signature-link-label = Link label
mail-signature-link-url = Link address
mail-signature-link-placeholder = https://
mail-signature-remove-link = Remove link
mail-signature-logo = Logo (SVG)
mail-signature-logo-alt = Logo description
mail-signature-remove-logo = Remove logo
mail-signature-scope = Use and appearance
mail-signature-accent = Accent colour
mail-signature-background = Background colour
mail-signature-accounts = Use with accounts
mail-signature-use-new = New messages
mail-signature-use-replies = Replies
mail-signature-preview-desktop = Desktop
mail-signature-preview-narrow = Narrow
mail-signature-preview-plain = Plain text
mail-signature-preview-dark = Dark mode
mail-signature-preview-placeholder = Preview uses sample values; placeholders are never saved.
mail-signature-saved = Signature saved
mail-signature-name-required = Give the signature a name.
mail-signature-load-failed = The signature could not be loaded.
mail-signature-none = No default signature is set. Choose a default in Signatures, then insert it again.
mail-signature-insert = Insert signature
mail-signature-default = Default
mail-signature-preview = Signature preview
mail-signature-rendering = Rendering the image…
mail-signature-logo-ready = Logo checked and ready.
mail-signature-save-failed = The signature was not saved.
signature-source-empty = The logo is empty.
signature-source-too-large = The logo is too large.
signature-source-active-content = The logo contains active content and was rejected.
signature-source-external-resource = The logo tries to load an external resource and was rejected.
signature-source-dimensions = The logo dimensions are too large.
signature-source-not-svg = Choose an SVG logo.
signature-design-invalid = The signature design is not valid.
signature-design-invalid-link = A link must start with https://, mailto: or tel:.
signature-design-too-long = A signature line is too long.
signature-design-required = Add some signature content.
signature-image-invalid = The signature image is not valid.
signature-image-missing = The signature image is missing.
signature-image-too-large = The signature image is too large.
signature-image-not-jpeg = The signature image must be a JPEG.
signature-image-dimensions = The signature image dimensions are out of range.
signature-image-encode-failed = The signature image could not be encoded.
signature-image-content-id = The signature image reference is invalid.

# #3485 tone review, #3486 thread context, #3468/#3469 tracking privacy

mail-tone-label = Tone
mail-tone-neutral = Neutral
mail-tone-warm = Warm
mail-tone-concise = Concise
mail-tone-formal = Formal
mail-tone-firm = Firm
mail-tone-review = Review rewrite
mail-tone-hint = Nothing changes until you apply it.
mail-tone-review-title = Review the rewrite
mail-tone-review-note = Quoted replies, links, addresses, values and your signature stay exactly as they are.
mail-tone-before = Before
mail-tone-after = After
mail-tone-protected = Protected and kept unchanged.
mail-tone-discard = Discard
mail-tone-undo = Undo previous apply
mail-tone-apply = Apply
mail-tone-sensitive-confirm = This draft may contain sensitive material. I agree to send it to the AI provider for this rewrite.
mail-tone-continue = Continue
mail-tone-working = Preparing the comparison…
mail-tone-sensitive = This draft may contain sensitive material. Confirm before it is sent to the AI provider.
mail-tone-sensitive-required = Tick the confirmation to continue.
mail-tone-disabled = Tone edits are switched off for this organisation.
mail-tone-offline = The rewrite could not be prepared. Your draft is unchanged; try again.
mail-tone-empty = There was nothing to rewrite.
mail-tone-protected-list = Kept unchanged: 
mail-tone-protected-none = Nothing needed protection in this draft.
mail-tone-source-ai = Written by the AI assistant — review before applying.
mail-tone-source-offline = Built from your text without an AI provider.
mail-tone-unchanged = The rewrite is identical to the draft.
mail-tone-changed = Your draft changed while the rewrite was prepared. The newer text is kept — run the comparison again.
mail-tone-compare-again = Compare again
mail-tone-applied = Rewrite applied. You can still undo it.
mail-tone-undone = The previous text was restored.
mail-tone-discarded = Rewrite discarded. The draft is unchanged.
mail-track-opens-optional = Track possible opens (optional)
mail-tracking-disclosure = I understand an image load is only an estimate and may be blocked.
mail-notify-opens = Notify me about a possible open
mail-possible-open-title = Possible open
mail-possible-open-body = A message you sent may have been opened. Open Sent to review.
mail-tracking-empty-title = No tracked messages
mail-tracking-empty-desc = Read tracking is optional and off by default. Turn it on for one message in the composer when you want an estimate.
mail-tracking-disclaimer = An image load does not prove a person read the message. These numbers are estimates.
mail-tracking-none = No activity
mail-tracking-one = Possible open
mail-tracking-many = { $count } possible opens
mail-tracking-unknown = Activity — unknown
mail-tracking-uncertain = uncertain
mail-tracking-estimated = estimated
mail-tracking-revoked = revoked
mail-tracking-last = Last activity: { $date }
mail-tracking-estimated-opens = possible opens (estimate)
mail-tracking-unknown-short = Unknown
mail-tracking-no-eligible = No request could be attributed to a person.
mail-tracking-revoke = Revoke tracking
mail-tracking-revoked-note = Tracking was revoked. Later requests are ignored.
mail-tracking-detail-meta = Sent activity for this message
mail-tracking-sent = Sent
mail-tracking-to = To
mail-tracking-expires = Token expires
mail-tracking-breakdown = Raw image loads: { $raw } · not attributed: { $unknown }
mail-tracking-delete = Delete tracking data
mail-tracking-back = Back to Sent
mail-sent-summary-possible = { $count } possible opens (estimate)
mail-sent-summary-unknown = { $count } with activity that could not be attributed
mail-sent-summary-details = See Sent activity
mail-tracking-deleted = Tracking data deleted
mail-tracking-deleted-desc = This message no longer reports opens.
mail-tracking-revoke-failed = Tracking could not be revoked.
mail-tracking-delete-failed = Tracking data could not be deleted.
mail-assist-title = Ask about this thread
mail-assist-scope-note = Only the messages you tick are read; Bcc and tracking stay out.
mail-assist-intent = Intent
mail-assist-intent-placeholder = What do you want to know or draft?
mail-assist-reference = Reference
mail-assist-scope = Messages in scope
mail-assist-mode-ask = Ask about thread
mail-assist-mode-summarize = Summarize
mail-assist-mode-commitments = Find commitments
mail-assist-mode-draft = Draft reply
mail-assist-ai = Written by the AI assistant — review before you use it.
mail-assist-offline = Built from the selected text without an AI provider.
mail-assist-use-draft = Use as reply draft
mail-assist-disclaimer = AI text can be wrong. Check facts, names, dates and attachments before sending.
mail-assist-failed = The assistant could not answer. Try again.
mail-smart-reply-title = Smart replies
mail-smart-reply-preparing = Preparing suggestions…
mail-smart-reply-unavailable = Smart reply unavailable. Write a reply or try again.
mail-smart-reply-templates = Reply templates
mail-smart-reply-question-1 = Yes — I can help with that.
mail-smart-reply-question-2 = I need one more detail to answer precisely; could you clarify?
mail-smart-reply-question-3 = Let me check the facts and reply with the exact answer.
mail-smart-reply-scheduling-1 = The proposed time works for me.
mail-smart-reply-scheduling-2 = I can't make that time. Could we choose another?
mail-smart-reply-scheduling-3 = Please confirm the time that works for you.
mail-smart-reply-thanks-1 = You're welcome.
mail-smart-reply-thanks-2 = Glad it helped.
mail-smart-reply-thanks-3 = Thanks for the update.
mail-smart-reply-data-1 = I can send the requested item.
mail-smart-reply-data-2 = I'll check what I have and share it.
mail-smart-reply-data-3 = Which item do you need? I want to send the right one.
mail-smart-reply-stale = The message changed. Choose a reply again.
mail-smart-reply-ready = Reply to { $name } ready to review
mail-followup-title = Create from this conversation
mail-followup-status = Prepared — not created yet
mail-followup-destination = Destination
mail-followup-permissions = Permissions
mail-followup-time = Times
mail-followup-attachments = Attached content
mail-followup-open = Open destination
mail-followup-no-attachments = No attachments selected.
mail-followup-retry = This action already existed; the same action is shown, not a duplicate.
mail-followup-default-title = Follow-up from a conversation
mail-followup-failed = The follow-up could not be prepared. Try again.
mail-followup-task = Task
mail-followup-calendar = Calendar invitation
mail-followup-meet = Meet follow-up
mail-followup-drive = Drive copy
mail-related-title = Related records
mail-related-note = Only what this conversation already shows — Bcc and tracking stay private.
mail-related-none = No record linked yet. Search below to connect this thread.
mail-related-unlink = Unlink
mail-related-contact = Contact
mail-related-account = Account
mail-related-opportunity = Opportunity
mail-related-ticket = Ticket
mail-related-search-placeholder = Search this workspace
mail-related-hint = Choose a type and search the workspace.
mail-related-no-match = No matching record in this workspace.
mail-related-link = Link
mail-related-audit = Link history
mail-related-link-failed = The record could not be linked.
mail-related-unlink-failed = The record could not be unlinked.
mail-related-search-failed = Search unavailable.

# Mail inbox, folders, triage and reading pane (#3466 / #3481 / #3482 / #3502)
mail-account-all = All mailboxes
mail-account-label = Mailbox
mail-account-setup-hint = Use the mailbox address and the incoming and outgoing server names from your provider. Nothing is saved until the connection is tested.
mail-accounts = Accounts
mail-add-account = Add account

# First-run sender/setup failures (#3831) — no server field names here.
mail-setup-missing-sender = Add an email account to send this message. Nothing was sent.
mail-setup-missing-sender-detail = Your message is still open. After you set up the account, review it and press Send.
mail-setup-auth-expired = Your mail sign-in has expired or was rejected. Nothing was sent.
mail-setup-auth-expired-detail = Sign in to the account again, then retry sending. Your message is still open.
mail-setup-permission = This account is not allowed to send mail. Nothing was sent.
mail-setup-permission-detail = Use another sender or ask an administrator for permission, then try again.
mail-setup-load-failed = Could not load your mail accounts. Nothing was sent.
mail-setup-load-failed-detail = Check your connection and try again.
mail-setup-unreachable = Could not reach the mail server. Nothing was sent.
mail-setup-unreachable-detail = Check your connection and the account's server settings, then retry.
mail-setup-choose-account = Choose an account to send this message. Nothing was sent.
mail-setup-choose-account-detail = Select one of your mail accounts and press Send again.
mail-setup-choose-account-action = Choose account
mail-setup-loading = Loading your mail accounts…
mail-setup-unknown = Mail could not send this message. Nothing was sent.
mail-setup-unknown-detail = Try again. If it keeps happening, check the account setup.
mail-apply = Apply
mail-archive-denied = Your session expired. Sign in again to archive mail.
mail-archive-done = Archived. { $count } conversations moved.
mail-archive-error = The archive could not be completed. Your messages are unchanged.
mail-archive-none-selected = Select a conversation first.
mail-archive-nothing = Nothing was archived: the selection is no longer in this mailbox.
mail-archive-offline = You are offline. Nothing was archived.
mail-archive-partial = Archived { $done } of { $total }; { $failed } were no longer available.
mail-archive-selection = Archive selection
mail-archive-single = Archive message
mail-archive-thread = Archive conversation
mail-archive-undo = Undo
mail-archive-undo-progress = Restoring…
mail-archive-undone = Restored { $count } messages to their folders.
mail-categories = Categories
mail-categories-empty = No categories yet. Create one to group mail without moving it.
mail-categorize = Categorize…
mail-categorize-apply = Apply
mail-categorize-done = Categories updated.
mail-categorize-none = Nothing changed.
mail-categorize-remove = Remove
mail-categorize-title = Apply or remove categories
mail-category-active = Category filter: { $names }
mail-category-clear = Clear filter
mail-category-create = New category
mail-category-empty-title = No messages carry this category
mail-category-empty-desc = Apply the category to a message, or choose another category in the navigation.
mail-chat-access-denied = You no longer have access to this conversation.
mail-chat-ask = Ask Chat
mail-chat-checking = Checking access…
mail-chat-context-prefix = Context: mail { $label }
mail-chat-default-question = Draft a polite reply to this message.
mail-chat-folder = Folder
mail-chat-from-line = From { $sender } · { $count } messages in this conversation
mail-chat-includes = What will be added
mail-chat-insert = Add to the reply draft
mail-chat-inserted = Added to the reply draft. Review and send it when ready.
mail-chat-messages = Messages in the conversation: { $count }
mail-chat-opening = Opening the conversation…
mail-chat-question = Your question
mail-chat-question-prefix = Question: { $question }
mail-chat-question-required = Write a question first.
mail-chat-reference = Message: { $subject }
mail-chat-remove-context = Remove context
mail-chat-review = Review the context, then add it to the chat draft.
mail-chat-review-empty = Prepare a reply in Chat first, then review it here.
mail-chat-review-ready = A reply is ready. Review it before adding it to the draft.
mail-chat-review-stale = The draft changed while the reply was prepared. Review the suggestion again.
mail-chat-sender = From: { $sender }
mail-chat-type-mail = mail
mail-chat-unavailable = The chat is not available right now. Open Chat and try again.
mail-clear-selection = Clear
mail-collapse-all = Collapse all
mail-conversation-timeline = Conversation timeline
mail-count-messages = { $count } conversations
mail-count-one = 1 conversation
mail-density-comfortable = Comfortable
mail-density-compact = Compact
mail-density-toggle = Compact view
mail-draft-reply-chat = Draft a reply to this message
mail-reply-target-required = Choose a message to reply to.
mail-empty-setup-action = Add a mailbox
mail-empty-setup-desc = Mail needs a mailbox to read from. Add your address and the provider's server names; the connection is tested before it is saved.
mail-empty-setup-title = Connect your first mailbox
mail-expand-all = Expand all
mail-filter-attachment = Has attachment
mail-filter-date = Since
mail-filter-from = From
mail-filter-unread = Unread
mail-folder-actions = Folder actions
mail-folder-created = Folder created in this mailbox.
mail-folder-local-only = Folders are local to this mailbox; the provider is not changed.
mail-folder-name = Folder name
mail-folder-name-required = Enter a folder name.
mail-folder-new = New folder
mail-folder-pin = Pin folder
mail-folder-remove = Remove folder
mail-folder-remove-confirm = Remove “{ $name }”? Its messages move to Trash.
mail-folder-removed = Folder removed; its messages moved to Trash.
mail-folder-rename = Rename folder
mail-folder-renamed = Folder renamed in this mailbox.
mail-folder-unpin = Unpin folder
mail-folder-unread-count = { $count } unread
mail-folders-aria = Mailboxes
mail-folders-title = Your folders
mail-list-empty-search-desc = Clear a filter or try another sender, date or attachment.
mail-list-empty-search-title = No messages match this search
mail-move-done = Moved { $count } conversations to { $folder }.
mail-move-no-match = No folder matches that search.
mail-move-none = Nothing was moved.
mail-move-one-account = Select messages from one mailbox at a time.
mail-move-search = Search folders
mail-move-title = Move to folder
mail-move-to = Move to…
mail-offline-desc = Showing the messages already downloaded. Sending and filing need a connection.
mail-online-resumed = Back online.
mail-rail-collapse = Collapse mailboxes
mail-rail-expand = Expand mailboxes
mail-rail-toggle = Show or hide the mailboxes
mail-reading-pane-hide = Hide reading pane
mail-reading-pane-show = Show reading pane
mail-refresh = Refresh
mail-shortcut-archive = Archive conversation
mail-forwarded-message = Forwarded message
mail-forward-from = From: { $value }
mail-forward-date = Date: { $value }
mail-forward-subject = Subject: { $value }
mail-forward-empty = The original message has no text body.
mail-forward-attachments = Attachments: { $value }
mail-forward-load-failed = The original message could not be loaded, so it was not forwarded.
mail-forward-attachments-unnamed = Attachments: included (file names unavailable)
mail-shortcut-compose = New message
mail-shortcut-disabled-hint = Shortcuts pause while you type in a field.
mail-shortcut-forward = Forward
mail-shortcut-help = Show this guide
mail-shortcut-next = Next conversation
mail-shortcut-open-conv = Open conversation
mail-shortcut-previous = Previous conversation
mail-shortcut-reply = Reply
mail-shortcut-reply-all = Reply all
mail-shortcut-search = Search
mail-shortcut-undo = Undo archive
mail-shortcuts-title = Keyboard shortcuts
mail-thread-forward = Forward
mail-thread-more = More
mail-thread-select = Select { $subject }
mail-undo-expired = The undo window has closed.
mail-tracking-prefs = Notification settings
mail-tracking-mute = Mute possible-open notifications for 24 hours
mail-tracking-quiet = Quiet hours
mail-tracking-quiet-from = from
mail-tracking-quiet-to = to
mail-tracking-prefs-save = Save notification settings
mail-tracking-prefs-saved = Notification settings saved.
mail-tracking-prefs-failed = Notification settings were not saved.
mail-count-selected = { $count } selected
mail-search-results = { $count } results for “{ $query }”
mail-search-load-more = Load more
mail-search-loaded = { $count } loaded for “{ $query }”
mail-search-loaded-count = { $count } loaded

# #3675 — Mail compose toolbar commands (mail keeps its own namespace).
mail-command-attach = Attach file
mail-command-bold = Bold
mail-command-italic = Italic
mail-command-underline = Underline
mail-command-bulleted-list = Bulleted list
mail-command-numbered-list = Numbered list
mail-command-insert-link = Insert link
mail-command-insert-image = Insert image
mail-command-insert-template = Insert template
mail-command-insert-signature = Insert signature
mail-placeholder-email = you@example.com
mail-refresh-unavailable = Unable to refresh emails. Please try again.

mail-followup-review = Review before creating
mail-followup-review-hint = Prepared from the email conversation “{title}”. Nothing is created until you confirm.
mail-followup-prefill = Prefilled for review
mail-followup-thread = Email conversation
mail-followup-opened = Opened in {app} for review — not created yet.
mail-followup-confirm-copy = Confirm copy
mail-followup-drive-saving = Saving copy to Drive...
mail-followup-drive-created = Copy saved to Drive.
mail-followup-destination-task = Tasks — new task
mail-followup-destination-calendar = Calendar — new event
mail-followup-destination-meet = Meet — new meeting room
mail-followup-destination-drive = Drive — copy from email
mail-followup-permission-task = Creates a task visible to the workspace and its assignees.
mail-followup-permission-calendar = Creates a calendar event on your calendar; guests need an invitation.
mail-followup-permission-meet = Creates a meeting room in this workspace; joins use your account.
mail-followup-permission-drive = Copies the selected content into your Drive workspace.
mail-followup-prefill-task = Task title and due date (when provided) with the conversation reference; nothing is saved until Create task.
mail-followup-prefill-calendar = Event title and start/end time with the conversation reference; nothing is saved until Save.
mail-followup-prefill-meet = Meeting title and description with the conversation reference; nothing is created until Create & Join.
mail-followup-prefill-drive = Drive copy of the conversation reference and selected attachments; nothing is saved until Confirm copy.
mail-download-attachment = Download attachment
mail-sent-success = Email sent
mail-sent-local-demo = Saved to Sent in the local demo mailbox. No external message was sent.
mail-label-created = Label created
mail-template-saved = Template saved
mail-rule-delete-confirm = Delete this rule?
mail-rule-deleted = Rule deleted
mail-rule-delete-failed = Could not delete the rule. Try again.

# #3680 work item / narrow / review strings
mail-followup-from-email = Follow-up from email
mail-followup-participants = Participants
mail-followup-participants-empty = No participants selected.
mail-rail-resize-label = Resize mailbox rail
mail-rail-resize-hint = Drag or use arrow keys to resize the mailbox rail
mail-draft-minimized-label = Draft minimized: {subject}

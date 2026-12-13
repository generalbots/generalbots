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

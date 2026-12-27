# =============================================================================
# General Bots — en — Attendant (support queue)
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# =============================================================================
# ATTENDANT / XRM SCREENS
# =============================================================================
# -----------------------------------------------------------------------------
# XRM Disabled State
# -----------------------------------------------------------------------------
attendant-xrm-disabled = XRM Features Not Enabled
attendant-xrm-disabled-desc = The Attendant Console requires XRM features to be enabled for this bot. This allows human agents to receive and respond to conversations transferred from the bot.
attendant-xrm-enable-instruction = To enable XRM features, add this line to your bot's
attendant-xrm-config-file = config.csv
attendant-xrm-create-attendant = Then create an
attendant-xrm-attendant-file = attendant.csv
attendant-xrm-configure-team = file to configure your team

# -----------------------------------------------------------------------------
# Queue Sidebar
# -----------------------------------------------------------------------------
attendant-title = Attendant Console
attendant-status-online = Online
attendant-status-busy = Busy
attendant-status-away = Away
attendant-status-offline = Offline
attendant-status-ready = Online - Ready for conversations
attendant-status-busy-msg = Busy - Handling conversations
attendant-status-away-msg = Away - Will be back soon
attendant-status-offline-msg = Offline - Not available

# -----------------------------------------------------------------------------
# Queue Stats
# -----------------------------------------------------------------------------
attendant-waiting = Waiting
attendant-active = Active
attendant-resolved = Resolved
attendant-mine = Mine

# -----------------------------------------------------------------------------
# Queue Filters
# -----------------------------------------------------------------------------
attendant-filter-all = All
attendant-filter-waiting = Waiting
attendant-filter-mine = Mine
attendant-filter-priority = Priority

# -----------------------------------------------------------------------------
# Conversation List
# -----------------------------------------------------------------------------
attendant-no-conversations = No conversations in queue
attendant-new-conversations-appear = New conversations will appear here
attendant-unread = Unread
attendant-typing = typing...
attendant-select-conversation = Select a conversation
attendant-select-conversation-desc = Choose a conversation from the queue to start responding

# -----------------------------------------------------------------------------
# Channel Tags
# -----------------------------------------------------------------------------
attendant-channel-whatsapp = WhatsApp
attendant-channel-teams = Teams
attendant-channel-instagram = Instagram
attendant-channel-web = Web
attendant-channel-telegram = Telegram
attendant-channel-email = Email

# -----------------------------------------------------------------------------
# Priority Tags
# -----------------------------------------------------------------------------
attendant-priority-urgent = Urgent
attendant-priority-high = High
attendant-priority-normal = Normal

# -----------------------------------------------------------------------------
# Chat Area
# -----------------------------------------------------------------------------
attendant-message-placeholder = Type your message...
attendant-send = Send
attendant-attach-file = Attach file
attendant-insert-emoji = Insert emoji
attendant-quick-responses = Quick Responses
attendant-transfer = Transfer
attendant-resolve = Resolve
attendant-more-actions = More Actions

# -----------------------------------------------------------------------------
# Quick Responses
# -----------------------------------------------------------------------------
attendant-quick-greeting = Hello! How can I help you today?
attendant-quick-thanks = Thank you for your patience.
attendant-quick-checking = Let me check that for you.
attendant-quick-moment = One moment please.

# -----------------------------------------------------------------------------
# Transfer Modal
# -----------------------------------------------------------------------------
attendant-transfer-title = Transfer Conversation
attendant-transfer-to = Transfer to
attendant-transfer-reason = Reason (optional)
attendant-transfer-reason-placeholder = Why are you transferring this conversation?
attendant-transfer-cancel = Cancel
attendant-transfer-confirm = Transfer

# -----------------------------------------------------------------------------
# AI Insights Sidebar
# -----------------------------------------------------------------------------
attendant-ai-insights = AI Insights
attendant-ai-summary = Conversation Summary
attendant-ai-tips = Tips
attendant-ai-sentiment = Customer Sentiment
attendant-sentiment-positive = Positive
attendant-sentiment-neutral = Neutral
attendant-sentiment-negative = Negative
attendant-smart-replies = Smart Replies
attendant-confidence = Confidence
attendant-source = Source

# -----------------------------------------------------------------------------
# Customer Details
# -----------------------------------------------------------------------------
attendant-customer-details = Customer Details
attendant-customer-name = Name
attendant-customer-email = Email
attendant-customer-phone = Phone
attendant-customer-location = Location
attendant-customer-tags = Tags

# -----------------------------------------------------------------------------
# Conversation History
# -----------------------------------------------------------------------------
attendant-history = History
attendant-history-resolved = Resolved
attendant-history-transferred = Transferred
attendant-history-abandoned = Abandoned
attendant-view-history = View Full History

# -----------------------------------------------------------------------------
# Toast Messages
# -----------------------------------------------------------------------------
attendant-toast-transferred = Conversation transferred successfully
attendant-toast-resolved = Conversation marked as resolved
attendant-toast-assigned = Conversation assigned to you
attendant-toast-error = An error occurred
attendant-toast-connection-lost = Connection lost. Reconnecting...
attendant-toast-connection-restored = Connection restored

# semantic i18n key (#2542)
handoff-title = Chatbot Handoff & Analytics

# semantic i18n key (#2542)
handoff-tab-queue = Handoff Queue

# semantic i18n key (#2542)
handoff-tab-agents = Agents

# semantic i18n key (#2542)
handoff-tab-channels = Channels

# semantic i18n key (#2542)
handoff-tab-csat = CSAT

# semantic i18n key (#2542)
handoff-tab-transcripts = Transcripts

# semantic i18n key (#2542)
handoff-tab-sla = SLA Monitor

# semantic i18n key (#2542)
handoff-transfer-title = Transfer conversation

# semantic i18n key (#2542)
handoff-transfer-reason-skill = Skill mismatch

# semantic i18n key (#2542)
handoff-transfer-reason-workload = Workload balancing

# semantic i18n key (#2542)
handoff-transfer-reason-escalation = Customer escalation

# semantic i18n key (#2542)
handoff-transfer-reason-vip = VIP handling

# semantic i18n key (#2542)
handoff-placeholder-search-conversations = Search conversations...
handoff-placeholder-search-transcripts = Search transcripts by keyword or agent...
handoff-placeholder-transfer-note = Optional context for the receiving agent

# semantic i18n key (#2542)
attendant-placeholder-transfer-reason = e.g., Technical issue, needs specialist

# -----------------------------------------------------------------------------
# AI insights placeholder while the model answers
# -----------------------------------------------------------------------------
attendant-insights-analyzing = Analyzing...

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
attendant-open-queue = Open conversation queue

# #3438 — Handoff console: queue → claim → resolve → transcript.
handoff-auth-required = Sign in to open Handoff
handoff-queue-error = The queue could not be loaded: {error}
handoff-summary-pending = Pending transfers
handoff-summary-total = Total in queue
handoff-summary-avg-wait = Avg wait time
handoff-summary-longest = Longest wait
handoff-queue-empty-title = No open handoffs
handoff-queue-empty-desc = When a customer asks for a person in chat (TRANSFER TO HUMAN) or an agent escalates a conversation, it appears here.
handoff-claimed-by = Assigned to {agent}
handoff-unassigned = Unassigned
handoff-unknown-customer = Unknown customer
handoff-no-topic = No topic recorded
handoff-wait = Wait
handoff-priority = Priority
handoff-claim = Claim
handoff-open = Open
handoff-resolve = Resolve
handoff-claimed = Conversation claimed
handoff-claim-failed = Claim failed: {error}
handoff-no-conversation = No conversation selected
handoff-select-agent = Select agent…
handoff-transferred = Conversation assigned
handoff-transferred-context = {conversation} transferred to {agent}.
handoff-transfer-failed = Transfer failed: {error}
handoff-conversation = Conversation
handoff-conversation-error = The conversation could not be loaded: {error}
handoff-no-session = This handoff has no linked chat session.
handoff-thread-empty = No messages were stored for this conversation yet.
handoff-customer = Customer
handoff-agent = Agent
handoff-reply-sent = Reply stored in the conversation
handoff-reply-failed = Reply failed: {error}
handoff-rating-none = No rating
handoff-resolved-transcript = Resolved — transcript {id} stored
handoff-resolved = Conversation resolved
handoff-resolve-failed = Resolve failed: {error}
handoff-agents-empty = No agents in this workspace yet.
handoff-agents-error = Agents unavailable: {error}
handoff-join-agent = Join as an agent
handoff-you = you
handoff-agent-joined = You are now an agent
handoff-agent-join-failed = Could not create the agent seat: {error}
handoff-agent-name = Agent name:
handoff-agent-email = Agent e-mail:
handoff-agent-skills = Skills (comma separated):
handoff-agent-create-failed = Could not create the agent: {error}
handoff-sla-error = SLA unavailable: {error}
handoff-sla-no-data = No resolved conversations yet
handoff-sla-first-response = First response < 30s
handoff-sla-resolution = Resolution < 4h
handoff-sla-csat = CSAT > 4.0
handoff-sla-target = Target {target}%
handoff-sla-first-response-short = First response
handoff-sla-breached = Breached
handoff-sla-no-breaches = No active SLA breaches
handoff-transcripts-error = Transcripts unavailable: {error}
handoff-transcripts-empty = No transcripts yet. Resolve a conversation to store one.
handoff-transcript = Transcript
handoff-transcript-empty = No message snapshot was stored for this transcript.
handoff-transcript-notes = Resolution notes
handoff-transcript-error = Transcript unavailable: {error}
handoff-deflection-empty = No deflection data
handoff-deflection-error = Deflection data unavailable
handoff-analytics-error = Analytics unavailable: {error}
handoff-analytics-empty = No resolved conversations yet — analytics appears after the first transcript.
handoff-analytics-transfers = Transfers (stored)
handoff-analytics-periods = {count} days with activity
handoff-analytics-avg-wait = Avg wait before an agent
handoff-analytics-avg-handle = Avg handling time
handoff-analytics-satisfaction = Satisfaction
handoff-channels-error = Channels unavailable: {error}
handoff-channels-empty = No channels yet. A channel appears when a handoff arrives from chat.
handoff-channel-active = Active
handoff-channel-waiting = Waiting
handoff-channel-agents = Agents
handoff-channel-kind = Kind
handoff-channel-source = Source
handoff-channel-derived = from queue
handoff-channel-configured = configured
handoff-csat-error = CSAT unavailable: {error}
handoff-csat-overall = Overall score
handoff-csat-count = {count} ratings
handoff-csat-positive = Rated 4 or 5
handoff-csat-helpfulness = Helpfulness
handoff-csat-responses = Responses
handoff-csat-collected = Collected at resolve
handoff-csat-recent = Recent ratings
handoff-csat-empty = No ratings yet
handoff-csat-no-comment = No comment
handoff-analytics-day-detail = wait {wait} · handle {handle}
handoff-all-channels = All channels
handoff-channel-webchat = Webchat
handoff-channel-whatsapp = WhatsApp
handoff-channel-telegram = Telegram
handoff-channel-email = Email
handoff-refresh = Refresh
handoff-stat-active = Active conversations
handoff-stat-queue = In queue
handoff-stat-agents = Available agents
handoff-stat-wait = Avg wait (s)
handoff-stat-csat = CSAT score
handoff-agents-invite = + Invite agent
handoff-agents-export = Export CSV
handoff-col-agent = Agent
handoff-col-status = Status
handoff-col-active-chats = Active chats
handoff-col-handled-today = Handled today
handoff-col-avg-handling = Avg handling time
handoff-col-csat = CSAT
handoff-col-skills = Skills
handoff-col-actions = Actions
handoff-deflection-title = Top deflection reasons
handoff-col-reason = Reason
handoff-col-count = Count
handoff-col-trend = Trend
handoff-recent-csat = Recent CSAT responses
handoff-col-date = Date
handoff-col-customer = Customer
handoff-col-channel = Channel
handoff-col-rating = Rating
handoff-col-comment = Comment
handoff-col-duration = Duration
handoff-col-messages = Messages
handoff-col-outcome = Outcome
handoff-sla-breaches-title = Active SLA breaches
handoff-col-conversation = Conversation
handoff-col-stage = Stage
handoff-col-elapsed = Elapsed
handoff-col-sla = SLA
handoff-target-agent = Target agent
handoff-transfer-reason = Transfer reason
handoff-internal-note = Internal note
handoff-reply-placeholder = Write a reply to the customer…
handoff-reply-send = Send reply
handoff-resolve-title = Resolve conversation
handoff-outcome = Outcome
handoff-outcome-resolved = Resolved
handoff-outcome-transferred = Transferred
handoff-outcome-abandoned = Abandoned
handoff-csat-rating = Customer rating
handoff-notes = Resolution notes
handoff-notes-placeholder = What was done for this customer?

# --- #3427 attendant join, queue and connection states ---
attendant-queue-loading = Loading conversations…
attendant-queue-empty = No conversations waiting
attendant-filter-empty = No conversations match this filter.
attendant-filter-queue = Filter conversations
attendant-join-title = Join as an attendant
attendant-join-desc = Register this signed-in account to receive conversations transferred from the bot.
attendant-join = Join as attendant
attendant-joining = Joining…
attendant-join-failed = Could not join as an attendant.
attendant-join-first = Join as an attendant before claiming a conversation.
attendant-join-rejoin = Your previous session ended. Join again to receive conversations.
attendant-not-joined = Not joined
attendant-status-not-joined = Join to receive conversations
attendant-status-waiting = Waiting
attendant-status-queued = Queued
attendant-status-assigned = Assigned
attendant-status-active = Active
attendant-status-resolved = Resolved
attendant-anonymous = Anonymous
attendant-you = You
attendant-claim = Claim
attendant-claim-next = Claim next
attendant-claim-next-title = Claim the next conversation in the queue (N)
attendant-claim-next-hint = Next in queue · press N
attendant-claim-next-empty = No conversations are waiting. The queue is empty.
attendant-claim-next-taken = Another attendant claimed that conversation. The queue was refreshed.
attendant-claim-next-denied = Join as an attendant before claiming the next conversation.
attendant-claim-next-unavailable = The queue is unavailable right now. Try again.
attendant-claim-next-success = Claimed {name} · queue position {position}
attendant-claim-next-in-progress = Claiming the next conversation…
attendant-retry = Retry
attendant-connection-offline = Offline
attendant-connection-live = Live
attendant-connection-polling = Polling
attendant-sign-in-required = Sign in to use the attendant console.
attendant-forbidden = You do not have permission to use the attendant console.
attendant-server-error = The attendant service is unavailable. Try again.
attendant-http-error = Request failed ({status})
attendant-history-empty = No previous conversations.
attendant-no-messages = No messages yet.
attendant-intent-empty = Awaiting messages…
attendant-intent-general = General inquiry
attendant-summary-empty = No conversation selected
attendant-ai-intent = Detected Intent
attendant-transfer-no-agents = No other attendants are online.
attendant-select-attendant = Select an attendant first.
attendant-select-first = Select a conversation first.
attendant-toast-joined = You are online as an attendant.
attendant-toast-message-sent = Message sent
attendant-toast-message-accepted = Message accepted for delivery
attendant-toast-new-conversation = New conversation in queue
attendant-toast-new-message = New message from {name}
attendant-toast-transfer-in = A conversation was transferred to you
attendant-just-now = Just now
attendant-reply-greeting = Hello! How can I help you today?
attendant-reply-help = I'd be happy to help with that. Let me look into it.
attendant-reply-anything = Is there anything else I can help you with?
attendant-polish = Polish message with AI
attendant-polish-disabled = Message polish is disabled.
attendant-polish-done = Message polished.
attendant-polish-empty = Enter a message first.
attendant-quick-anything = Is there anything else I can help you with?
attendant-status-abandoned = Abandoned

# --- #4727 attendant MVP: fixture, canned responses, tags and wrap-up ---
attendant-fixture-load = Load sample data
attendant-fixture-ready = Sample attendant data is ready.
attendant-fixture-forbidden = Administrator access is required to load the sample fixture.
attendant-fixture-failed = Could not load the sample fixture: {error}
attendant-canned-load-failed = Could not load canned responses.
attendant-tags-edit = Edit conversation tags
attendant-tags-title = Conversation tags
attendant-tags-empty = No tags applied
attendant-tags-none-available = No tags available
attendant-tags-save = Save tags
attendant-tags-saved = Tags saved
attendant-tags-load-failed = Could not load tags.
attendant-wrap-up-title = Wrap up conversation
attendant-wrap-up-code = Wrap-up code
attendant-wrap-up-code-none = No wrap-up code
attendant-wrap-up-no-codes = No wrap-up codes available
attendant-wrap-up-notes = Wrap-up notes
attendant-wrap-up-notes-placeholder = Add resolution notes for the record
attendant-wrap-up-follow-up = Follow-up required
attendant-wrap-up-follow-up-date = Follow-up date
attendant-wrap-up-confirm = End and wrap up
attendant-wrap-up-codes-load-failed = Could not load wrap-up codes.
attendant-wrap-up-failed = Could not wrap up the conversation: {error}
attendant-toast-wrap-up-done = Conversation wrapped up

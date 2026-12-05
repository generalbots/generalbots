# General Bots — en — Chat turn indicator (#2098)
# One .ftl per feature; keys are identical across all ten locales.

status-sending = Sending…
status-slow = Provider is slow… still waiting
chat-slow-hint = The model is slow to answer — you can Stop and try again.

# Engine status, external-send confirmation and author heading (#3257)
chat-engine-status-label = Model and destination
chat-engine-on-this-computer = on this computer
chat-engine-on-your-network = on your network
chat-engine-network-with-host = on your network ({ $host })
chat-engine-external = external
chat-engine-external-with-host = external: { $host }
chat-external-confirm-title = Confirmation
chat-external-confirm-body = You picked { $model }. What you write and attach will be sent to { $host }, outside this computer. Continue?
chat-external-confirm-denied = You declined this host before. Continue only if you mean it.
chat-external-confirm-cancel = Cancel
chat-external-confirm-stay-local = Stay on the local model
chat-external-confirm-continue = Continue
chat-author-you = You
chat-author-assistant = Assistant

# Usage and limits drawer + composer Fast toggle (#3258)
# Same keys in all ten locales; values read from /api/llm/limits only.
chat-usage-trigger = View usage and limits
chat-usage-fast = Fast
chat-usage-fast-title = Faster, shorter answers. Increases usage.
chat-usage-title = Usage and limits
chat-usage-close = Close
chat-usage-limits = Limits
chat-usage-current = In use
chat-usage-no-model = No active model
chat-usage-refresh = Refresh
chat-usage-refreshing = Refreshing…
chat-usage-refresh-failed = Could not refresh now.
chat-usage-checked-at = Updated at { $time }
chat-usage-loading = Reading the limits…
chat-usage-unavailable = Usage limits are unavailable right now.
chat-usage-empty = This server does not report engine limits.
chat-usage-no-bars = This engine does not report limits or reset times. Check with the provider.
chat-usage-local-open = No quota and no cost. The limit is the capacity of this computer.
chat-usage-local-hw = { $device } · { $vram } GB of video memory
chat-usage-unlimited = No quota
chat-usage-provenance = How this was read: { $parts }
chat-usage-seen = seen { $when }
chat-usage-refresh-note = Could not read it now; showing the last known value.
chat-usage-adjust = Adjust limits in Settings
chat-usage-reset-unknown = Reset time not reported
chat-usage-value-left-of = { $remaining } of { $limit } left
chat-usage-value-left = { $remaining } left
chat-usage-value-limit = Limit { $limit }
chat-usage-reset-midnight = Renews at midnight
chat-usage-reset-at = Renews at { $time }
chat-usage-reset-on = Renews { $when }
chat-usage-window-5h = 5-hour window
chat-usage-window-weekly = Weekly limit
chat-usage-window-requests = Requests
chat-usage-window-tokens = Tokens
chat-usage-window-input = Input tokens
chat-usage-window-output = Output tokens
chat-usage-window-daily = Daily limit
chat-usage-window-weekly-opus = Weekly limit · Opus
chat-usage-window-weekly-sonnet = Weekly limit · Sonnet
chat-usage-window-plan = Plan quota
chat-usage-status-within = Within the limit
chat-usage-status-warning = Close to the limit
chat-usage-status-rejected = Quota used up
chat-usage-how-live = read from the service on refresh
chat-usage-how-answer = reported with each answer
chat-usage-how-none = it only says so when the quota runs out
chat-usage-source-session = agent session
chat-usage-source-service = read from the service
chat-usage-source-turn = agent's last answer
chat-usage-source-headers = provider response
chat-usage-silent-codex = Codex has not reported its quota yet. Tap Refresh to read it now, or send a message with Codex.
chat-usage-silent-claude = Claude Code reports its quota with each answer and has not answered since the server started. You can also see it on claude.ai, under Settings › Usage.
chat-usage-silent-antigravity = Antigravity does not report limits here. Check the quota in Antigravity itself, signed in with the same Google account.
chat-usage-silent-plan = The plan reports its limits with each answer, and there has been no answer since the server started.
chat-usage-silent-api-key = This provider has not sent limits yet. They arrive with each answer, when the provider reports them.

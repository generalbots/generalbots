# General Bots — zh-CN — Chat turn indicator (#2098)
# One .ftl per feature; keys are identical across all ten locales.

status-sending = 发送中…
status-slow = 提供商响应较慢… 仍在等待
chat-slow-hint = 模型响应较慢 — 您可以停止并重试。

# Engine status, external-send confirmation and author heading (#3257)
chat-engine-status-label = 模型与目标
chat-engine-on-this-computer = 在此计算机上
chat-engine-on-your-network = 在您的网络上
chat-engine-network-with-host = 在您的网络上（{ $host }）
chat-engine-external = 外部
chat-engine-external-with-host = 外部：{ $host }
chat-external-confirm-title = 确认
chat-external-confirm-body = 您选择了 { $model }。您输入和附加的内容将发送到 { $host }，即此计算机之外。是否继续？
chat-external-confirm-denied = 您之前拒绝过此主机。仅在确实需要时继续。
chat-external-confirm-cancel = 取消
chat-external-confirm-stay-local = 继续使用本地模型
chat-external-confirm-continue = 继续
chat-author-you = 您
chat-author-assistant = 助手

# Usage and limits drawer + composer Fast toggle (#3258)
# Same keys in all ten locales; values read from /api/llm/limits only.
chat-usage-trigger = 查看用量与限额
chat-usage-fast = 快速
chat-usage-fast-title = 更快、更简短的答复。会增加用量。
chat-usage-title = 用量与限额
chat-usage-close = 关闭
chat-usage-limits = 限额
chat-usage-current = 使用中
chat-usage-no-model = 无活动模型
chat-usage-refresh = 刷新
chat-usage-refreshing = 正在刷新…
chat-usage-refresh-failed = 现在无法刷新。
chat-usage-checked-at = 更新于 { $time }
chat-usage-loading = 正在读取限额…
chat-usage-unavailable = 用量与限额目前不可用。
chat-usage-empty = 此服务器不报告引擎限额。
chat-usage-no-bars = 此引擎不报告限额或重置时间。请向提供商确认。
chat-usage-local-open = 没有配额也没有费用。限制是本机的容量。
chat-usage-local-hw = { $device } · { $vram } GB 显存
chat-usage-unlimited = 无配额
chat-usage-provenance = 此值的读取方式：{ $parts }
chat-usage-seen = 查看于 { $when }
chat-usage-refresh-note = 现在无法读取；显示最后一次已知的值。
chat-usage-adjust = 在“设置”中调整限额
chat-usage-reset-unknown = 未报告重置时间
chat-usage-value-left-of = { $limit } 中剩余 { $remaining }
chat-usage-value-left = 剩余 { $remaining }
chat-usage-value-limit = 限额 { $limit }
chat-usage-reset-midnight = 午夜重置
chat-usage-reset-at = 于 { $time } 重置
chat-usage-reset-on = 于 { $when } 重置
chat-usage-window-5h = 5 小时窗口
chat-usage-window-weekly = 每周限额
chat-usage-window-requests = 请求数
chat-usage-window-tokens = 令牌
chat-usage-window-input = 输入令牌
chat-usage-window-output = 输出令牌
chat-usage-window-daily = 每日限额
chat-usage-window-weekly-opus = 每周限额 · Opus
chat-usage-window-weekly-sonnet = 每周限额 · Sonnet
chat-usage-window-plan = 套餐配额
chat-usage-status-within = 在限额内
chat-usage-status-warning = 接近限额
chat-usage-status-rejected = 配额已用完
chat-usage-how-live = 刷新时从服务读取
chat-usage-how-answer = 每次答复时报告
chat-usage-how-none = 仅在配额用尽时提示
chat-usage-source-session = 代理会话
chat-usage-source-service = 从服务读取
chat-usage-source-turn = 代理的最后答复
chat-usage-source-headers = 提供商响应
chat-usage-silent-codex = Codex 尚未报告其配额。点击“刷新”立即读取，或使用 Codex 发送一条消息。
chat-usage-silent-claude = Claude Code 会在每次答复时报告配额，自服务器启动以来尚未答复。也可以在 claude.ai 的“设置 › 用量”中查看。
chat-usage-silent-antigravity = Antigravity 不在此处报告限额。请使用同一 Google 账号在 Antigravity 中查看配额。
chat-usage-silent-plan = 套餐会在每次答复时报告限额，自服务器启动以来还没有答复。
chat-usage-silent-api-key = 此提供商尚未发送限额。若提供商提供，它们会随每次答复到达。

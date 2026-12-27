# =============================================================================
# General Bots — zh-CN — Attendant (support queue)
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
attendant-xrm-disabled = XRM 功能未启用
attendant-xrm-disabled-desc = 话务员控制台需要为此机器人启用 XRM 功能。这允许人工代理接收并响应从机器人传输的对话。
attendant-xrm-enable-instruction = 要启用 XRM 功能，请将此行添加到您的机器人的
attendant-xrm-config-file = 配置.csv
attendant-xrm-create-attendant = 然后创建一个
attendant-xrm-attendant-file = 服务员.csv
attendant-xrm-configure-team = 文件来配置您的团队

# -----------------------------------------------------------------------------
# Queue Sidebar
# -----------------------------------------------------------------------------
attendant-title = 话务台
attendant-status-online = 在线
attendant-status-busy = 忙
attendant-status-away = 离开
attendant-status-offline = 离线
attendant-status-ready = 在线 - 准备对话
attendant-status-busy-msg = 忙碌 - 处理对话
attendant-status-away-msg = 离开 - 很快就会回来
attendant-status-offline-msg = 离线 - 不可用

# -----------------------------------------------------------------------------
# Queue Stats
# -----------------------------------------------------------------------------
attendant-waiting = 等待
attendant-active = 活跃
attendant-resolved = 已解决
attendant-mine = 我的

# -----------------------------------------------------------------------------
# Queue Filters
# -----------------------------------------------------------------------------
attendant-filter-all = 全部
attendant-filter-waiting = 等待
attendant-filter-mine = 我的
attendant-filter-priority = 优先级

# -----------------------------------------------------------------------------
# Conversation List
# -----------------------------------------------------------------------------
attendant-no-conversations = 队列中没有对话
attendant-new-conversations-appear = 新的对话将出现在这里
attendant-unread = 未读
attendant-typing = 打字...
attendant-select-conversation = 选择一个对话
attendant-select-conversation-desc = 从队列中选择一个对话以开始响应

# -----------------------------------------------------------------------------
# Channel Tags
# -----------------------------------------------------------------------------
attendant-channel-whatsapp = WhatsApp
attendant-channel-teams = 团队
attendant-channel-instagram = Instagram
attendant-channel-web = 网络
attendant-channel-telegram = 电报
attendant-channel-email = 电子邮件

# -----------------------------------------------------------------------------
# Priority Tags
# -----------------------------------------------------------------------------
attendant-priority-urgent = 紧急
attendant-priority-high = 高
attendant-priority-normal = 正常

# -----------------------------------------------------------------------------
# Chat Area
# -----------------------------------------------------------------------------
attendant-message-placeholder = 输入您的消息...
attendant-send = 发送
attendant-attach-file = 附加文件
attendant-insert-emoji = 插入表情符号
attendant-quick-responses = 快速响应
attendant-transfer = 转乘
attendant-resolve = 解决
attendant-more-actions = 更多行动

# -----------------------------------------------------------------------------
# Quick Responses
# -----------------------------------------------------------------------------
attendant-quick-greeting = 你好！今天我能为您提供什么帮助？
attendant-quick-thanks = 感谢您的耐心等待。
attendant-quick-checking = 让我帮你检查一下。
attendant-quick-moment = 请稍等一下。

# -----------------------------------------------------------------------------
# Transfer Modal
# -----------------------------------------------------------------------------
attendant-transfer-title = 转移对话
attendant-transfer-to = 转移至
attendant-transfer-reason = 原因（可选）
attendant-transfer-reason-placeholder = 你为什么要转移这个对话？
attendant-transfer-cancel = 取消
attendant-transfer-confirm = 转乘

# -----------------------------------------------------------------------------
# AI Insights Sidebar
# -----------------------------------------------------------------------------
attendant-ai-insights = 人工智能洞察
attendant-ai-summary = 谈话总结
attendant-ai-tips = 提示
attendant-ai-sentiment = 客户情绪
attendant-sentiment-positive = 积极
attendant-sentiment-neutral = 中性
attendant-sentiment-negative = 阴性
attendant-smart-replies = 智能回复
attendant-confidence = 信心
attendant-source = 来源

# -----------------------------------------------------------------------------
# Customer Details
# -----------------------------------------------------------------------------
attendant-customer-details = 客户详情
attendant-customer-name = 名称
attendant-customer-email = 电子邮件
attendant-customer-phone = 电话
attendant-customer-location = 地点
attendant-customer-tags = 标签

# -----------------------------------------------------------------------------
# Conversation History
# -----------------------------------------------------------------------------
attendant-history = 历史
attendant-history-resolved = 已解决
attendant-history-transferred = 已转入
attendant-history-abandoned = 被遗弃
attendant-view-history = 查看完整历史记录

# -----------------------------------------------------------------------------
# Toast Messages
# -----------------------------------------------------------------------------
attendant-toast-transferred = 对话转移成功
attendant-toast-resolved = 对话标记为已解决
attendant-toast-assigned = 分配给您的对话
attendant-toast-error = 发生错误
attendant-toast-connection-lost = 连接丢失。正在重新连接...
attendant-toast-connection-restored = 连接已恢复

# semantic i18n key (#2542)
handoff-title = 聊天机器人转接与分析

# semantic i18n key (#2542)
handoff-tab-queue = 转接队列

# semantic i18n key (#2542)
handoff-tab-agents = 客服

# semantic i18n key (#2542)
handoff-tab-channels = 渠道

# semantic i18n key (#2542)
handoff-tab-csat = CSAT

# semantic i18n key (#2542)
handoff-tab-transcripts = 转录记录

# semantic i18n key (#2542)
handoff-tab-sla = SLA 监控

# semantic i18n key (#2542)
handoff-transfer-title = 转接对话

# semantic i18n key (#2542)
handoff-transfer-reason-skill = 技能不匹配

# semantic i18n key (#2542)
handoff-transfer-reason-workload = 工作负载均衡

# semantic i18n key (#2542)
handoff-transfer-reason-escalation = 客户升级

# semantic i18n key (#2542)
handoff-transfer-reason-vip = VIP 处理

# semantic i18n key (#2542)
handoff-placeholder-search-conversations = 搜索会话...
handoff-placeholder-search-transcripts = 按关键词或客服搜索记录...
handoff-placeholder-transfer-note = 给接收客服的可选说明

# semantic i18n key (#2542)
attendant-placeholder-transfer-reason = 例如：技术问题，需要专家

# -----------------------------------------------------------------------------
# AI insights placeholder while the model answers
# -----------------------------------------------------------------------------
attendant-insights-analyzing = 分析中...

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
attendant-open-queue = 打开会话队列

# #3438 — Handoff console: queue → claim → resolve → transcript.
handoff-auth-required = 登录后打开 Handoff
handoff-queue-error = 无法加载队列：{error}
handoff-summary-pending = 待处理转接
handoff-summary-total = 队列总数
handoff-summary-avg-wait = 平均等待时间
handoff-summary-longest = 最长等待
handoff-queue-empty-title = 没有未处理的交接
handoff-queue-empty-desc = 当客户在聊天中要求人工（TRANSFER TO HUMAN）或坐席升级对话时，会显示在这里。
handoff-claimed-by = 已分配给 {agent}
handoff-unassigned = 未分配
handoff-unknown-customer = 未知客户
handoff-no-topic = 未记录主题
handoff-wait = 等待
handoff-priority = 优先级
handoff-claim = 领取
handoff-open = 打开
handoff-resolve = 解决
handoff-claimed = 已领取对话
handoff-claim-failed = 领取失败：{error}
handoff-no-conversation = 未选择对话
handoff-select-agent = 选择坐席…
handoff-transferred = 对话已分配
handoff-transferred-context = {conversation} 已转接给 {agent}。
handoff-transfer-failed = 转接失败：{error}
handoff-conversation = 对话
handoff-conversation-error = 无法加载对话：{error}
handoff-no-session = 此交接没有关联的聊天会话。
handoff-thread-empty = 此对话尚未存储任何消息。
handoff-customer = 客户
handoff-agent = 坐席
handoff-reply-sent = 回复已保存到对话
handoff-reply-failed = 回复失败：{error}
handoff-rating-none = 无评分
handoff-resolved-transcript = 已解决 — 记录 {id} 已保存
handoff-resolved = 对话已解决
handoff-resolve-failed = 解决失败：{error}
handoff-agents-empty = 此工作区尚无坐席。
handoff-agents-error = 坐席不可用：{error}
handoff-join-agent = 作为坐席加入
handoff-you = 你
handoff-agent-joined = 你现在是坐席
handoff-agent-join-failed = 无法创建坐席席位：{error}
handoff-agent-name = 坐席姓名：
handoff-agent-email = 坐席邮箱：
handoff-agent-skills = 技能（逗号分隔）：
handoff-agent-create-failed = 无法创建坐席：{error}
handoff-sla-error = SLA 不可用：{error}
handoff-sla-no-data = 尚无已解决的对话
handoff-sla-first-response = 首次响应 < 30秒
handoff-sla-resolution = 解决 < 4小时
handoff-sla-csat = CSAT > 4.0
handoff-sla-target = 目标 {target}%
handoff-sla-first-response-short = 首次响应
handoff-sla-breached = 已违反
handoff-sla-no-breaches = 没有活跃的 SLA 违规
handoff-transcripts-error = 记录不可用：{error}
handoff-transcripts-empty = 尚无记录。解决对话后会保存记录。
handoff-transcript = 记录
handoff-transcript-empty = 此记录未保存消息快照。
handoff-transcript-notes = 解决备注
handoff-transcript-error = 记录不可用：{error}
handoff-deflection-empty = 无分流数据
handoff-deflection-error = 分流数据不可用
handoff-analytics-error = 分析不可用：{error}
handoff-analytics-empty = 尚无已解决的对话 — 首条记录后显示分析。
handoff-analytics-transfers = 转接（已存储）
handoff-analytics-periods = {count} 天有活动
handoff-analytics-avg-wait = 接入坐席前平均等待
handoff-analytics-avg-handle = 平均处理时间
handoff-analytics-satisfaction = 满意度
handoff-channels-error = 渠道不可用：{error}
handoff-channels-empty = 尚无渠道。聊天转入交接后会显示渠道。
handoff-channel-active = 活跃
handoff-channel-waiting = 等待中
handoff-channel-agents = 坐席
handoff-channel-kind = 类型
handoff-channel-source = 来源
handoff-channel-derived = 来自队列
handoff-channel-configured = 已配置
handoff-csat-error = CSAT 不可用：{error}
handoff-csat-overall = 综合得分
handoff-csat-count = {count} 条评分
handoff-csat-positive = 评分 4 或 5
handoff-csat-helpfulness = 有用性
handoff-csat-responses = 回复
handoff-csat-collected = 解决时收集
handoff-csat-recent = 最近评分
handoff-csat-empty = 尚无评分
handoff-csat-no-comment = 无评论
handoff-analytics-day-detail = 等待 {wait} · 处理 {handle}
handoff-all-channels = 所有渠道
handoff-channel-webchat = 网页聊天
handoff-channel-whatsapp = WhatsApp
handoff-channel-telegram = Telegram
handoff-channel-email = 电子邮件
handoff-refresh = 刷新
handoff-stat-active = 进行中的对话
handoff-stat-queue = 队列中
handoff-stat-agents = 可用坐席
handoff-stat-wait = 平均等待（秒）
handoff-stat-csat = CSAT 得分
handoff-agents-invite = + 邀请坐席
handoff-agents-export = 导出 CSV
handoff-col-agent = 坐席
handoff-col-status = 状态
handoff-col-active-chats = 进行中的聊天
handoff-col-handled-today = 今日处理
handoff-col-avg-handling = 平均处理时间
handoff-col-csat = CSAT
handoff-col-skills = 技能
handoff-col-actions = 操作
handoff-deflection-title = 主要分流原因
handoff-col-reason = 原因
handoff-col-count = 数量
handoff-col-trend = 趋势
handoff-recent-csat = 最近 CSAT 回复
handoff-col-date = 日期
handoff-col-customer = 客户
handoff-col-channel = 渠道
handoff-col-rating = 评分
handoff-col-comment = 评论
handoff-col-duration = 时长
handoff-col-messages = 消息
handoff-col-outcome = 结果
handoff-sla-breaches-title = 活跃的 SLA 违规
handoff-col-conversation = 对话
handoff-col-stage = 阶段
handoff-col-elapsed = 已用时间
handoff-col-sla = SLA
handoff-target-agent = 目标坐席
handoff-transfer-reason = 转接原因
handoff-internal-note = 内部备注
handoff-reply-placeholder = 写给客户的回复…
handoff-reply-send = 发送回复
handoff-resolve-title = 解决对话
handoff-outcome = 结果
handoff-outcome-resolved = 已解决
handoff-outcome-transferred = 已转接
handoff-outcome-abandoned = 已放弃
handoff-csat-rating = 客户评分
handoff-notes = 解决备注
handoff-notes-placeholder = 为该客户做了什么？

# --- #3427 attendant join, queue and connection states ---
attendant-queue-loading = 正在加载会话…
attendant-queue-empty = 没有等待中的会话
attendant-filter-empty = 没有符合此筛选条件的会话。
attendant-filter-queue = 筛选会话
attendant-join-title = 作为客服加入
attendant-join-desc = 注册此已登录账户，即可接收机器人转接的会话。
attendant-join = 作为客服加入
attendant-joining = 正在加入…
attendant-join-failed = 无法作为客服加入。
attendant-join-first = 请先作为客服加入，再领取会话。
attendant-join-rejoin = 您之前的会话已结束。请重新加入以接收会话。
attendant-not-joined = 未加入
attendant-status-not-joined = 加入以接收会话
attendant-status-waiting = 等待中
attendant-status-queued = 已排队
attendant-status-assigned = 已分配
attendant-status-active = 进行中
attendant-status-resolved = 已解决
attendant-anonymous = 匿名
attendant-you = 您
attendant-claim = 领取
attendant-claim-next = 接管下一位
attendant-claim-next-title = 接管队列中的下一条会话 (N)
attendant-claim-next-hint = 队列下一位 · 按 N
attendant-claim-next-empty = 没有等待中的会话。队列为空。
attendant-claim-next-taken = 另一位客服已接管该会话。队列已刷新。
attendant-claim-next-denied = 请先以客服身份加入，再接管下一条会话。
attendant-claim-next-unavailable = 队列当前不可用。请重试。
attendant-claim-next-success = 已接管 {name} · 队列位置 {position}
attendant-claim-next-in-progress = 正在接管下一条会话…
attendant-retry = 重试
attendant-connection-offline = 离线
attendant-connection-live = 实时
attendant-connection-polling = 轮询中
attendant-sign-in-required = 请登录以使用客服控制台。
attendant-forbidden = 您没有使用客服控制台的权限。
attendant-server-error = 客服服务不可用。请重试。
attendant-http-error = 请求失败（{status}）
attendant-history-empty = 没有之前的会话。
attendant-no-messages = 暂无消息。
attendant-intent-empty = 正在等待消息…
attendant-intent-general = 一般咨询
attendant-summary-empty = 未选择会话
attendant-ai-intent = 检测到的意图
attendant-transfer-no-agents = 没有其他客服在线。
attendant-select-attendant = 请先选择客服。
attendant-select-first = 请先选择一个会话。
attendant-toast-joined = 您已作为客服上线。
attendant-toast-message-sent = 消息已发送
attendant-toast-message-accepted = 消息已接受，等待发送
attendant-toast-new-conversation = 队列中有新会话
attendant-toast-new-message = 来自 {name} 的新消息
attendant-toast-transfer-in = 有会话已转接给您
attendant-just-now = 刚刚
attendant-reply-greeting = 您好！今天有什么可以帮您？
attendant-reply-help = 我很乐意帮忙。我来查一下。
attendant-reply-anything = 还有其他可以帮您的吗？
attendant-polish = 用 AI 润色消息
attendant-polish-disabled = 消息润色已停用。
attendant-polish-done = 消息已润色。
attendant-polish-empty = 请先输入消息。
attendant-quick-anything = 还有其他可以帮您的吗？
attendant-status-abandoned = 已放弃

# --- #4727 attendant MVP: fixture, canned responses, tags and wrap-up ---
attendant-fixture-load = 加载示例数据
attendant-fixture-ready = 客服示例数据已就绪。
attendant-fixture-forbidden = 需要管理员权限才能加载示例数据。
attendant-fixture-failed = 无法加载示例数据：{error}
attendant-canned-load-failed = 无法加载预设回复。
attendant-tags-edit = 编辑会话标签
attendant-tags-title = 会话标签
attendant-tags-empty = 未应用标签
attendant-tags-none-available = 没有可用标签
attendant-tags-save = 保存标签
attendant-tags-saved = 标签已保存
attendant-tags-load-failed = 无法加载标签。
attendant-wrap-up-title = 结束会话
attendant-wrap-up-code = 结束代码
attendant-wrap-up-code-none = 无结束代码
attendant-wrap-up-no-codes = 没有可用的结束代码
attendant-wrap-up-notes = 结束备注
attendant-wrap-up-notes-placeholder = 添加解决备注以供记录
attendant-wrap-up-follow-up = 需要后续跟进
attendant-wrap-up-follow-up-date = 跟进日期
attendant-wrap-up-confirm = 结束并归档
attendant-wrap-up-codes-load-failed = 无法加载结束代码。
attendant-wrap-up-failed = 无法结束会话：{error}
attendant-toast-wrap-up-done = 会话已结束

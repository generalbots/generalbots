# Transactional email text (#2094). Subject and body only; MIME and envelope stay untouched.

email-greeting = { $name },您好:
email-signoff = 此致敬礼,
email-team = General Bots 团队
email-welcome-subject = 欢迎使用 General Bots Cloud — { $plan } 方案
email-welcome-body = 欢迎使用 General Bots Cloud!您的 { $plan } 方案已生效。您可以访问 { $url } 开始创建机器人并管理工作区。
email-invoice-subject = 发票 #{ $invoice } — General Bots Cloud
email-invoice-body = 已生成新的发票。发票:{ $invoice }。金额:{ $amount } { $currency }。详情请访问 { $url } 查看。
email-payment-success-subject = 付款已确认 — General Bots Cloud
email-payment-success-body = 您支付 { $amount } { $currency } 的款项已确认。方案:{ $plan }。感谢您的订阅!
email-subscription-activated-subject = 订阅已激活 — General Bots Cloud
email-subscription-activated-body = 您的 { $plan } 订阅已生效。您可以访问 { $url } 进行管理。
email-recurring-charge-subject = 定期扣款 — 发票 #{ $invoice }
email-recurring-charge-body = 您的定期订阅已完成扣款。发票:{ $invoice }。金额:{ $amount } { $currency }。详情请访问 { $url } 查看。
email-payment-failed-subject = 付款失败 — 需要处理
email-payment-failed-body = 您支付 { $amount } { $currency } 的款项失败。发票:{ $invoice }。请在 { $url } 更新您的付款方式。
email-subscription-cancelled-subject = 订阅已取消 — General Bots Cloud
email-subscription-cancelled-body = 您的 { $plan } 订阅已取消。如需重新激活,请访问 { $url }。
email-grace-warning-subject = 付款逾期 — 服务暂停警告
email-grace-warning-body = 您的付款已逾期。服务将在 { $days } 天后暂停。请立即在 { $url } 更新付款方式。
email-invitation-subject = 邀请加入 { $org }
email-invitation-body = 您已被邀请加入 { $org }。请在 { $url } 接受邀请。此邀请将于 { $expires } 过期。
email-quota-limit-reached = 您已达到 { $metric } 配额上限。
email-quota-threshold = 您已使用 { $metric } 配额的 { $current }%(阈值:{ $threshold }%)。
email-metric-messages = 消息
email-metric-storage = 存储
email-metric-api-calls = API 调用
email-metric-bots = 机器人
email-metric-users = 用户
email-metric-kb-documents = 知识库文档
email-metric-apps = 应用
email-metric-emails-per-day = 每日邮件
email-metric-builds-per-day = 每日构建
email-metric-uploads-per-hour = 每小时上传

# Sharing and mention notifications (#2094)
email-share-subject = { $sender } 与您共享了 "{ $file }"
email-share-download = 下载 { $file }
email-share-link-expires = 此链接将于 { $date } 过期。您可以随时撤销。
email-share-link-no-expiry = 此链接不会过期。您可以随时撤销。
email-mention-subject = { $author } 在评论中提到了您
email-mention-body = { $author } 在 { $resource_type }({ $resource_id })中提到了您。“{ $preview }”请打开应用查看并回复。

# semantic i18n key (#2542)
mail-new-message = 新邮件

# semantic i18n key (#2542)
mail-cc-bcc = 抄送/密送

# semantic i18n key (#2542)
mail-subject-label = 主题：

# semantic i18n key (#2542)
mail-track-opens = 跟踪打开

# semantic i18n key (#2542)
mail-request-read-receipt = 请求已读回执

# semantic i18n key (#2542)
mail-priority-normal = 普通优先级

# semantic i18n key (#2542)
mail-priority-high = 高优先级

# semantic i18n key (#2542)
mail-priority-low = 低优先级

# semantic i18n key (#2542)
mail-dialog-templates-title = 邮件模板

# semantic i18n key (#2542)
mail-dialog-new-template = + 新建模板

# semantic i18n key (#2542)
mail-dialog-signatures-title = 邮件签名

# semantic i18n key (#2542)
mail-dialog-new-signature = + 新建签名

# semantic i18n key (#2542)
mail-dialog-rules-title = 邮件规则

# semantic i18n key (#2542)
mail-dialog-new-rule = + 新建规则

# semantic i18n key (#2542)
mail-dialog-automatic-replies-title = 自动答复

# semantic i18n key (#2542)
mail-dialog-send-automatic-replies = 发送自动答复

# semantic i18n key (#2542)
mail-dialog-start-date = 开始日期

# semantic i18n key (#2542)
mail-dialog-end-date = 结束日期

# semantic i18n key (#2542)
mail-autoreply-error-date-invalid = 请输入有效的开始日期和结束日期。

# semantic i18n key (#2542)
mail-autoreply-error-end-before-start = 请选择晚于开始日期的结束日期。

# semantic i18n key (#2542)
mail-autoreply-error-body = 请填写收件人将收到的回复内容。

# semantic i18n key (#2542)
mail-autoreply-saving = 正在保存…

# semantic i18n key (#2542)
mail-autoreply-saved = 自动回复设置已保存。

# semantic i18n key (#2542)
mail-autoreply-save-failed = 无法保存自动回复。请重试。

# semantic i18n key (#2542)
mail-dialog-reply-only-org = 仅发送给组织内的人员

# semantic i18n key (#2542)
mail-dialog-add-account-title = 添加电子邮件帐户

# semantic i18n key (#2542)
mail-dialog-account-name = 帐户名称

# semantic i18n key (#2542)
mail-dialog-imap-server = IMAP 服务器

# semantic i18n key (#2542)
mail-dialog-imap-port = IMAP 端口

# semantic i18n key (#2542)
mail-dialog-smtp-server = SMTP 服务器

# semantic i18n key (#2542)
mail-dialog-smtp-port = SMTP 端口

# semantic i18n key (#2542)
mail-dialog-use-ssl-tls = 使用 SSL/TLS

# semantic i18n key (#2542)
mail-dialog-add-account-action = 添加帐户

# semantic i18n key (#2542)
mail-dialog-schedule-send-title = 定时发送

# semantic i18n key (#2542)
mail-dialog-schedule-action = 计划

# semantic i18n key (#2542)
mail-manage-labels-title = 管理标签

# semantic i18n key (#2542)
mail-label-name = 标签名称

# semantic i18n key (#2542)
mail-label-color = 颜色

# semantic i18n key (#2542)
mail-new-signature-title = 新建电子邮件签名

# semantic i18n key (#2542)
mail-signature-name = 签名名称

# semantic i18n key (#2542)
mail-html-content = HTML 内容

# semantic i18n key (#2542)
mail-new-rule-title = 新建邮件规则

# semantic i18n key (#2542)
mail-rule-name = 规则名称

# semantic i18n key (#2542)
mail-condition-sender-contains = 条件（发件人包含）

# semantic i18n key (#2542)
mail-action-star = 加星标

# semantic i18n key (#2542)
mail-new-template-title = 新建邮件模板

# semantic i18n key (#2542)
mail-template-name = 模板名称

# semantic i18n key (#2542)
mail-body-html = 正文 HTML

# semantic i18n key (#2542)
mail-placeholder-label-name = 例如：工作
mail-placeholder-signature-name = 例如：专业签名
mail-placeholder-signature-content = 此致敬礼，<br><b>您的姓名</b>

# semantic i18n key (#2542)
mail-placeholder-rule-name = 例如：归档新闻通讯
mail-placeholder-rule-condition = 例如：newsletter
mail-placeholder-template-name = 例如：欢迎邮件
mail-placeholder-template-subject = 标准欢迎主题
mail-placeholder-template-body = 您好 {{name}}，欢迎来到我们的平台！
mail-placeholder-autoreply-subject = 回复主题
mail-placeholder-autoreply-message = 您的自动回复消息...

# semantic i18n key (#2542)
mail-placeholder-search-emails = 搜索邮件...
mail-placeholder-recipients = 收件人
mail-placeholder-carbon-copy = 抄送
mail-placeholder-blind-carbon-copy = 密送
mail-placeholder-subject = 主题
mail-placeholder-compose-message = 撰写邮件...
mail-placeholder-account-name = 工作、个人等

# semantic i18n key (#2542)
mail-placeholder-imap-server = imap.example.com
mail-placeholder-smtp-server = smtp.example.com
mail-placeholder-username-or-email = 用户名或邮箱
mail-placeholder-password = ••••••••

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
mail-state-empty-title = 此文件夹是空的
mail-state-empty-desc = 新邮件会送到这里。如果需要对方面先开口，您可以自己写一封。
mail-state-empty-action = 写一封邮件
mail-state-loading = 正在加载邮件…
mail-templates-empty-title = 还没有模板
mail-templates-empty-desc = 模板会保存您经常发送的主题和正文，免去重复输入。
mail-templates-empty-action = 创建模板
mail-signatures-empty-title = 还没有签名
mail-signatures-empty-desc = 签名会自动附加到您发送的邮件。只需填写一次姓名、职位和联系方式。
mail-signatures-empty-action = 创建签名
mail-rules-empty-title = 还没有规则
mail-rules-empty-desc = 规则会自动归档、加星或删除来信，例如某个发件人的所有邮件。
mail-rules-empty-action = 创建规则
mail-rules-error-title = 无法加载您的规则
mail-rules-error-desc = 无法加载规则列表。请检查连接并重试。
mail-rule-updating = 正在更新…
mail-rule-enabled = 规则已启用
mail-rule-disabled = 规则已停用
mail-rule-update-failed = 无法更新规则。请重试。

mail-rule-name-required = 请为规则命名。
mail-rule-sender-required = 请输入发件人地址的一部分，例如 @company.com。
mail-rule-scope-hint = 仅检查新收到的邮件。收件箱中已有的邮件不会被更改。
mail-rule-effect = 匹配的新邮件将被处理为：{ $action }。
mail-rule-created = 已创建规则“{ $name }”
mail-rule-create-failed = 无法创建规则。请重试。

mail-recipient-suggestions = Recipient suggestions

# Compose attachment action (#3100)
mail-remove-attachment = 移除附件

# Message list marker for a message that carries parts (#3075)
mail-has-attachment = 包含附件

# Chat SEND MAIL configuration and delivery notices (#3083)
mail-send-not-configured = 外发邮件尚未配置：缺少 { $keys }。请在 设置 › 邮件 中添加邮箱设置。
mail-send-no-mailbox = 尚未连接邮箱账户：请在 设置 › 邮件 中添加您的账户，以便邮件从您自己的地址发送，而不是共享的机器人中继。
mail-send-mailbox-credential = 邮箱 { $account } 没有可用的凭据：请在 设置 › 邮件 中重新连接。
mail-send-delivery-failed = 邮件无法送达：邮件服务器未接受。管理员可以查看服务器日志。
mail-send-disabled = 此构建不提供外发邮件（未启用邮件功能）。

# Mailbox sync failure banner in the message list (#3206)
mail-sync-banner-title = 无法同步邮箱
mail-sync-banner-last-sync = 上次成功同步：
mail-sync-banner-never = 从未
mail-sync-banner-retry = 重试
mail-sync-banner-stale = 正在显示最后下载的邮件。

# Plain reason shown instead of the server's raw error text (#3230)
# The raw text stays in user_email_accounts.last_error and the log.
mail-sync-reason-auth = 邮件服务器拒绝了用户名或密码。
mail-sync-reason-connect = 无法连接到邮件服务器。
mail-sync-reason-unknown = 无法同步邮箱。请检查账户设置。
mail-sync-badge-error = 同步错误

mail-send-sent = 邮件已发送：{ $id }

# Conversation view (#3232): one row per thread.
mail-thread-message-count = { $count } 封邮件
mail-thread-unread-count = { $count } 封未读
mail-thread-senders-more = 另有 { $count } 人
mail-thread-show-quoted = 显示引用文本
mail-thread-empty = 此会话中没有邮件
mail-thread-mark-read = 标记为已读
mail-thread-mark-unread = 标记为未读
mail-thread-star = 加星标
mail-thread-unstar = 取消星标
mail-thread-starred = 已加星标
mail-thread-archive = 归档
mail-thread-actions = 会话操作
mail-thread-signin-required = 登录后才能更改此会话
mail-thread-action-failed = 无法更新此会话
mail-conversation-empty = 还没有会话
mail-list-error-title = 无法加载邮件
mail-list-error-desc = 出现错误。请稍后重试。
mail-thread-refresh = 刷新会话

# #3298 — 排队中的邮件显示已等待多久以及何时重试。
mail-queue-title = 发件箱 — 等待发送
mail-queue-to = 收件人 { $recipients }
mail-queue-waiting = 已排队 { $age } · { $wait } 后重试
mail-queue-waiting-due = 已排队 { $age } · 即将重试
mail-queue-attempts-none = 尚未尝试
mail-queue-attempts-one = 失败 1 次
mail-queue-attempts-many = 失败 { $count } 次
mail-queue-dead = 未发送 — 请查看日志
mail-queue-dead-count = { $count } 封邮件未发送 — 请查看日志
mail-queue-duration-seconds = { $count } 秒
mail-queue-duration-minutes = { $count } 分钟
mail-queue-duration-hours = { $count } 小时
mail-queue-duration-days = { $count } 天

# #3370/#3371 share notifications
email-share-invite-subject = { $sender } 与您共享了一个项目
email-share-invite-body = { $sender } 授予您对 General Bots 中共享项目的 { $role } 权限。
email-share-invite-open = 在 General Bots 中打开

# #3487 — shared Send email action: Mail compose draft from an app record
mail-record-subject = 关于 { $label }
mail-record-context = 关于 { $label }
mail-record-draft-ready = 草稿已在 Mail 中准备好，请检查后再发送。尚未发送任何内容。
mail-record-draft-waiting = 另一个草稿已打开。请完成或丢弃它，然后再次选择发送电子邮件。
mail-record-draft-denied = 您没有发送电子邮件的权限。
mail-record-no-recipient = 此记录没有电子邮件地址。

# #3483 / #3484 — recipient chips, drafts and the signature designer
mail-recipient-source-xrm = 联系人
mail-recipient-source-recent = 最近
mail-recipient-source-directory = 目录
mail-recipient-scope = { $account } 的建议
mail-recipient-invalid = { $address } 不是有效的电子邮件地址。
mail-recipient-domain-unknown = { $address } 不是完整的电子邮件地址，且未配置组织域。
mail-recipient-duplicate = { $address } 已经是收件人。
mail-recipient-count = 已选择 { $count } 位收件人
mail-recipient-added = 已添加 { $count } 个地址
mail-recipient-pasted = 已粘贴 { $count } 个地址
mail-recipient-removed = 已移除 { $address }
mail-recipient-moved = 已将 { $address } 移至 { $field }。
mail-recipient-move = 移动收件人
mail-recipient-move-to = 移至
mail-recipient-move-heading = 将 { $address } 移至…
mail-recipient-remove = 移除 { $address }
mail-recipient-required = 请至少添加一位收件人。
mail-recipient-fix-invalid = 发送前请修正高亮的地址：{ $address }
mail-compose-minimize = 最小化
mail-attachment-inline = 内嵌
mail-attachment-unreadable = 无法读取 { $name }。邮件未发送：请移除此附件或重新选择文件。
mail-attachment-unreadable-generic = 无法读取附件。邮件未发送：请移除该附件或重新选择文件。
mail-schedule-date-required = 请选择日期和时间
mail-schedule-datetime-invalid = 请选择有效的日期和时间
mail-schedule-future-required = 请选择未来的日期和时间
mail-schedule-unavailable = 定时发送不可用。邮件将保留在草稿中。
mail-schedule-created = 已安排在 { $when }
mail-draft-kept = 草稿已保存在此设备上
mail-draft-restored = 草稿已恢复

mail-compose-discard-title = 要丢弃这封草稿吗？
mail-compose-discard-message = 将关闭编辑窗口，并删除尚未发送的收件人、主题、正文和附件，包括保存在此设备上的副本。
mail-compose-discard-confirm = 丢弃草稿
mail-compose-discard-cancel = 继续编辑
mail-draft-unsent = 有未发送的草稿可用。
mail-draft-restore-action = 恢复草稿
mail-draft-replace-title = 替换正在撰写的回复？
mail-draft-replace-message = 恢复“{ $subject }”？这会替换此窗口中的收件人、主题和正文。继续撰写即可保留你的回复。
mail-draft-replace-confirm = 用草稿替换
mail-draft-replace-cancel = 继续撰写回复
mail-draft-attachment-missing = 请重新添加 { $name }：文件过大无法保存。
mail-draft-local-failed = 草稿仅保留在此窗口中：浏览器存储已满。
mail-signature-editor-title = 签名设计器
mail-signature-content = 内容
mail-signature-layout = 版式
mail-signature-layout-stacked = 纵向
mail-signature-layout-inline = 并排
mail-signature-display-name = 显示名称
mail-signature-role = 职位
mail-signature-email = 电子邮件
mail-signature-phone = 电话
mail-signature-links = 链接
mail-signature-add-link = 添加链接
mail-signature-link-label = 链接文字
mail-signature-link-url = 链接地址
mail-signature-link-placeholder = https://
mail-signature-remove-link = 移除链接
mail-signature-logo = 标志 (SVG)
mail-signature-logo-alt = 标志说明
mail-signature-remove-logo = 移除标志
mail-signature-scope = 使用与外观
mail-signature-accent = 强调色
mail-signature-background = 背景色
mail-signature-accounts = 用于账户
mail-signature-use-new = 新邮件
mail-signature-use-replies = 回复
mail-signature-preview-desktop = 桌面
mail-signature-preview-narrow = 窄屏
mail-signature-preview-plain = 纯文本
mail-signature-preview-dark = 深色模式
mail-signature-preview-placeholder = 预览使用示例值；占位符绝不会保存。
mail-signature-saved = 签名已保存
mail-signature-name-required = 请为签名命名。
mail-signature-load-failed = 无法加载签名。
mail-signature-none = 尚未设置默认签名。请在“签名”中选择默认签名，然后重新插入。
mail-signature-insert = 插入签名
mail-signature-default = 默认
mail-signature-preview = 签名预览
mail-signature-rendering = 正在生成图像…
mail-signature-logo-ready = 标志已检查，准备就绪。
mail-signature-save-failed = 签名未保存。
signature-source-empty = 标志为空。
signature-source-too-large = 标志过大。
signature-source-active-content = 标志包含活动内容，已被拒绝。
signature-source-external-resource = 标志试图加载外部资源，已被拒绝。
signature-source-dimensions = 标志尺寸过大。
signature-source-not-svg = 请选择 SVG 标志。
signature-design-invalid = 签名设计无效。
signature-design-invalid-link = 链接必须以 https://、mailto: 或 tel: 开头。
signature-design-too-long = 签名行过长。
signature-design-required = 请添加签名内容。
signature-image-invalid = 签名图像无效。
signature-image-missing = 缺少签名图像。
signature-image-too-large = 签名图像过大。
signature-image-not-jpeg = 签名图像必须是 JPEG。
signature-image-dimensions = 签名图像尺寸超出范围。
signature-image-encode-failed = 无法编码签名图像。
signature-image-content-id = 签名图像引用无效。

# #3485 tone review, #3486 thread context, #3468/#3469 tracking privacy

mail-tone-label = 语气
mail-tone-neutral = 中性
mail-tone-warm = 亲切
mail-tone-concise = 简洁
mail-tone-formal = 正式
mail-tone-firm = 坚定
mail-tone-review = 查看改写
mail-tone-hint = 应用之前不会有任何改动。
mail-tone-review-title = 查看改写
mail-tone-review-note = 引用内容、链接、地址、数值和你的签名保持不变。
mail-tone-before = 之前
mail-tone-after = 之后
mail-tone-protected = 已保护且未改动。
mail-tone-discard = 放弃
mail-tone-undo = 撤销上次应用
mail-tone-apply = 应用
mail-tone-sensitive-confirm = 此草稿可能包含敏感材料。我同意为本次改写将其发送给 AI 提供商。
mail-tone-continue = 继续
mail-tone-working = 正在准备对比…
mail-tone-sensitive = 此草稿可能包含敏感材料。在发送给 AI 提供商之前请确认。
mail-tone-sensitive-required = 勾选确认以继续。
mail-tone-disabled = 此组织已关闭语气编辑。
mail-tone-offline = 无法准备改写。草稿未更改；请重试。
mail-tone-empty = 没有可改写的内容。
mail-tone-protected-list = 保持不变：
mail-tone-protected-none = 此草稿无需保护的内容。
mail-tone-source-ai = 由 AI 助手撰写——应用前请查看。
mail-tone-source-offline = 基于你的文本生成，未使用 AI 提供商。
mail-tone-unchanged = 改写结果与草稿相同。
mail-tone-changed = 准备期间草稿已更改。已保留较新的文本——请重新对比。
mail-tone-compare-again = 重新对比
mail-tone-applied = 已应用改写。你仍可撤销。
mail-tone-undone = 已恢复之前的文本。
mail-tone-discarded = 已放弃改写。草稿未更改。
mail-track-opens-optional = 追踪可能的打开（可选）
mail-tracking-disclosure = 我了解图片加载只是估计，且可能被阻止。
mail-notify-opens = 有打开可能时通知我
mail-possible-open-title = 可能的打开
mail-possible-open-body = 你发送的邮件可能已被打开。请打开 Sent 查看。
mail-tracking-empty-title = 没有追踪的邮件
mail-tracking-empty-desc = 打开追踪是可选的，默认关闭。在撰写窗口中为单封邮件开启即可查看估计。
mail-tracking-disclaimer = 图片加载并不能证明有人阅读了邮件。这些数字只是估计。
mail-tracking-none = 无活动
mail-tracking-one = 可能的打开
mail-tracking-many = { $count } 次可能的打开
mail-tracking-unknown = 活动——未知
mail-tracking-uncertain = 不确定
mail-tracking-estimated = 估计
mail-tracking-revoked = 已撤销
mail-tracking-last = 最后活动：{ $date }
mail-tracking-estimated-opens = 可能的打开次数（估计）
mail-tracking-unknown-short = 未知
mail-tracking-no-eligible = 没有可归因于个人的请求。
mail-tracking-revoke = 撤销追踪
mail-tracking-revoked-note = 追踪已撤销。之后的请求将被忽略。
mail-tracking-detail-meta = 此邮件的发送活动
mail-tracking-sent = 已发送
mail-tracking-to = 收件人
mail-tracking-expires = 令牌过期
mail-tracking-breakdown = 原始图片加载：{ $raw } · 未归因：{ $unknown }
mail-tracking-delete = 删除追踪数据
mail-tracking-back = 返回 Sent
mail-sent-summary-possible = { $count } 次可能的打开（估计）
mail-sent-summary-unknown = { $count } 次无法归因的活动
mail-sent-summary-details = 查看 Sent 活动
mail-tracking-deleted = 追踪数据已删除
mail-tracking-deleted-desc = 此邮件不再报告打开情况。
mail-tracking-revoke-failed = 无法撤销追踪。
mail-tracking-delete-failed = 无法删除追踪数据。
mail-assist-title = 询问此会话
mail-assist-scope-note = 只读取勾选的邮件；密送和追踪不会包含。
mail-assist-intent = 意图
mail-assist-intent-placeholder = 你想了解或起草什么？
mail-assist-reference = 参考
mail-assist-scope = 范围内的邮件
mail-assist-mode-ask = 询问此会话
mail-assist-mode-summarize = 总结
mail-assist-mode-commitments = 查找承诺
mail-assist-mode-draft = 起草回复
mail-assist-ai = 由 AI 助手撰写——使用前请查看。
mail-assist-offline = 基于所选文本生成，未使用 AI 提供商。
mail-assist-use-draft = 用作回复草稿
mail-assist-disclaimer = AI 文本可能有误。发送前请核对事实、姓名、日期和附件。
mail-assist-failed = 助手无法回答。请重试。
mail-smart-reply-title = 智能回复
mail-smart-reply-preparing = 正在准备建议…
mail-smart-reply-unavailable = 智能回复不可用。请撰写回复或重试。
mail-smart-reply-templates = 回复模板
mail-smart-reply-question-1 = 好的 — 我可以帮忙。
mail-smart-reply-question-2 = 我需要更多细节才能准确回答。您能说明一下吗？
mail-smart-reply-question-3 = 我会核实事实并给出准确答复。
mail-smart-reply-scheduling-1 = 提议的时间我可以。
mail-smart-reply-scheduling-2 = 那个时间我不行。我们可以换一个吗？
mail-smart-reply-scheduling-3 = 请确认您方便的时间。
mail-smart-reply-thanks-1 = 不客气。
mail-smart-reply-thanks-2 = 很高兴能帮上忙。
mail-smart-reply-thanks-3 = 感谢更新。
mail-smart-reply-data-1 = 我可以发送您需要的项目。
mail-smart-reply-data-2 = 我会查看现有内容并分享。
mail-smart-reply-data-3 = 您需要哪个项目？我想发送正确的那个。
mail-smart-reply-stale = 消息已更改。请重新选择回复。
mail-smart-reply-ready = 致 { $name } 的回复已准备好供审核
mail-followup-title = 从此会话创建
mail-followup-status = 已准备——尚未创建
mail-followup-destination = 目标
mail-followup-permissions = 权限
mail-followup-time = 时间
mail-followup-attachments = 附加内容
mail-followup-open = 打开目标
mail-followup-no-attachments = 未选择附件。
mail-followup-retry = 此操作已存在；显示的是同一操作，而非重复项。
mail-followup-default-title = 来自会话的后续事项
mail-followup-failed = 无法准备后续事项。请重试。
mail-followup-task = 任务
mail-followup-calendar = 日历邀请
mail-followup-meet = Meet 后续
mail-followup-drive = Drive 副本
mail-related-title = 相关记录
mail-related-note = 仅限此会话已显示的内容——密送和追踪保持私密。
mail-related-none = 尚未关联记录。在下方搜索以关联此会话。
mail-related-unlink = 取消关联
mail-related-contact = 联系人
mail-related-account = 客户
mail-related-opportunity = 商机
mail-related-ticket = 工单
mail-related-search-placeholder = 搜索此工作区
mail-related-hint = 选择类型并搜索工作区。
mail-related-no-match = 此工作区没有匹配的记录。
mail-related-link = 关联
mail-related-audit = 关联历史
mail-related-link-failed = 无法关联记录。
mail-related-unlink-failed = 无法取消关联记录。
mail-related-search-failed = 搜索不可用。

# Mail inbox, folders, triage and reading pane (#3466 / #3481 / #3482 / #3502)
mail-account-all = 所有邮箱
mail-account-label = 邮箱
mail-account-setup-hint = 填写邮箱地址以及提供商提供的收发件服务器名称。连接测试通过后才会保存。
mail-accounts = 帐户
mail-add-account = 添加帐户

# First-run sender/setup failures (#3831) — no server field names here.
mail-setup-missing-sender = 请添加电子邮件账户以发送此邮件。未发送任何内容。
mail-setup-missing-sender-detail = 您的邮件仍保持打开。设置账户后，请检查邮件并点击发送。
mail-setup-auth-expired = 您的邮件登录已过期或被拒绝。未发送任何内容。
mail-setup-auth-expired-detail = 请重新登录该账户，然后重试发送。您的邮件仍保持打开。
mail-setup-permission = 此账户无权发送邮件。未发送任何内容。
mail-setup-permission-detail = 请使用其他发件人，或向管理员申请权限后重试。
mail-setup-load-failed = 无法加载您的邮件账户。未发送任何内容。
mail-setup-load-failed-detail = 请检查网络连接并重试。
mail-setup-unreachable = 无法连接邮件服务器。未发送任何内容。
mail-setup-unreachable-detail = 请检查网络连接和账户的服务器设置，然后重试。
mail-setup-choose-account = 请选择要发送此邮件的账户。未发送任何内容。
mail-setup-choose-account-detail = 请选择您的某个邮件账户，然后再次点击发送。
mail-setup-choose-account-action = 选择账户
mail-setup-loading = 正在加载您的邮件账户…
mail-setup-unknown = 邮件服务无法发送此邮件。未发送任何内容。
mail-setup-unknown-detail = 请重试。如果问题持续出现，请检查账户设置。
mail-apply = 应用
mail-archive-denied = 会话已过期。请重新登录后再归档邮件。
mail-archive-done = 已归档。移动了 { $count } 个会话。
mail-archive-error = 无法完成归档。你的邮件没有改变。
mail-archive-none-selected = 请先选择一个会话。
mail-archive-nothing = 没有归档任何内容：所选项目已不在此邮箱中。
mail-archive-offline = 当前离线。没有归档任何内容。
mail-archive-partial = 已归档 { $done }/{ $total }；{ $failed } 个已不可用。
mail-archive-selection = 归档所选
mail-archive-single = 归档邮件
mail-archive-thread = 归档会话
mail-archive-undo = 撤销
mail-archive-undo-progress = 正在恢复…
mail-archive-undone = 已将 { $count } 封邮件恢复到原文件夹。
mail-categories = 分类
mail-categories-empty = 还没有分类。创建一个分类即可在不移动邮件的情况下分组。
mail-categorize = 分类…
mail-categorize-apply = 应用
mail-categorize-done = 分类已更新。
mail-categorize-none = 没有任何改变。
mail-categorize-remove = 移除
mail-categorize-title = 应用或移除分类
mail-category-active = 分类筛选：{ $names }
mail-category-clear = 清除筛选
mail-category-create = 新建分类
mail-category-empty-title = 没有邮件带有此分类
mail-category-empty-desc = 将分类应用到邮件，或在导航中选择其他分类。
mail-chat-access-denied = 你已无权访问此会话。
mail-chat-ask = 询问 Chat
mail-chat-checking = 正在检查访问权限…
mail-chat-context-prefix = 上下文：邮件 { $label }
mail-chat-default-question = 为这封邮件起草一封礼貌的回复。
mail-chat-folder = 文件夹
mail-chat-from-line = 来自 { $sender } · 此会话有 { $count } 封邮件
mail-chat-includes = 将添加的内容
mail-chat-insert = 添加到回复草稿
mail-chat-inserted = 已添加到回复草稿。请检查后发送。
mail-chat-messages = 会话中的邮件：{ $count }
mail-chat-opening = 正在打开会话…
mail-chat-question = 你的问题
mail-chat-question-prefix = 问题：{ $question }
mail-chat-question-required = 请先输入问题。
mail-chat-reference = 邮件：{ $subject }
mail-chat-remove-context = 移除上下文
mail-chat-review = 检查上下文后，将其添加到聊天草稿。
mail-chat-review-empty = 请先在 Chat 中准备回复，然后在此检查。
mail-chat-review-ready = 回复已准备好。添加到草稿前请先检查。
mail-chat-review-stale = 准备回复时草稿已更改。请重新检查建议。
mail-chat-sender = 发件人：{ $sender }
mail-chat-type-mail = 邮件
mail-chat-unavailable = 聊天当前不可用。请打开 Chat 后重试。
mail-clear-selection = 清除选择
mail-collapse-all = 全部折叠
mail-conversation-timeline = 会话时间线
mail-count-messages = { $count } 个会话
mail-count-one = 1 个会话
mail-density-comfortable = 舒适
mail-density-compact = 紧凑
mail-density-toggle = 紧凑视图
mail-draft-reply-chat = 为这封邮件起草回复
mail-reply-target-required = 请选择要回复的邮件。
mail-empty-setup-action = 添加邮箱
mail-empty-setup-desc = 邮件需要邮箱才能读取。添加你的地址和提供商服务器名称；保存前会测试连接。
mail-empty-setup-title = 连接你的第一个邮箱
mail-expand-all = 全部展开
mail-filter-attachment = 含附件
mail-filter-date = 自
mail-filter-from = 发件人
mail-filter-unread = 未读
mail-folder-actions = 文件夹操作
mail-folder-created = 已在此邮箱中创建文件夹。
mail-folder-local-only = 文件夹仅在此邮箱本地有效；不会更改提供商。
mail-folder-name = 文件夹名称
mail-folder-name-required = 请输入文件夹名称。
mail-folder-new = 新建文件夹
mail-folder-pin = 固定文件夹
mail-folder-remove = 移除文件夹
mail-folder-remove-confirm = 移除“{ $name }”？其中的邮件将移到废纸篓。
mail-folder-removed = 文件夹已移除；其邮件已移到废纸篓。
mail-folder-rename = 重命名文件夹
mail-folder-renamed = 已在此邮箱中重命名文件夹。
mail-folder-unpin = 取消固定
mail-folder-unread-count = { $count } 封未读
mail-folders-aria = 邮箱
mail-folders-title = 你的文件夹
mail-list-empty-search-desc = 清除筛选，或尝试其他发件人、日期或附件。
mail-list-empty-search-title = 没有匹配的邮件
mail-move-done = 已将 { $count } 个会话移动到 { $folder }。
mail-move-no-match = 没有匹配的文件夹。
mail-move-none = 没有移动任何内容。
mail-move-one-account = 一次只能选择一个邮箱中的邮件。
mail-move-search = 搜索文件夹
mail-move-title = 移动到文件夹
mail-move-to = 移动到…
mail-offline-desc = 正在显示已下载的邮件。发送和归档需要连接。
mail-online-resumed = 已恢复在线。
mail-rail-collapse = 折叠邮箱
mail-rail-expand = 展开邮箱
mail-rail-toggle = 显示或隐藏邮箱
mail-reading-pane-hide = 隐藏阅读窗格
mail-reading-pane-show = 显示阅读窗格
mail-refresh = 刷新
mail-shortcut-archive = 归档会话
mail-forwarded-message = 转发的邮件
mail-forward-from = 发件人: { $value }
mail-forward-date = 日期: { $value }
mail-forward-subject = 主题: { $value }
mail-forward-empty = 原始邮件没有正文。
mail-forward-attachments = 附件: { $value }
mail-forward-load-failed = 无法加载原始邮件，因此未转发。
mail-forward-attachments-unnamed = 附件：已包含（文件名不可用）
mail-shortcut-compose = 新邮件
mail-shortcut-disabled-hint = 在输入框中输入时快捷键会暂停。
mail-shortcut-forward = 转发
mail-shortcut-help = 显示此指南
mail-shortcut-next = 下一个会话
mail-shortcut-open-conv = 打开会话
mail-shortcut-previous = 上一个会话
mail-shortcut-reply = 回复
mail-shortcut-reply-all = 全部回复
mail-shortcut-search = 搜索
mail-shortcut-undo = 撤销归档
mail-shortcuts-title = 键盘快捷键
mail-thread-forward = 转发
mail-thread-more = 更多
mail-thread-select = 选择 { $subject }
mail-undo-expired = 撤销时间已过。
mail-tracking-prefs = 通知设置
mail-tracking-mute = 将可能的打开通知静音 24 小时
mail-tracking-quiet = 免打扰时段
mail-tracking-quiet-from = 从
mail-tracking-quiet-to = 到
mail-tracking-prefs-save = 保存通知设置
mail-tracking-prefs-saved = 通知设置已保存。
mail-tracking-prefs-failed = 通知设置未保存。
mail-count-selected = { $count } 项已选择
mail-search-results = “{ $query }”的 { $count } 条结果
mail-search-load-more = 加载更多
mail-search-loaded = 已加载 { $count } 条“{ $query }”的结果
mail-search-loaded-count = 已加载 { $count } 条

# #3675 — Mail compose toolbar commands (mail keeps its own namespace).
mail-command-attach = 附加文件
mail-command-bold = 加粗
mail-command-italic = 斜体
mail-command-underline = 下划线
mail-command-bulleted-list = 项目符号列表
mail-command-numbered-list = 编号列表
mail-command-insert-link = 插入链接
mail-command-insert-image = 插入图片
mail-command-insert-template = 插入模板
mail-command-insert-signature = 插入签名
mail-placeholder-email = you@example.com
mail-refresh-unavailable = 无法刷新邮件，请重试。

mail-followup-review = 创建前审核
mail-followup-review-hint = 已从邮件会话“{title}”准备。确认前不会创建任何内容。
mail-followup-prefill = 已预填供审核
mail-followup-thread = 邮件会话
mail-followup-opened = 已在 {app} 中打开审核 — 尚未创建。
mail-followup-confirm-copy = 确认复制
mail-followup-drive-saving = 正在保存副本到 Drive...
mail-followup-drive-created = 副本已保存到 Drive。
mail-followup-destination-task = 任务 — 新任务
mail-followup-destination-calendar = 日历 — 新事件
mail-followup-destination-meet = Meet — 新会议室
mail-followup-destination-drive = Drive — 从邮件复制
mail-followup-permission-task = 创建对工作区和负责人可见的任务。
mail-followup-permission-calendar = 在您的日历中创建事件；来宾需要邀请。
mail-followup-permission-meet = 在此工作区创建会议室；加入使用您的账户。
mail-followup-permission-drive = 将所选内容复制到您的 Drive 工作区。
mail-followup-prefill-task = 任务标题和截止日期（如提供）及会话引用；点击创建任务前不会保存。
mail-followup-prefill-calendar = 事件标题和开始/结束时间及会话引用；点击保存前不会保存。
mail-followup-prefill-meet = 会议标题和描述及会话引用；点击创建并加入前不会创建。
mail-followup-prefill-drive = 带会话引用和所选附件的 Drive 副本；点击确认复制前不会保存。
mail-download-attachment = 下载附件
mail-sent-success = 邮件已发送
mail-sent-local-demo = 已保存到本地演示邮箱的“已发送”中。未发送任何外部邮件。
mail-label-created = 标签已创建
mail-template-saved = 模板已保存
mail-rule-delete-confirm = 删除此规则？
mail-rule-deleted = 规则已删除
mail-rule-delete-failed = 无法删除该规则。请重试。

# #3680 work item / narrow / review strings
mail-followup-from-email = 邮件跟进
mail-followup-participants = 参与者
mail-followup-participants-empty = 未选择参与者。
mail-rail-resize-label = 调整邮箱栏宽度
mail-rail-resize-hint = 拖动或使用方向键调整邮箱栏宽度
mail-draft-minimized-label = 已最小化草稿：{subject}

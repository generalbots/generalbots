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

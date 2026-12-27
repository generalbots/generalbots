# General Bots - Error Messages (English)
# This file contains all error message translations

# =============================================================================
# HTTP Errors
# =============================================================================

error-http-400 = 错误的请求。请检查您的输入。
error-http-401 = 需要身份验证。请登录。
error-http-403 = 您无权访问此资源。
error-http-404 = { $entity } 未找到。
error-http-409 = 冲突：{ $message }
error-http-429 = 请求太多。请等待{ $seconds }秒。
error-http-500 = 内部服务器错误。请稍后重试。
error-http-502 = 坏网关。服务器收到无效响应。
error-http-503 = 服务暂时不可用。请稍后重试。
error-http-504 = 请求在 { $milliseconds }ms 后超时。

# =============================================================================
# Validation Errors
# =============================================================================

error-validation-required = { $field } 为必填项。
error-validation-email = 请输入有效的电子邮件地址。
error-validation-url = 请输入有效的网址。
error-validation-phone = 请输入有效的电话号码。
error-validation-min-length = { $field } 必须至少为 { $min } 个字符。
error-validation-max-length = { $field } 不得超过 { $max } 个字符。
error-validation-min-value = { $field } 必须至少为 { $min }。
error-validation-max-value = { $field } 不得超过 { $max }。
error-validation-pattern = { $field } 格式无效。
error-validation-unique = { $field }已经存在。
error-validation-mismatch = { $field } 与 { $other } 不匹配。
error-validation-date-format = 请以 { $format } 格式输入有效日期。
error-validation-date-past = { $field } 必须是过去式。
error-validation-date-future = { $field }一定是未来的。

# =============================================================================
# Authentication Errors
# =============================================================================

error-auth-invalid-credentials = 电子邮件或密码无效。
error-auth-account-locked = 您的帐户已被锁定。请联系支持人员。
error-auth-account-disabled = 您的帐户已被禁用。
error-auth-session-expired = 您的会话已过期。请重新登录。
error-auth-token-invalid = 令牌无效或过期。
error-auth-token-missing = 需要身份验证令牌。
error-auth-mfa-required = 需要多重身份验证。
error-auth-mfa-invalid = 验证码无效。
error-auth-password-weak = 密码太弱。请使用更强的密码。
error-auth-password-expired = 您的密码已过期。请重置它。

# =============================================================================
# Configuration Errors
# =============================================================================

error-config = 配置错误：{ $message }
error-config-missing = 缺少配置：{ $key }
error-config-invalid = { $key } 的配置值无效：{ $reason }
error-config-file-not-found = 未找到配置文件：{ $path }
error-config-parse = 解析配置失败：{ $message }

# =============================================================================
# Database Errors
# =============================================================================

error-database = 数据库错误：{ $message }
error-database-connection = 无法连接到数据库。
error-database-timeout = 数据库操作超时。
error-database-constraint = 数据库约束违规：{ $constraint }
error-database-duplicate = 具有此 { $field } 的记录已存在。
error-database-migration = 数据库迁移失败：{ $message }

# =============================================================================
# File & Storage Errors
# =============================================================================

error-file-not-found = 未找到文件：{ $filename }
error-file-too-large = 文件太大。最大尺寸为 { $maxSize }。
error-file-type-not-allowed = 不允许的文件类型。允许的类型：{ $allowedTypes }。
error-file-upload-failed = 文件上传失败：{ $message }
error-migration-bundle-unsupported = 此打包文件由另一个助手以本导入器无法读取的格式导出（{ $detectedFormat } v{ $detectedVersion }）；本服务器读取 { $expectedFormat } v{ $expectedVersion }。
error-migration-bundle-unreadable = 无法读取打包文件：缺少清单，或清单不是有效的 JSON。
error-file-read = 读取文件失败：{ $message }
error-file-write = 写入文件失败：{ $message }
error-storage-full = 超出存储配额。
error-storage-unavailable = 存储服务不可用。

# =============================================================================
# Network & External Service Errors
# =============================================================================

error-network = 网络错误：{ $message }
error-network-timeout = 连接超时。
error-network-unreachable = 服务器无法访问。
error-service-unavailable = 服务不可用：{ $service }
error-external-api = 外部API错误：{ $message }
error-rate-limit = 速率有限。 { $seconds }s 后重试。

# =============================================================================
# Bot & Dialog Errors
# =============================================================================

error-bot-not-found = 未找到机器人：{ $botId }
error-bot-disabled = 该机器人目前已被禁用。
error-bot-script-error = 第{ $line }行的脚本错误：{ $message }
error-bot-timeout = 机器人响应超时。
error-bot-quota-exceeded = 超出机器人使用配额。
error-dialog-not-found = 找不到对话框：{ $dialogId }
error-dialog-invalid = 无效的对话框配置：{ $message }

# =============================================================================
# LLM & AI Errors
# =============================================================================

error-llm-unavailable = AI服务目前不可用。
error-llm-timeout = AI 请求超时。
error-llm-rate-limit = 超出 AI 速率限制。请稍等后再重试。
error-llm-content-filter = 内容已根据安全准则进行过滤。
error-llm-context-length = 输入太长。请缩短您的消息。
error-llm-invalid-response = 收到来自 AI 服务的无效响应。
error-llm-empty-response = 抱歉，我现在无法处理您的消息。请几秒钟后重试。
error-model-busy = 本地模型正忙于其他请求。请稍候再试。
error-model-not-ready = 本地模型尚未就绪。请稍候再试。

# =============================================================================
# Email Errors
# =============================================================================

error-email-send-failed = 发送邮件失败：{ $message }
mail-ui-no-account = 请添加电子邮件账户以发送此邮件。未发送任何内容。
mail-ui-not-configured = 请添加电子邮件账户以发送此邮件。未发送任何内容。
mail-ui-unreachable = 无法连接邮件服务器 { $server } 的端口 { $port }。请检查网络连接并重试。
mail-ui-auth-failed = 邮件服务器 { $server } 拒绝了登录。请重新登录并重试。
mail-ui-oauth-not-connected = 您的邮件登录已过期或被拒绝。未发送任何内容。
mail-ui-queued = 邮件服务器暂时无法连接。邮件已保存在本地队列中，将自动发送，无需重发。
error-email-invalid-recipient = 收件人电子邮件地址无效：{ $email }
error-email-attachment-failed = 附加文件失败：{ $filename }
error-email-template-not-found = 未找到电子邮件模板：{ $template }

# =============================================================================
# Calendar & Scheduling Errors
# =============================================================================

error-calendar-conflict = 时间段与现有活动冲突。
error-calendar-past-date = 无法安排过去的事件。
error-calendar-invalid-recurrence = 无效的重复模式。
error-calendar-event-not-found = 未找到活动：{ $eventId }

# =============================================================================
# Task Errors
# =============================================================================

error-task-not-found = 未找到任务：{ $taskId }
error-task-already-completed = 任务已经完成了。
error-task-circular-dependency = 在任务中检测到循环依赖。
error-task-invalid-status = 任务状态转换无效。

# =============================================================================
# Permission Errors
# =============================================================================

error-permission-denied = 您无权执行此操作。
error-permission-resource = 您无权访问此{ $resource }。
error-permission-action = 你不能{ $action }这个{ $resource }。
error-permission-owner-only = 只有所有者才能执行此操作。

# =============================================================================
# Generic Errors
# =============================================================================

error-internal = 内部错误：{ $message }
error-unexpected = 发生意外错误。请再试一次。
error-not-implemented = 该功能尚未实现。
error-maintenance = 系统正在维护中。请稍后重试。
error-unknown = 发生未知错误。

error-locale-invalid = 请求的语言无效。
error-locale-unsupported = 此语言不可用。
error-locale-persist-failed = 无法保存您的语言偏好。
error-bot-id-required = 机器人 ID 是必需的。
error-bot-id-invalid = 机器人 ID 无效。
error-bot-name-required = 机器人名称是必需的。
error-token-invalid-format = 令牌格式无效。
error-token-signing-failed = 无法签署令牌。
error-token-signature-invalid = 令牌签名无效。
error-token-payload-invalid = 令牌负载无效。
error-token-payload-json-invalid = 令牌负载不是有效的 JSON。
error-cloud-token-required = 请提供 cloud_token。
error-llm-subscription-token-missing = 缺少订阅令牌。
error-llm-token-store-unavailable = 令牌存储不可用。
error-llm-subscription-token-expired = 订阅令牌已过期;请重新发送消息。
error-llm-prompt-missing = 请求中没有提示词。
error-llm-account-unlinked = 请先在设置 → AI 账户中连接您的 Claude 或 ChatGPT 账户。
attendance-no-attendant-matching-skills = No attendant was found with the required skills.
attendance-response-sent = Response sent.
error-agent-drive-bad-bot = The bot record for this conversation is not valid.
error-agent-drive-bad-owner = The conversation owner record is not valid.
error-agent-drive-bad-path = The Drive path returned by the store is not valid.
error-agent-drive-conversation-not-found = Conversation not found.
error-agent-drive-database-unavailable = The file store is temporarily unavailable.
error-agent-drive-file-missing = The file is not in the workspace output folder.
error-agent-drive-forbidden = This conversation belongs to another user.
error-agent-drive-link-failed = Could not create the share link.
error-agent-drive-lookup-failed = Could not read the conversation. Please try again.
error-agent-drive-named-files-missing = The requested files are not in the workspace output folder.
error-agent-drive-no-files = There are no files in the workspace output folder.
error-agent-drive-save-failed = Could not save any file to Drive.
error-agent-drive-save-one-failed = Could not save the file to Drive.
error-agent-drive-workspace-stopped = The agent workspace is not running.
error-agent-vm-disabled = Agent/VM is disabled for this conversation. Turn it on in the chat controls to use the workspace.
error-ai-account-agent-invalid = The agent must be reasoning, agentic or fast.
error-ai-account-not-connected-chat = Connect the account before selecting it for chat.
error-ai-account-not-connected-vibe = Connect the account before assigning it to Vibe.
error-ai-account-unknown-provider = The AI account provider is unknown.
error-ai-account-workspace-unavailable = The agent workspace is not available in this build.
error-attendance-attendant-id-required = An attendant id is required.
error-attendance-session-id-invalid = The session id is invalid.
error-attendance-session-not-found = Session not found.
error-attendance-webhook-not-found = Webhook not found.
error-autotask-fields-required = Title, schedule and command are required.
error-autotask-intent-required = Describe what the task should do.
error-autotask-kind-invalid = The kind must be 'cron' or 'systemd'.
error-autotask-schedule-invalid = The schedule must be a valid five-field cron expression.
error-autotask-not-found = Autotask not found.
error-collab-comment-body-required = A comment body is required.
error-collab-comment-not-found = The comment was not found.
error-collab-comment-resolve-forbidden = The comment was not found, or it is not yours to resolve.
error-collab-comment-too-long = The comment is limited to 8000 characters.
error-collab-content-required = Content is required.
error-collab-content-too-large = The content is too large.
error-collab-grant-not-found = The grant was not found.
error-collab-invalid-action = The action is invalid.
error-collab-invalid-base-version = The base version is invalid.
error-collab-invalid-client-op-id = 操作 ID 无效。
error-collab-stale-base-version = 自该基准版本以来资源已发生变化。
error-collab-invalid-cursor = The 'before' cursor is invalid.
error-collab-invalid-emoji = The emoji is invalid.
error-collab-invalid-grantee-id = The grantee id is invalid.
error-collab-invalid-grantee-type = The grantee type must be 'user' or 'domain'.
error-collab-invalid-name = The name is invalid.
error-collab-invalid-new-owner = The new owner id is invalid.
error-collab-invalid-op-type = The operation type is invalid.
error-collab-invalid-parent = The parent id is invalid.
error-collab-invalid-resolution = The resolution must be 'accept-server' or 'accept-client'.
error-collab-invalid-resource = The resource type or resource id is invalid.
error-collab-invalid-role = The role is invalid.
error-collab-link-not-found = The share link was not found.
error-collab-not-a-conflict = The operation is not an unresolved conflict.
error-collab-operation-not-found = The operation was not found.
error-collab-owner-only = Only the owner can do this.
error-collab-version-not-found = The version was not found.
error-computer-use-action-id-mismatch = The action id does not match the path.
error-computer-use-action-not-found = Action not found.
error-computer-use-browser-only = This action must run in the browser panel.
error-computer-use-kind-invalid = The kind must be 'browser' or 'terminal'.
error-computer-use-no-consent = There is no consent record for this action; approve it first.
error-computer-use-session-required = A session id is required.
error-computer-use-url-missing = The action has no URL.
error-conversation-not-found = The conversation was not found.
error-conversation-session-invalid = The conversation session is invalid.
error-db-unavailable = The database is unavailable right now. Please try again.
error-drive-sync-conflict-path-escape = The conflict path escapes its sync folder.
error-drive-sync-conflict-path-required = A conflict path is required.
error-drive-sync-field-absolute = { $field } must be an absolute path.
error-drive-sync-field-drive-folder = The Drive folder
error-drive-sync-field-local-folder = The local folder
error-drive-sync-field-not-folder = { $field } is not a folder on this machine: { $path }
error-drive-sync-field-outside-workspace = { $field } must be inside the caller's workspace: { $path }
error-drive-sync-field-parent = { $field } must not contain '..'.
error-drive-sync-field-required = { $field } is required.
error-drive-sync-job-exists = A sync job named { $name } already exists.
error-drive-sync-job-name-required = A sync job name is required.
error-drive-sync-job-not-found = Sync job { $id } was not found.
error-drive-sync-task-failed = The { $task } task failed: { $error }
error-file-archive-unsafe = The archive was refused: { $reason }.
error-file-content-mismatch = The file content does not match its type ({ $expected } expected, { $detected } found).
error-file-empty = The uploaded file is empty.
error-file-extension-blocked = Files with the .{ $extension } extension are not allowed.
error-file-extension-unknown = The .{ $extension } extension is not recognised.
error-file-name-invalid = The file name is not valid.
error-goal-run-advance-refused = The run cannot advance in its current state.
error-goal-run-not-paused = This goal run is not paused.
error-goal-run-program-required = 目标运行需要程序 (tool:<name>) 或带指标来源的关键结果。
error-goal-run-program-invalid = 程序引用必须指定此机器人 .gbdialog 中的工具 (tool:<name>)。
error-goal-run-program-missing = 程序 tool:<name> 尚未提交到此机器人的 .gbdialog。请先提交再绑定运行。
error-goal-run-demo-disabled = 模拟目标运行已禁用。请配置程序或指标来源。
error-goal-run-key-result-required = 请选择此次运行更新的关键结果。
error-goal-run-not-found = 未找到目标运行。
error-goal-run-cron-invalid = cron 表达式无效。请使用五个字段：分 时 日 月 星期。
error-goal-run-cron-required = cron 模式需要一个表达式。
error-goal-run-timezone-invalid = 时区不是有效的 IANA 名称（例如 America/New_York）。
error-goal-run-schedule-conflict = 计划与此运行冲突：cron 表达式需要 cron 模式，演示运行不能安排计划。
error-goal-run-schedule-mode-invalid = 计划模式必须是 interval 或 cron。
error-goal-run-already-active = 此关键结果已有活动运行。请先暂停或停止它。
error-goal-run-schedule-locked = 更改计划前请先暂停运行。
error-goal-run-not-running = This goal run is not running.
error-group-budget-amount-invalid = The amount must be zero or positive.
error-group-budget-caps-invalid = The caps must be zero or positive (zero means no limit).
error-group-budget-invalid-id = The budget id is invalid.
error-group-budget-not-found = The group budget was not found.
error-http-no-route = No route matches this path.
error-invalid-value = The supplied value could not be parsed.
error-org-auth-service-unavailable = The directory service is not available.
error-org-default-delete = The default organization cannot be deleted.
error-org-name-required = The organization name is required.
error-org-settings-save-failed = Could not save the organization settings.
error-org-tenant-missing = No tenant exists yet — run the migrations or the bootstrap first.
error-peer-network-disabled = The peer network is disabled on this node.
error-peer-network-forbidden = An administrator session is required for this peer control.
error-peer-network-invalid = The peer request is not valid: { $message }
error-peer-network-payload-store-full = The peer payload store is full: { $message }
error-peer-network-recipient-required = The recipient query parameter is required.
error-peer-network-registry-full = The peer registry is full.
error-peer-network-unauthorized = A valid peer bearer token is required.
error-peer-network-unconfigured = This node has no peer token configured, so peer endpoints are closed.
error-peer-network-unknown-node = Unknown peer node: { $message }
error-people-invalid-end-date = The end date is invalid. Use the YYYY-MM-DD format.
error-people-invalid-start-date = The start date is invalid. Use the YYYY-MM-DD format.
error-person-not-found = Person not found.
error-product-not-found = Product not found.
error-product-name-required = 产品名称为必填项。
error-product-invalid-price = 请输入大于或等于零的有效价格。
error-product-invalid-cost = 请输入大于或等于零的有效成本，或留空。
error-product-invalid-tax-rate = 请输入大于或等于零的有效税率。
error-product-invalid-unit = 请输入单位。
error-product-invalid-stock = 请输入大于或等于 -1 的整数库存数量。
error-product-invalid-threshold = 请输入大于或等于零的整数低库存阈值。
error-product-invalid-status = 请选择激活或不激活。
error-product-invalid-movement = 请选择有效的库存变动类型。
error-product-invalid-quantity = 请输入大于或等于零的库存数量。
error-product-invalid-result = 计算后的库存数量超出有效范围。
error-service-invalid-value = The service value is invalid.
error-service-not-found = Service not found.
error-service-price-required = This service has no price; provide a value.
error-subagent-invalid-tasks = The sub-agent tasks are invalid.
error-subagent-no-llm = No LLM provider is configured for sub-agents.
error-team-not-found = Team not found.
error-terminal-action-id-required = Terminal execution requires an approved action id.
error-terminal-approval-required = Terminal execution requires explicit user approval.
error-terminal-blocked-pattern = The command matches a blocked destructive pattern.
error-terminal-command-required = A command is required.
error-terminal-command-too-long = The command is limited to 16000 characters.
error-terminal-timeout = The command timed out.
error-terminal-workspace-stopped = The agent workspace is not running. Finish provisioning (or restart the desktop app), then retry.
error-time-off-not-found = Time-off request not found.
error-value-required = A value is required for this service.
error-collab-comment-denied = 查看者不能对此资源发表评论。
error-collab-link-limit = 此资源的共享链接已达上限。

# Goals × AutoTask conversational authoring (#3228)
error-goals-automation-draft-not-approved = 此草稿在您审阅后已更改。请查看当前代码并重新批准。
error-goals-automation-repo-required = 此机器人没有源代码仓库，因此无法保存自动化。请先将机器人连接到仓库。
error-goals-automation-write-failed = 无法将自动化保存到机器人的仓库。请重试。
error-goals-automation-kr-not-found = 未找到此自动化对应的关键结果。
error-goals-automation-kr-unavailable = 现在无法读取关键结果。请重试。
error-goals-automation-invalid = 无法根据此目标和关键结果创建自动化。
error-goals-automation-objective-not-found = 未找到目标。
error-goals-automation-forbidden = 只有此关键结果的所有者或管理员才能将其自动化。

# #3370/#3371 share notifications
error-collab-unknown-recipient = 此工作空间中不存在该电子邮件的账号。
error-collab-recipient-outside-workspace = 该账号属于其他工作空间。

# --- #3427 attendant flow errors ---
error-attendance-not-queued = 此会话未在等待客服。
error-attendance-already-claimed = 其他客服已领取此会话。
error-attendance-queue-empty = 队列中没有等待中的会话。
error-attendance-unavailable = 客服队列当前不可用。请重试。
error-attendance-join-required = 请先作为客服加入，再领取此会话。
error-attendance-not-owner = 此会话属于其他客服。
error-attendance-agent-not-found = 该客服尚未加入控制台。
attendance-response-accepted = 回复已接受，等待发送。
error-attendance-save-failed = 无法保存回复。请重试。
error-attendance-delivery-failed = 回复已保存，但无法发送给客户。请重试发送。
error-attendance-delivery-unavailable = 此会话目前无法接收回复。请重试。
error-attendance-message-id-invalid = 回复引用无效。

error-service-name-required = 服务名称为必填项。
error-service-invalid-type = 请选择小时费率、固定价格或定期服务。
error-service-conflicting-rates = 仅发送所选服务类型的费率。
error-service-invalid-rate = 请输入大于或等于零的有效费率。
error-service-invalid-hours = 请输入大于或等于零的有效小时数，且最大值不得小于最小值。
error-service-invalid-billing-cycle = 请选择每月、每季度或每年。
error-service-invalid-trial-days = 请输入大于或等于零的整数试用天数。

# Chat model, attachment, Drive listing and workspace errors (chat/Drive UAT #2996)
error-model-unreachable = 无法连接语言模型。请检查连接并重试。
error-model-auth = 语言模型拒绝了凭据。请在设置中检查密钥。
error-model-rate-limited = 语言模型当前正在限制请求。请稍候再试。
error-model-error = 语言模型返回了错误。请重试。
error-model-timeout = 语言模型响应时间过长。请重试。
error-model-context = 对话长度超过模型一次可读取的范围。请开始新对话或缩短消息。
workspace-step-starting-vm = 正在启动虚拟机
workspace-step-starting-vm-detail = 首次启动可能需要几分钟。
error-workspace-start-timeout = 虚拟机未能及时启动。它会在后台继续启动；请几分钟后重试。
error-workspace-start-failed = 无法启动虚拟机。请重试；如果持续失败，请在设置中检查虚拟机。
error-workspace-service-restarting = 正在重启虚拟机服务…
error-workspace-service-failed = 虚拟机服务未响应。请重启计算机或 WSL。
error-attachment-storage-full = 此计算机磁盘已满：文件未保存。请释放空间后重新附加。
error-attachment-not-stored = 无法将该文件保存到 Drive。
error-attachment-too-large = 文件超过 50 MB 限制。
error-attachment-not-read = 无法存储或读取该文件。
error-memory-not-updated = 无法更新您保存的记忆。请重试。
memory-forgot-none = 您的记忆中没有匹配的内容，因此未移除任何内容。
memory-forgot-one = 完成：已从您的记忆中移除 1 项。
memory-forgot-many = 完成：已从您的记忆中移除 { $count } 项。
error-command-failed = 我无法完成该操作。请重试，或换一种说法询问。
error-tool-invalid-name = 无效的工具名称：{ $name }
error-tool-not-available = 工具“{ $name }”在此不可用。
chat-drive-unavailable = 此工作区无法使用 Drive。
chat-drive-list-failed = 无法列出您 Drive 中的文件。
chat-drive-list-empty = 在您的 Drive 中未找到文件。
chat-drive-list-empty-query = 在您的 Drive 中未找到与“{ $query }”匹配的文件。
chat-drive-list-heading = 您 Drive 中的文件（最新在前，最多 { $limit } 个）：
chat-drive-list-heading-query = 您 Drive 中与“{ $query }”匹配的文件（最新在前，最多 { $limit } 个）：
chat-drive-open = 在 Drive 中打开

# =============================================================================
# General Bots — zh-CN — Settings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Settings
# -----------------------------------------------------------------------------
settings-title = 设置
settings-general = 一般
settings-account = 账户
settings-notifications = 通知
settings-privacy = 隐私
settings-security = 安全设置

# -----------------------------------------------------------------------------
# Settings navigation of the assistant shell (#3293)
# -----------------------------------------------------------------------------
settings-persona = 角色设定
settings-back-to-chat = 返回对话
settings-sign-out = 退出登录
settings-language = 语言
settings-theme = 主题
settings-theme-light = 光
settings-theme-dark = 黑暗
settings-theme-system = 系统
settings-save = 保存更改
settings-saved = 设置保存成功
settings-create-api-key = 创建 API 密钥
settings-api-key-name = 按键名称
settings-api-key-scopes = 范围（以逗号分隔）
settings-api-key-scopes-hint = 对于默认的“用户”范围，将其留空。
settings-api-key-expiry = 到期时间（天）
settings-api-key-expiry-hint = 留空则不会过期。
settings-add-webhook = 添加网络钩子
settings-webhook-url = 网络钩子 URL
settings-webhook-events = 事件（以逗号分隔）
settings-webhook-events-hint = 留空以接收所有事件。
settings-timezone = 时区
settings-date-format = 日期格式
settings-time-format = 时间格式

# -----------------------------------------------------------------------------
# Settings - Language & Localization
# -----------------------------------------------------------------------------
settings-language-desc = 选择您的首选语言
settings-display-language = 显示语言
settings-language-affects = 影响应用程序中的所有文本
settings-date-format-desc = 日期如何显示
settings-time-format-desc = 12 小时制或 24 小时制
settings-language-changed = 语言更改成功
settings-reload-required = 需要重新加载页面才能应用更改

# Settings - Profile
settings-profile-desc = 管理您的个人信息和偏好
settings-profile-photo = 个人资料照片
settings-profile-photo-desc = 其他用户可以看到您的个人资料照片
settings-upload-photo = 上传照片
settings-remove-photo = 删除
settings-basic-info = 基本信息
settings-display-name = 显示名称
settings-username = 用户名
settings-email-address = 电子邮件地址
settings-bio = 简介
settings-bio-placeholder = 告诉我们你自己...
settings-contact-info = 联系方式
settings-phone-number = 电话号码
settings-location = 地点
settings-website = 网站

# Settings - Security
settings-security-desc = 通过增强的安全性保护您的帐户
settings-change-password = 更改密码
settings-change-password-desc = 定期更新您的密码以提高安全性
settings-current-password = 当前密码
settings-new-password = 新密码
settings-confirm-password = 确认新密码
settings-update-password = 更新密码
settings-2fa = 双因素身份验证
settings-2fa-desc = 为您的帐户添加额外的安全层
settings-authenticator-app = 验证器应用程序
settings-authenticator-desc = 使用验证器应用程序获取 2FA 代码
settings-enable-2fa = 启用 2FA
settings-disable-2fa = 禁用 2FA
settings-active-sessions = 活跃会话
settings-active-sessions-desc = 管理您的活动登录会话
settings-this-device = 这个装置
settings-terminate-session = 终止
settings-terminate-all = 终止所有其他会话

# Settings - Appearance
settings-appearance = 外观
settings-appearance-desc = 自定义应用程序的外观
settings-theme-selection = 主题
settings-theme-selection-desc = 选择您喜欢的颜色主题
settings-theme-blue = 蓝色
settings-theme-purple = 紫色
settings-theme-green = 绿色
settings-theme-orange = 橙色
settings-layout-preferences = 布局首选项
settings-compact-mode = 紧凑模式
settings-compact-mode-desc = 减少间距以显示更多内容
settings-show-sidebar = 显示侧边栏
settings-show-sidebar-desc = 始终显示导航侧边栏
settings-animations = 动画
settings-animations-desc = 启用 UI 动画和过渡

# Settings - Notifications
settings-notifications-title = 通知
settings-notifications-desc = 控制您接收通知的方式
settings-email-notifications = 电子邮件通知
settings-direct-messages = 直接消息
settings-direct-messages-desc = 接收新私信的电子邮件
settings-mentions = 提及
settings-mentions-desc = 当有人提及您时收到电子邮件
settings-weekly-digest = 每周文摘
settings-weekly-digest-desc = 获取每周活动摘要
settings-marketing = 营销
settings-marketing-desc = 接收新闻和产品更新
settings-push-notifications = 推送通知
settings-enable-push = 启用推送通知
settings-enable-push-desc = 接收浏览器推送通知
settings-notification-sound = 声音
settings-notification-sound-desc = 播放通知声音
settings-in-app-notifications = 应用内通知

# Settings - Storage
settings-storage = 存储
settings-storage-desc = 管理您的存储使用情况
settings-storage-usage = 存储使用情况
settings-storage-used = 已使用 { $total } 中的{ $used }
settings-storage-upgrade = 升级存储

# Settings - Privacy
settings-privacy-title = 隐私
settings-privacy-desc = 控制您的隐私设置
settings-data-collection = 数据收集
settings-analytics = 分析
settings-analytics-desc = 通过发送匿名使用数据帮助我们改进
settings-crash-reports = 崩溃报告
settings-crash-reports-desc = 自动发送崩溃报告
settings-download-data = 下载您的数据
settings-download-data-desc = 获取所有数据的副本
settings-delete-account = 删除帐户
settings-delete-account-desc = 永久删除您的帐户和所有数据
settings-delete-account-warning = 此操作无法撤消

# Settings - Billing
settings-billing = 计费
settings-billing-desc = 管理您的订阅和付款方式
settings-current-plan = 当前计划
settings-free-plan = 免费计划
settings-pro-plan = 专业计划
settings-enterprise-plan = 企业计划
settings-upgrade-plan = 升级计划
settings-payment-methods = 付款方式
settings-add-payment = 添加付款方式
settings-billing-history = 账单历史记录

# -----------------------------------------------------------------------------
# OAuth Account Linking (Settings)
# -----------------------------------------------------------------------------
oauth-connected-accounts = 关联账户
oauth-connect = 连接
oauth-unlink = 取消链接
oauth-not-connected = 未连接
oauth-linked = 链接
oauth-no-accounts = 尚未关联任何帐户。
oauth-loading = 正在加载关联帐户...

## Payment cards (Stripe SetupIntent)
cards-title = 支付与卡
cards-saved = 已保存的卡片
cards-hint = 卡由我们的支付提供商安全存储。卡号永远不会到达我们的服务器。
cards-add = 添加卡
cards-add-first = 添加您的第一张卡
cards-none = 尚未保存卡片
cards-empty-hint = 添加卡以启用自动计费和更快的结账速度。您将被重定向到我们的安全支付提供商以输入您的卡详细信息。
cards-default = 默认
cards-set-default = 设置默认值
cards-default-btn = 默认卡
cards-remove = 删除
cards-remove-confirm = 删除这张卡？
cards-expires = 过期
cards-load-error = 无法加载已保存的卡片。
cards-add-error = 无法添加卡
cards-default-error = 无法更新默认值
cards-remove-error = 无法移除卡
cards-default-updated = 默认卡已更新
cards-removed = 卡已移除

# Settings → Model (#2568)
mdl-title = 模型
mdl-subtitle = 助手思考的位置。选择在本机运行的模型、您的服务商端点、免费托管模型或订阅代理。
mdl-current = 当前模型
mdl-where = 助手思考的位置
mdl-local = 本机
mdl-own = 组织服务器或服务商密钥
mdl-free = 免费托管模型
mdl-active = 使用中
mdl-endpoint = 端点 URL
mdl-model = 模型
mdl-key = API 密钥
mdl-key-stored = 密钥已保存
mdl-test = 测试
mdl-save = 保存
mdl-test-ok = 可访问，延迟 %ms ms
mdl-test-fail = 失败：%e
mdl-testing = 测试中…
mdl-saving = 保存中…
mdl-saved = 已保存。从下一条消息开始生效。
mdl-swapped = 就绪。新模型已生效。
mdl-restart = 已保存。重启应用后使用新模型。
mdl-admin-only = 只有管理员可以更改模型。
mdl-loading = 加载中…
mdl-local-active = 活动的本地模型：%m
mdl-local-hint = 请在 On-device AI 页面选择一个模型，即可在此使用。
mdl-local-open = 打开 On-device AI
mdl-free-note = 您编写和附加的所有内容都会发送到 %h。
mdl-inconsistent = 模型配置不一致。
mdl-restore-free = 恢复免费模型
mdl-confirm-external = 您编写和附加的内容将发送到本机之外的 %h。继续吗？
mdl-scope-machine = 本机
mdl-scope-network = 组织服务器（%h）
mdl-scope-external = 外部主机（%h）
mdl-unavailable = 此服务器未提供模型 API。
mdl-acp = 订阅代理
mdl-acp-hint = 代理与系统其余部分分开运行，位于本机的隔离虚拟机中。您的订阅通过它回答，并在聊天引擎菜单中选择它。
mdl-acp-none = 尚未连接任何订阅账户。
mdl-acp-connect = 连接账户
mdl-acp-use = 在聊天中使用
mdl-acp-used = 聊天现在使用 %a。

mdl-acp-scope = 在聊天中使用，位于本机的隔离空间中。
mdl-acp-retry = 重试
mdl-acp-store-fail = 此浏览器不允许页面保存聊天引擎的选择。
mdl-local-failed = 本地模型 %m 启动失败。%e
mdl-fail-too-old = 推理引擎比此模型旧。请在 On-device AI 页面更新本地引擎后重试。
mdl-fail-memory = 此模型没有足够的可用内存。请在 On-device AI 页面选择更小的模型。
mdl-fail-integrity = 安装后引擎文件发生了变化。请在 On-device AI 页面重新安装本地引擎。
mdl-fail-generic = 无法启动模型。
mdl-local-retry = 重试本地
mdl-local-retrying = 正在重新启动本地模型…
mdl-local-retry-ok = 本地模型已重新运行。
mdl-local-use-free = 使用免费模型
# Settings → Model: sampling, response cache and the engine values (#3236)
mdl-cache-title = 响应缓存
mdl-cache-subtitle = 复用同一问题的回答，而不是为它支付两次。
mdl-cache-enabled = 缓存回答
mdl-cache-semantic = 识别相似问题，而不仅是完全相同的文本
mdl-cache-semantic-note = 需要本机安装嵌入引擎。
mdl-cache-threshold = 相似度阈值
mdl-cache-threshold-hint = 与已缓存问题至少这样相似的问题会复用其回答。默认：%v。
mdl-cache-ttl = 保留回答（秒）
mdl-cache-save = 保存缓存
mdl-cache-saved = 缓存已保存。从下一条消息起生效。
mdl-cache-invalid-threshold = 阈值必须大于 0 且不超过 1。
mdl-cache-invalid-ttl = 保留时间必须在 %min 到 %max 秒之间。
mdl-temp-title = 生成
mdl-temp-label = 温度
mdl-temp-hint = 0 使回答更贴近来源，2 使回答更多样（默认 %v）。在流水线读取此值之前，聊天请求仍发送提供商默认值。
mdl-temp-invalid = 温度必须在 0 到 2 之间。
mdl-temp-save = 保存生成设置
mdl-temp-saved = 生成设置已保存。
mdl-derived-title = 高级：由引擎决定的值
mdl-derived-subtitle = 这些值来自已安装的引擎和本机，而不是某项设置。它们用于诊断本地模型，无法在此编辑。
mdl-derived-source-engine = 已安装引擎
mdl-derived-source-host = 本机
mdl-derived-source-model = 模型文件
mdl-derived-source-limits = 运行上限
mdl-derived-source-stack = 安装布局
mdl-tuning-loading = 加载中…
mdl-tuning-unavailable = 此服务器未提供模型设置 API。
# Settings → Model — provider picker and per-key models (#2568)
mdl-prov-intro = 选择提供商。地址会自动填入；您只需选择模型并粘贴密钥。
mdl-prov-search = 搜索提供商
mdl-prov-connect = 连接
mdl-prov-none = 没有该名称的提供商。
mdl-prov-org-title = 您的组织服务器
mdl-prov-org-desc = 任何与 OpenAI API 兼容的服务器（vLLM、Ollama、LM Studio、Azure…）
mdl-prov-add = 添加
mdl-prov-back = 所有提供商
mdl-prov-address = 地址
mdl-prov-auto = 自动
mdl-prov-url-ph = https://server.example/v1/chat/completions
mdl-prov-model-list = 模型列表
mdl-prov-other = 其他模型…
mdl-prov-other-ph = 准确的模型名称
mdl-prov-get-key = 获取密钥
mdl-prov-key-ph = 在此粘贴密钥
mdl-prov-key-opt = 如果服务器不需要密钥，请留空。
mdl-prov-key-again = 已存储密钥。请重新粘贴密钥以保存。
mdl-prov-sent = 您编写和附加的内容将发送到 %h（此计算机之外）。
mdl-prov-said = 提供商返回：
mdl-prov-test = 测试连接
mdl-prov-use = 使用此提供商
mdl-prov-url-needed = 请输入服务器地址。
mdl-prov-model-needed = 请选择模型。
mdl-prov-key-needed = 请粘贴 API 密钥。
mdl-err-key-refused = 密钥被拒绝
mdl-err-provider-refused = 提供商拒绝了请求：请检查密钥和模型
mdl-err-not-found = 找不到模型或地址
mdl-err-limit = 已达到使用限额
mdl-err-no-answer = 服务器未响应
mdl-err-timeout = 服务器响应超时
mdl-prov-desc-openai = 模型 GPT
mdl-prov-desc-xai = 模型 Grok
mdl-prov-desc-kimi = 模型 Kimi
mdl-prov-desc-zhipu = 模型 GLM
mdl-prov-desc-hunyuan = 模型 Hunyuan
mdl-prov-desc-minimax = 模型 MiniMax
mdl-prov-desc-anthropic = Claude Opus、Sonnet 和 Haiku
mdl-prov-desc-gemini = 通过 Google AI Studio 使用 Gemini
mdl-prov-desc-meta = 通过 Meta API 使用 Llama
mdl-prov-desc-mistral = Mistral Large 和 Small（欧洲）
mdl-prov-desc-deepseek = DeepSeek Chat 和 Reasoner
mdl-prov-desc-qwen = 通过 Model Studio 使用 Qwen
mdl-prov-desc-openrouter = 一个密钥即可使用数百个模型
mdl-prov-desc-groq = 响应极快的开放模型
mdl-km-title = 此密钥的模型
mdl-km-fetch = 获取模型
mdl-km-hint = 获取此密钥可用的模型，并开启要在聊天菜单中显示的模型。
mdl-km-unavailable = 此服务器不支持模型发现功能。
mdl-km-no-match = 没有该名称的模型。
mdl-km-filter = 筛选模型
mdl-km-count = %t 个中已开启 %n 个
mdl-km-save = 保存模型
mdl-km-fetch-fail = 无法获取模型（%e）。
mdl-km-empty = 提供商未返回任何模型。
mdl-km-fetching = 正在获取模型…
mdl-km-saving = 正在保存…
mdl-km-saved = 模型已保存。已开启的模型将显示在聊天菜单中。
mdl-km-save-fail = 无法保存（%e）。
mdl-km-stored = 密钥字段为空时，搜索将使用已存储的密钥。

# Settings → Instructions, Shortcuts, Text size (#2568)
instr-title = 自定义指令
instr-subtitle = 告诉助手关于您的信息以及您希望的回复方式。
instr-enabled = 启用自定义指令
instr-enabled-desc = 关闭后，助手将在没有这些指令的情况下回复。
instr-about = 助手应该了解您的哪些信息？
instr-about-placeholder = 角色、语言、背景、偏好…
instr-response = 助手应该如何回复？
instr-response-placeholder = 语气、详细程度、格式…
instr-save = 保存
instr-saving = 保存中…
instr-saved = 已保存。
instr-save-failed = 无法保存：%e
instr-loading = 加载中…
instr-load-failed = 无法加载：%e
instr-unavailable = 此服务器未提供自定义指令。

# Settings → Persona identity + memory master switch (#3261)
# Same payload as the assistant shell: name, icon, photo, about, response, enabled.
persona-title = 助手身份
persona-subtitle = 助手在每个新对话的会话标题中显示的名称和头像。
persona-name = 助手名称
persona-name-placeholder = 例如：部门助手
persona-icon-label = 图标或照片
persona-icon-robot = 机器人
persona-icon-spark = 闪光
persona-icon-building = 公共建筑
persona-icon-book = 书本
persona-icon-shield = 盾牌
persona-icon-feather = 羽毛
persona-icon-leaf = 叶子
persona-icon-compass = 指南针
persona-photo-hint = PNG、JPEG 或 WebP 图片，最大 10 MB。照片会被裁剪为正方形并保存在您的资料中。
persona-photo-upload = 上传照片
persona-photo-change = 更换照片
persona-photo-invalid = 请选择最大 10 MB 的 PNG、JPEG 或 WebP 图片。
persona-styles = 从风格开始
persona-style-professional = 专业
persona-style-friendly = 亲切
persona-style-direct = 直接
persona-style-teaching = 讲解
persona-style-technical = 技术
persona-style-professional-text = 请用正式、客观的中文回答，必要时使用要点列表。使用文档时请注明来源。
persona-style-friendly-text = 请以亲切、积极的口吻交流，保持对话感，同时不失实用性。
persona-style-direct-text = 直接回答要点。简短、不绕弯，也不要重复问题。
persona-style-teaching-text = 请一步步解释，使用简单的例子，就像在教一位刚接触该主题的人。
persona-style-technical-text = 请准确使用技术术语，当回答依赖计算或规范时说明推理过程。
memory-master-title = 使用记忆
memory-master-desc = 关闭后，助手既不读取也不保存记忆。
memory-master-off-note = 记忆已关闭：新对话不会带上已记住的事实，也不会保存新内容。没有删除任何内容——下方的事实仍然保留，重新开启记忆后会恢复使用。
memory-master-saving = 保存中…
memory-master-saved-on = 记忆已开启：助手会重新读取并保存记忆。
memory-master-saved-off = 记忆已关闭：不会读取或保存任何内容，已保存的事实仍然保留。
memory-master-failed = 无法更改记忆设置，请重试。
memory-syncing = 同步中…
memory-synced = 已同步
memory-sync-signed-out = 未登录
memory-empty = 还没有记住任何内容。助手会在对话中补充事实；可在上方搜索或筛选。
memory-edit = 编辑
memory-forget = 忘记
memory-edit-value-aria = 编辑记忆内容
memory-scope-aria = 记忆范围
memory-clear-confirm = 要在服务器和此浏览器中忘记所有已记住的事实吗？
sc-subtitle = 在套件任意位置按 Shift + ? 可打开此列表。
sc-group-general = 通用
sc-group-drive = 云端硬盘
sc-note = 在输入框中输入时快捷键会被忽略，因此不会打断消息或表单。
ts-title = 文字大小
ts-desc = 选择整个套件的文字大小
ts-small = 小
ts-default = 默认
ts-large = 大
ts-xlarge = 特大
# Settings → Appearance: chat background pattern
chatbg-title = 聊天背景
chatbg-desc = 选择对话背后的图案
chatbg-none = 无
chatbg-image = 纸张
chatbg-dots = 圆点
chatbg-microdots = 微点
chatbg-grid = 网格
chatbg-blueprint = 蓝图
chatbg-weave = 织纹
chatbg-mosaic = 马赛克

# semantic i18n key (#2542)
settings-network-participation-desc = 控制此安装是否参与对等网络

# semantic i18n key (#2542)
settings-p2p-network = P2P 网络

# semantic i18n key (#2542)
settings-network-mode-label = 网络模式

# semantic i18n key (#2542)
settings-network-mode-p2p = P2P（推荐）
settings-network-p2p-description = 离线模式会将所有连接保持在 <code>127.0.0.1</code>，共享链接仅在本地网络中可用。<br />P2P 将启用未来功能，例如免费共享链接中继和对等节点发现。在您明确共享内容之前，不会有任何数据离开此设备。
settings-network-p2p-restart-hint = 此首选项会保存在本地，并在应用重启后生效。中继端点是固定的 (<code id="network-relay-host">peer.generalbots.org</code>)；对等节点和主站点解析始终使用它，因此无需手动配置。

# semantic i18n key (#2542)
settings-role-viewer = 查看者

# semantic i18n key (#2542)
settings-register-dns-hostname = 注册 DNS 主机名

# semantic i18n key (#2542)
settings-dns-aaaa-ipv6 = AAAA (IPv6)

# semantic i18n key (#2542)
settings-dns-cname = CNAME

# semantic i18n key (#2542)
settings-create-token = 创建令牌

# semantic i18n key (#2542)
settings-system-preview-desc = 此部署的预览模式和版本信息

# semantic i18n key (#2542)
settings-system-preview-surface-desc = 控制显示多少界面，而不是安装了什么。

# semantic i18n key (#2542)
settings-system-preview-toggle-desc = 显示预览中的应用和完整设置树。关闭时仅保留此版本的基本设置。

# semantic i18n key (#2542)
settings-component-versions = 组件版本

# semantic i18n key (#2542)
settings-component-versions-desc = 此安装的 BotServer、BotUI 和服务版本

# semantic i18n key (#2542)
settings-open-versions = 打开版本

# semantic i18n key (#2542)
settings-on-device-ai = 设备端 AI

# semantic i18n key (#2542)
settings-operating-system = 操作系统

# semantic i18n key (#2542)
settings-ledger = 账本

# semantic i18n key (#2542)
settings-updates = 更新

# semantic i18n key (#2542)
settings-this-workspace = 此工作区

# semantic i18n key (#2542)
settings-loading-identity = 正在加载身份…

# semantic i18n key (#2542)
settings-plan-placeholder = 套餐：—

# semantic i18n key (#2542)
settings-preview-placeholder = 预览：—

# semantic i18n key (#2542)
settings-oda-subtitle = 在这台计算机上运行的模型。下载适合硬件的模型并激活，本地引擎会立即加载它。此处不使用 API 密钥。

# semantic i18n key (#2542)
settings-oda-detecting-hardware = 正在检测硬件…

# semantic i18n key (#2542)
settings-oda-recommended-for-machine = 推荐用于此设备

# semantic i18n key (#2542)
settings-oda-activate = 激活

# semantic i18n key (#2542)
settings-oda-models = 模型

# semantic i18n key (#2542)
settings-oda-model = 模型

# semantic i18n key (#2542)
settings-oda-params = 参数

# semantic i18n key (#2542)
settings-oda-quant = 量化

# semantic i18n key (#2542)
settings-oda-min-vram = 最小显存

# semantic i18n key (#2542)
settings-oda-loading-models = 正在加载模型…

# semantic i18n key (#2542)
settings-date-format-mm-dd-yyyy-us = MM/DD/YYYY（美国）

# semantic i18n key (#2542)
settings-date-format-dd-mm-yyyy-eu-br = DD/MM/YYYY（欧盟/巴西）

# semantic i18n key (#2542)
settings-date-format-yyyy-mm-dd-iso = YYYY-MM-DD（ISO）

# semantic i18n key (#2542)
settings-timezone-america-new-york = 纽约（GMT-5）

# semantic i18n key (#2542)
settings-timezone-america-los-angeles = 洛杉矶（GMT-8）

# semantic i18n key (#2542)
settings-timezone-europe-london = 伦敦（GMT+0）

# semantic i18n key (#2542)
settings-timezone-europe-paris = 巴黎（GMT+1）

# semantic i18n key (#2542)
settings-timezone-asia-tokyo = 东京（GMT+9）

# semantic i18n key (#2542)
settings-desktop-wallpaper = 桌面壁纸

# semantic i18n key (#2542)
settings-desktop-wallpaper-desc = 选择在桌面上显示的背景

# semantic i18n key (#2542)
settings-organizations-bots = 组织和机器人

# semantic i18n key (#2542)
settings-organizations-bots-desc = 管理您的组织和机器人层级

# semantic i18n key (#2542)
settings-current-organization = 当前组织

# semantic i18n key (#2542)
settings-current-organization-desc = 选择要管理的组织

# semantic i18n key (#2542)
settings-loading-organizations = 正在加载组织...

# semantic i18n key (#2542)
settings-bot-tree = 机器人树

# semantic i18n key (#2542)
settings-bot-tree-desc = 属于所选组织的机器人

# semantic i18n key (#2542)
settings-loading-bots = 正在加载机器人...

# semantic i18n key (#2542)
settings-storage-sync-desc = 管理您的存储和同步设置

# semantic i18n key (#2542)
settings-knowledge = 知识

# semantic i18n key (#2542)
settings-drive-files-as-context = 将所有云端硬盘文件用作知识上下文

# semantic i18n key (#2542)
settings-drive-files-as-context-desc = 启用后（默认），您最近的云端硬盘文件名会随每次聊天发送，以便助手将其用作上下文。关闭后可将云端硬盘排除在提示之外。

# semantic i18n key (#2542)
settings-loading-storage-information = 正在加载存储信息...

# semantic i18n key (#2542)
settings-connected-cloud-storage = 已连接的云存储

# semantic i18n key (#2542)
settings-loading-storage-connections = 正在加载存储连接...

# semantic i18n key (#2542)
settings-os-subtitle = 此 shell 安装的底层主机设置和工具

# semantic i18n key (#2542)
settings-os-host-identity-desc = 主机标识、内核和时区

# semantic i18n key (#2542)
settings-os-kernel = 内核

# semantic i18n key (#2542)
settings-os-architecture = 架构

# semantic i18n key (#2542)
settings-os-host-readonly-hint = 此阶段主机名和时区为只读。请使用终端应用或自助终端镜像中的主机工具进行更改。

# semantic i18n key (#2542)
settings-os-services-desc = 启动、停止和重启主机服务

# semantic i18n key (#2542)
settings-os-load-services-hint = 打开面板以加载服务。

# semantic i18n key (#2542)
settings-os-disk-usage-desc = 已挂载文件系统的磁盘使用情况

# semantic i18n key (#2542)
settings-os-load-storage-hint = 打开面板以加载存储。

# semantic i18n key (#2542)
settings-os-log-files = 日志文件

# semantic i18n key (#2542)
settings-os-log-files-desc = 此安装写入的文件及其位置和大小

# semantic i18n key (#2542)
settings-os-load-log-files-hint = 打开面板以加载日志文件。

# semantic i18n key (#2542)
settings-os-tail-log-desc = 查看服务日志的最后 200 行

# semantic i18n key (#2542)
settings-os-reload = 重新加载

# semantic i18n key (#2542)
settings-os-restart-service-title = 重启服务

# semantic i18n key (#2542)
settings-os-the-service = 该服务

# semantic i18n key (#2542)
settings-os-service-name = 服务名称

# semantic i18n key (#2542)
settings-os-restart-action = 重启

# semantic i18n key (#2542)
settings-os-restart-confirm-message = 重启<strong id="os-restart-service-name" data-i18n="settings-os-the-service">该服务</strong>？请输入服务名称以确认；重启操作将写入审计日志。

# semantic i18n key (#2542)
settings-profile-directory-managed = 由 Zitadel 目录管理

# semantic i18n key (#2542)
settings-profile-open-directory-profile = 打开目录配置文件

# semantic i18n key (#2542)
settings-profile-public-title = 公开个人资料

# semantic i18n key (#2542)
settings-profile-public-desc = 您在 General Bots 主页上的显示方式

# semantic i18n key (#2542)
settings-profile-public-display-name = 公开显示名称

# semantic i18n key (#2542)
settings-profile-public-url-label = 您的个人资料 URL 将是

# semantic i18n key (#2542)
settings-profile-coming-soon = 即将推出

# semantic i18n key (#2542)
settings-profile-public-bio = 公开简介

# semantic i18n key (#2542)
settings-profile-public-url-placeholder = your-name.generalbots.org

# semantic i18n key (#2542)
settings-profile-language-region = 语言和区域

# semantic i18n key (#2542)
settings-profile-public-url-hint-html = General Bots 主站中继发布后（#1867），页面将在 <strong><span id="public-profile-url-hint" data-i18n="settings-profile-public-url-placeholder">your-name.generalbots.org</span></strong> 上线。

# semantic i18n key (#2542)
settings-security-directory-note = 身份、会话和双重验证位于 Zitadel 目录中

# semantic i18n key (#2542)
settings-security-open-directory-security = 打开目录安全设置

# semantic i18n key (#2542)
settings-security-connected-devices = 已连接设备

# semantic i18n key (#2542)
settings-security-connected-devices-desc = 曾访问您帐户的设备

# semantic i18n key (#2542)
settings-security-local-data = 本地数据

# semantic i18n key (#2542)
settings-security-local-data-desc = 此安装会将所有内容保留在此设备上。

# semantic i18n key (#2542)
settings-security-export-local-data = 导出本地数据

# semantic i18n key (#2542)
settings-security-export-local-data-desc = 下载存储在此设备上的数据

# semantic i18n key (#2542)
settings-security-clear-local-cache = 清除本地缓存

# semantic i18n key (#2542)
settings-security-clear-local-cache-desc = 移除此浏览器配置文件中存储的缓存设置和草稿

# semantic i18n key (#2542)
settings-security-clear-cache-action = 清除缓存

# semantic i18n key (#2542)
settings-shared-links-subtitle = 选择公共文件链接如何送达给收件人

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-title = 目前只能访问此计算机。

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-body-html = 复制的回环链接（<code>127.0.0.1</code>）会在收件人自己的计算机上打开，而不是在您的计算机上。在此计算机外共享链接之前，请使用局域网地址、设置域名或等待免费的 General Bots 地址。

# semantic i18n key (#2542)
settings-shared-links-lan-title = 此网络

# semantic i18n key (#2542)
settings-shared-links-lan-desc = 您的 Wi-Fi 或有线网络上的任何人

# semantic i18n key (#2542)
settings-shared-links-on-this-computer = 在此计算机上

# semantic i18n key (#2542)
settings-shared-links-on-this-network = 在此网络上

# semantic i18n key (#2542)
settings-shared-links-lan-detail = 适用于同一网络上的任何人。数据不会离开此计算机。

# semantic i18n key (#2542)
settings-shared-links-lan-config-title = 配置

# semantic i18n key (#2542)
settings-shared-links-lan-config-body-html = 此层级默认启用：本地服务器在所有接口上侦听。请从同一网络上的其他设备打开网络地址。如果设备间流量被阻止，请在此计算机上允许入站 TCP 端口 <code id="shared-links-port">8080</code>。

# semantic i18n key (#2542)
settings-shared-links-lan-config-local-html = 如果 <code>.local</code> 名称无法解析，请改用此计算机的 IPv4 地址（例如 <code>http://192.168.1.20:8080</code>）。

# semantic i18n key (#2542)
settings-shared-links-domain-title = 我自己的域名

# semantic i18n key (#2542)
settings-shared-links-domain-desc = 您控制的、可从互联网访问的名称

# semantic i18n key (#2542)
settings-shared-links-public-link = 公开链接

# semantic i18n key (#2542)
settings-shared-links-domain-not-configured = 未配置 — 新链接将回退到上面的本地地址。

# semantic i18n key (#2542)
settings-shared-links-domain-config-title = 如何配置

# semantic i18n key (#2542)
settings-shared-links-domain-config-dns-html = 将 DNS 记录（例如 <code>files.example.com</code>）指向此计算机的公共地址。

# semantic i18n key (#2542)
settings-shared-links-domain-config-url-html = 为此安装设置公共基础 URL：<pre><code>PUBLIC_BASE_URL=https://files.example.com</code></pre> 或在产品文件中设置：<pre><code>public_base_url=https://files.example.com</code></pre>

# semantic i18n key (#2542)
settings-shared-links-domain-config-restart = 重启桌面应用，以便新共享链接使用该域名生成；现有链接将保留其令牌。

# semantic i18n key (#2542)
settings-shared-links-domain-config-hint = 注册商令牌保留在本地保管库中，绝不会写入日志。自动 DNS 刷新和 TLS 证书是此问题中跟踪的域名提供商工作的一部分；在该功能发布之前，请在注册商处保持记录更新。

# semantic i18n key (#2542)
settings-shared-links-free-title = 免费的 General Bots 地址

# semantic i18n key (#2542)
settings-shared-links-free-desc = 由 General Bots 提供的名称，无需域名

# semantic i18n key (#2542)
settings-shared-links-free-unavailable-html = 尚不可用。桌面可离线工作，因此此层级需要免费的 DNS 区域和用于无法直接访问的计算机的中继。它随 #1864 中跟踪的 <code>botpublic</code> 工作一起以禁用状态提供。

# semantic i18n key (#2542)
settings-shared-links-free-what-title = 它将执行的操作

# semantic i18n key (#2542)
settings-shared-links-free-what-body-html = 免费帐户将保留一个名称，而不是您的文件。当无法直接访问某台计算机时，托管中继（<code id="shared-links-relay-host">peer.generalbots.org</code>）仅保留共享文件的加密副本，且该副本会过期。无需手动配置中继。

# semantic i18n key (#2542)
settings-shared-links-peer-title = 主对等开关

# semantic i18n key (#2542)
settings-shared-links-peer-desc-html = 停止此安装的所有 P2P 流量。离线模式会将每个连接保持在 <code>127.0.0.1</code> 上。

# semantic i18n key (#2542)
settings-shared-links-offline-default = 离线（默认）

# semantic i18n key (#2542)
settings-shared-links-p2p-opt-in = P2P（选择加入）

# semantic i18n key (#2542)
settings-shared-links-relay-hint-html = 中继端点是固定的（<code>peer.generalbots.org</code>）。更改此设置可能需要重启应用才能完全生效。

# semantic i18n key (#2542)
settings-shared-links-check-again = 再次检查

# semantic i18n key (#2542)
settings-admin-bots-loading = 正在加载机器人...

# semantic i18n key (#2542)
settings-admin-domain-configuration = 域名配置

# semantic i18n key (#2542)
settings-admin-audit-loading = 正在加载审核日志...

# semantic i18n key (#2542)
settings-updates-subtitle = 检查最新的 GitHub 版本并跳转到官方下载

# semantic i18n key (#2542)
settings-updates-desktop-title = 桌面更新

# semantic i18n key (#2542)
settings-updates-desktop-checks-html = 应用会检查 <code>github.com/generalbots/generalbots/releases/latest</code>。安装始终为可选操作。

# semantic i18n key (#2542)
settings-updates-check-startup = 启动时检查更新

# semantic i18n key (#2542)
settings-updates-check-startup-desc = 每天最多运行一次，并且仅显示通知。关闭此选项时，您仍然可以使用“立即检查”。

# semantic i18n key (#2542)
settings-updates-current-version = 当前版本

# semantic i18n key (#2542)
settings-updates-never = 从不

# semantic i18n key (#2542)
settings-updates-check-now = 立即检查

# semantic i18n key (#2542)
settings-updates-view-release-notes = 查看发行说明

# semantic i18n key (#2542)
settings-updates-not-checked-yet = 尚未检查。

# semantic i18n key (#2542)
settings-versions-subtitle = 组件版本和更新可用性

# semantic i18n key (#2542)
settings-versions-loading = 正在加载版本信息...

# semantic i18n key (#2542)
settings-ledger-description = 每个终端和浏览器操作，以及同意决定、结果和屏幕截图路径。

# semantic i18n key (#2542)
settings-ledger-actions-title = 操作记录

# semantic i18n key (#2542)
settings-ledger-tab-terminal = 终端

# semantic i18n key (#2542)
settings-ledger-tab-browser = 浏览器

# semantic i18n key (#2542)
settings-ledger-tab-budgets = 预算

# semantic i18n key (#2542)
settings-ledger-tab-ttft = TTFT

# semantic i18n key (#2542)
settings-integrations-subtitle = 连接外部服务并管理 API 访问

# semantic i18n key (#2542)
settings-open-integrations = 打开集成

# semantic i18n key (#2542)
settings-personal-access-tokens = 个人访问令牌

# semantic i18n key (#2542)
settings-personal-tokens-desc = 您为以自己身份调用 API 而创建的令牌（<code>gb_…</code>）。模型提供商密钥位于集成应用中。

# semantic i18n key (#2542)
settings-no-api-keys = 尚未创建 API 密钥

# semantic i18n key (#2542)
settings-webhooks-title = Webhook

# semantic i18n key (#2542)
settings-no-webhooks = 未配置 Webhook

# semantic i18n key (#2542)
settings-full-catalog = 完整目录

# semantic i18n key (#2542)
settings-loading-mcp-servers = 正在加载 MCP 服务器

# semantic i18n key (#2542)
settings-agent-skills = 代理技能

# semantic i18n key (#2542)
settings-import-skill = 导入技能

# semantic i18n key (#2542)
settings-loading-skills = 正在加载技能

# semantic i18n key (#2542)
settings-ai-accounts-subtitle = Claude Code 和 ChatGPT 套餐订阅按用户计费。凭据保留在您的代理 VM 或本地保管库中；此处仅存储状态和显示元数据。

# semantic i18n key (#2542)
settings-subscription-accounts = 订阅帐户

# semantic i18n key (#2542)
settings-ai-accounts-desc = 连接帐户，然后将其分配给 Vibe 代理类型

# semantic i18n key (#2542)
settings-loading-ai-accounts = 正在加载 AI 帐户…

# Per-agent model toggles and "use in chat" (#3260)
settings-ai-accounts-models-hint = 已连接的智能体会列出聊天菜单中显示的模型。
settings-ai-models-title = 聊天菜单中的模型
settings-ai-models-tip = 开启该智能体应在聊天菜单中显示的模型。
settings-ai-models-count = 已开启 { $on } / { $total }
settings-ai-models-agent-default = 智能体默认
settings-ai-models-default-chip = 默认
settings-ai-models-loading = 正在读取该智能体的模型…
settings-ai-models-empty = 该智能体未报告任何模型。
settings-ai-models-read-failed = 无法读取该智能体的模型:
settings-ai-models-saving = 正在保存…
settings-ai-models-saved = 已保存。
settings-ai-models-save-failed = 无法保存:
settings-ai-models-not-linked = 此智能体尚未关联账户。在上方连接后，其模型将显示在这里。
settings-ai-models-off-hint = 关闭的模型会从聊天菜单中消失；仍选中它的对话会被以“已关闭”为由拒绝，并指向此面板。
settings-ai-models-preview-title = 此智能体提供的模型
settings-ai-models-preview-tip = 连接上面的账号后，可选择这些模型中哪些出现在聊天菜单中。
settings-ai-models-preview-hint = 目前为只读：聊天菜单只列出已连接智能体的模型。连接上面的账号后即可从这里选择。
settings-ai-use-chat = 在聊天中使用
settings-ai-use-chat-done = 正在聊天中使用: 新对话将使用此智能体，且“智能体”开关会打开。
settings-ai-use-chat-failed = 无法设置聊天模型:
settings-ai-use-for-vibe = 用于 Vibe
settings-ai-status-linked = 已连接
settings-ai-status-connecting = 连接中…
settings-ai-status-expired = 已过期
settings-ai-status-error = 连接失败
settings-ai-status-off = 未连接
settings-ai-no-providers = 此版本中没有可用的 AI 账户提供商。
settings-ai-unavailable = AI 账户不可用:
settings-ai-none-connected = 尚未连接任何订阅账户。
settings-ai-connect-starting = 正在开始登录…
settings-ai-code-message = 代码: { $code } — 打开该 URL 并在浏览器中输入此代码。
settings-ai-pair-code = 配对码：{ $code } — 打开 General Bots 浏览器扩展 → Free AI Router 并输入。
settings-ai-code-placeholder = 粘贴授权码
settings-ai-submit-code = 提交代码
settings-ai-no-active-bot = 没有活动机器人；请先打开一个机器人。
settings-ai-vibe-assigned = { $provider } 已分配到 Vibe 槽位 { $agent } ({ $model })。
settings-ai-desc-claude = 在智能体的 VM 中运行 Claude Code CLI；凭据不会离开该 VM。
settings-ai-desc-chatgpt = 通过本地 OAuth 回环使用你的 ChatGPT 套餐；令牌存放在 Vault 中。
settings-ai-desc-codex = Codex CLI 订阅流程（正在设置）。
settings-ai-desc-antigravity = Antigravity 账户流程（正在设置）。
settings-ai-desc-free = 通过 General Bots 浏览器扩展使用免费 AI 提供商；凭据保留在浏览器中。
settings-ai-desc-generic = AI 账户订阅。
settings-ai-vibe-reasoning = 推理
settings-ai-vibe-agentic = 智能体
settings-ai-vibe-fast = 快速

# semantic i18n key (#2542)
settings-vibe-subtitle = 为每种 Vibe 代理类型分配 LLM 提供商。提供商在“集成 → 模型提供商 (BYOK)”或云商店中定义。

# semantic i18n key (#2542)
settings-agent-llm-providers = 代理 LLM 提供商

# semantic i18n key (#2542)
settings-agent-llm-providers-desc = 每种代理类型都会将其运行路由到此处分支所选的提供商

# semantic i18n key (#2542)
settings-loading-agent-providers = 正在加载代理提供商…

# semantic i18n key (#2542)
settings-privacy-subtitle = 管理您的数据和隐私设置

# semantic i18n key (#2542)
settings-privacy-preferences = 隐私偏好

# semantic i18n key (#2542)
settings-profile-visibility = 个人资料可见性

# semantic i18n key (#2542)
settings-profile-visibility-desc = 谁可以查看您的个人资料

# semantic i18n key (#2542)
settings-contacts-only = 仅限联系人

# semantic i18n key (#2542)
settings-online-status = 在线状态

# semantic i18n key (#2542)
settings-online-status-desc = 显示您的在线状态

# semantic i18n key (#2542)
settings-read-receipts = 已读回执

# semantic i18n key (#2542)
settings-read-receipts-desc = 让其他人知道您何时已读消息

# semantic i18n key (#2542)
settings-your-data = 您的数据

# semantic i18n key (#2542)
settings-export-data = 导出数据

# semantic i18n key (#2542)
settings-export-data-desc = 以可移植格式下载您的所有数据

# semantic i18n key (#2542)
settings-delete-account-title = 永久删除您的帐户及所有相关数据

# semantic i18n key (#2542)
settings-delete-my-account = 删除我的帐户

# semantic i18n key (#2542)
settings-memory-subtitle = 助手在多次对话中记住的关于您的信息

# semantic i18n key (#2542)
settings-remembered-facts = 已记住的事实

# semantic i18n key (#2542)
settings-memory-facts-desc = 这些事实会随每条消息发送，以使回答在对话之间保持一致。请移除您不希望助手再使用的任何内容。

# semantic i18n key (#2542)
settings-memory-all-scopes = 所有范围

# semantic i18n key (#2542)
settings-memory-global-all-bots = 全局（所有机器人）

# semantic i18n key (#2542)
settings-memory-bot-specific = 特定机器人

# semantic i18n key (#2542)
settings-default-scope = 默认

# semantic i18n key (#2542)
settings-manage-memories = 管理记忆

# semantic i18n key (#2542)
settings-manage-memories-desc = 记忆由助手创建。您可以在此处编辑或删除它们。

# semantic i18n key (#2542)
settings-no-plan-info = 此部署不管理套餐信息。

# semantic i18n key (#2542)
settings-manage-plan-on-cloud = 在云端管理套餐

# semantic i18n key (#2542)
settings-add-method = 添加方式

# semantic i18n key (#2542)
settings-no-payment-method = 没有已保存的付款方式。

# semantic i18n key (#2542)
settings-add-method-on-cloud = 在云端添加方式

# semantic i18n key (#2542)
settings-no-invoices = 此帐户没有发票。

# semantic i18n key (#2542)
settings-view-invoices-on-cloud = 在云端查看发票

# semantic i18n key (#2542)
settings-skills-placeholder =
    粘贴 SKILL.md 包：
    ---
    name: deploy-check
    description: 在发布前验证部署
    ---
    1. …
settings-memory-search-placeholder = 搜索记忆…
settings-notification-recipient-placeholder = you@example.com

# semantic i18n key (#2542)
settings-profile-placeholder-display-name = 张三
settings-profile-placeholder-username = zhangsan
settings-profile-placeholder-email = zhangsan@example.com
settings-profile-placeholder-public-display-name = 您的姓名
settings-profile-placeholder-public-bio = 在您的公开个人资料中显示的简短描述...
settings-profile-placeholder-phone = +86 138 0000 0000
settings-profile-placeholder-location = 城市，国家
settings-profile-placeholder-website = https://example.com

# semantic i18n key (#2542)
settings-placeholder-dns-hostname = mybot.example.com
settings-placeholder-dns-target = 192.168.1.1 或 target.domain.com
settings-placeholder-api-key-name = 生产密钥
settings-placeholder-api-key-scopes = user, admin
settings-placeholder-api-key-expiry = 90
settings-placeholder-webhook-url = https://example.com/hooks/gb
settings-placeholder-webhook-events = user.created, order.completed
os-update-channel = Channel
os-update-size = Download size
os-update-usb = Install from USB stick
os-update-slot = Active slot: {slot} · channel: {channel} · rollback: {rollback}
weba-title = Site Builder
weba-subtitle = Publish pages with forms to the XRM
weba-site-name = Site name
weba-slug = Slug
weba-create = Create site
weba-refresh = Refresh
weba-domain = Custom domain
weba-domain-save = Set domain
weba-campaign = Campaign link
weba-campaign-save = Create link
weba-publish = Publish
weba-unpublish = Unpublish
weba-preview = Preview
weba-domain-pending = Domain verification pending: 
weba-campaign-created = Campaign link: 
weba-created = Site created: 
weba-published = Site published.
weba-unpublished = Site unpublished.
weba-error = Could not load sites: 
weba-submissions-count = 提交: 
weba-submissions-campaign = 活动: 
theme-high-contrast = 高对比度
theme-load-failed-title = 主题未更改
theme-load-failed-body = 无法加载主题“{ $theme }”。已保留之前的主题。
theme-updated = 主题已更新

# Shell switching (assistant / windowed suite)
settings-shell-assistant = 助手模式
settings-shell-assistant-desc = 返回以聊天为主的助手。您的对话仍保留在此处。
settings-shell-assistant-open = 打开助手

# Settings → Usage & limits (.ftl keys added for the Settings port)
eng-short-local = 本地
eng-short-free = 免费
eng-short-own-key = 自有密钥
eng-short-acp = 订阅
eng-group-local = 本地模型
eng-group-free = 免费模型
eng-group-own-key = 自有密钥
eng-group-acp = 订阅
eng-detail-acp = 订阅代理
settings-limits = 使用情况与限制
lim-title = 使用情况与限制
lim-subtitle = 每个引擎可使用的量。
lim-intro = 每种引擎类型的限制不同：订阅配额、密钥支出、免费服务限制或本机容量。
lim-engine-types = 引擎类型
lim-refresh = 刷新
lim-refresh-tip = 立即重新读取限制
lim-updated = 更新时间
lim-refreshing = 正在刷新…
lim-refresh-fail = 暂时无法刷新。
lim-loading = 正在加载限制…
lim-unavailable = 此服务器不提供使用限制。
lim-load-fail = 无法加载限制：%e
lim-no-data = 此引擎尚未报告限制。
lim-none-acp = 代理尚未报告套餐配额。请查看代理账户。
lim-none-key = 提供商不报告密钥支出。请查看提供商控制台。
lim-none-free = 免费服务规定了额度但不报告。
lim-none-local = 本地模型没有使用配额，上限取决于本机性能。
lim-local-capacity-live = 生成槽位：{ $slots }；运行中：{ $active }；等待中：交互请求 { $interactive } 个，后台请求 { $agent } 个；平均排队时间：{ $wait } 毫秒。
lim-w-5h = 5 小时窗口
lim-w-weekly = 每周限制
lim-w-daily = 每日限制
lim-w-requests = 请求数
lim-w-tokens = Token 数
lim-w-input = 输入 Token
lim-w-output = 输出 Token
lim-w-plan = 套餐配额
lim-within = 在限制内
lim-close = 接近限制
lim-full = 配额已用尽
lim-left = 剩余 %n / %t
lim-remaining = 剩余 %n
lim-limit = 上限 %n
lim-renew = 更新 %s
lim-renews-midnight = 午夜更新
lim-renews-today = %s 更新

# #3099 — learned skills (agent-authored badge, review, accept)
settings-skills-unavailable = 技能不可用
settings-skills-unavailable-hint = 来源服务没有响应。
settings-skills-load-failed = 无法加载技能：{ $error }
settings-skills-empty = 尚未安装技能
settings-skills-empty-hint = 在上方粘贴 SKILL.md 包，即可教这个机器人一个可复用的流程。
settings-skills-count = 已安装技能 { $installed } 个，从运行中学到 { $learned } 个
settings-skills-paste-first = 请先粘贴 SKILL.md 文档
settings-skills-importing = 正在导入…
settings-skills-imported = 已导入 { $name }
settings-skills-import-failed = 导入失败：{ $error }
settings-skill-agent-authored = 智能体撰写
settings-skill-run = 从运行 { $run } 学到
settings-skill-version = 版本 { $version }
settings-skill-review = 审阅
settings-skill-review-title = 审阅学到的技能
settings-skill-draft = 学到的技能文档
settings-skill-diff-summary = 新增 { $added } 行，删除 { $removed } 行
settings-skill-diff-truncated = … 还有 { $count } 行
settings-skill-accept = 接受更改
settings-skill-accepted = 已接受 { $name } 为版本 { $version }
settings-skill-accept-failed = 无法接受这次审阅：{ $error }
settings-skill-enabled = 已启用
settings-skill-disabled = 已停用
settings-skill-enable = 启用
settings-skill-disable = 停用
settings-skill-remove = 移除
settings-skill-delete = 删除
settings-skill-remove-confirm = 删除技能 { $name }？此操作无法撤销。
settings-skill-confirm-title = 确认
settings-skill-removed = 已移除技能 { $name }
settings-skill-remove-failed = 删除技能失败：{ $error }
settings-skill-update-failed = 更新技能失败：{ $error }
settings-skill-close = 关闭

# Local inference engine card (#3087) — install, verify and reinstall the
# engine that runs on-device models, ported from the gblite shell.
settings-engine-title = 本地引擎
settings-engine-checking = 正在检查…
settings-engine-loading = 正在检查本地引擎…
settings-engine-state-not-installed = 未安装
settings-engine-state-installing = 正在安装
settings-engine-state-updating = 正在更新
settings-engine-state-running = 运行中
settings-engine-state-stopped = 已安装，已停止
settings-engine-state-damaged = 文件已更改
settings-engine-state-update = 有可用更新
settings-engine-state-stalled = 无进展
settings-engine-state-failed = 安装失败
settings-engine-needed = 在这台电脑上运行模型所需。将从 { $host } 下载约 { $size }。
settings-engine-install = 安装本地引擎
settings-engine-reinstall = 重新安装本地引擎
settings-engine-update = 更新本地引擎
settings-engine-verify = 校验文件
settings-engine-verifying = 正在校验引擎文件…
settings-engine-verified = 引擎文件与安装时一致。
settings-engine-verified-recorded = 引擎文件已记录为今后校验的基准。
settings-engine-build = 引擎版本：{ $build }
settings-engine-update-hint = 有更新的引擎版本（{ $build }）。较新的模型只能用它打开。将从 { $host } 下载约 { $size }。
settings-engine-damaged-hint = 安装后引擎文件已更改。请重新安装以使用本地模型。
settings-engine-progress = { $stage } · { $elapsed }
settings-engine-stalled-hint = 安装超过 { $elapsed } 仍未完成。它可能仍在后台运行；请刷新页面查看。
settings-engine-started = 安装已开始。即使离开此页面也会继续。
settings-engine-blocked-running = 已有安装在进行中。请等待完成。
settings-engine-blocked-disk = 磁盘空间不足：至少需要 500 MB。
settings-engine-blocked = 无法开始安装：{ $reason }
settings-engine-start-failed = 无法开始安装（{ $code }）。
settings-engine-confirm = 从 { $host } 下载约 { $size } 并安装本地引擎？这台电脑上的模型没有它将无法运行。
settings-engine-confirm-update = 从 { $host } 下载约 { $size } 并替换本地引擎？使用中的模型会在替换期间停止。如果新引擎失败，将恢复上一个引擎。
settings-engine-confirm-title = 本地引擎
settings-engine-fail-in-use = 无法停止使用中的引擎以进行替换。请关闭使用本地模型的其他程序并重试。
settings-engine-fail-download = 新引擎下载失败。上一个引擎仍处于安装状态。
settings-engine-fail-new = 新引擎无法启动使用中的模型。已恢复上一个引擎。
settings-engine-fail-install = 无法安装本地引擎。请检查网络连接并重试。
settings-engine-fail-integrity = 安装后引擎文件已更改，因此未启动。请重新安装本地引擎。
settings-engine-fail-generic = 引擎安装失败。
settings-engine-fail-reason = 上次尝试：{ $reason }
settings-engine-fail-not-installed = 本地引擎尚未安装。
settings-engine-fail-already = 本地引擎已安装。
settings-engine-load-failed = 无法读取本地引擎状态：{ $error }
settings-engine-stage-stopping = 正在停止使用中的引擎…
settings-engine-stage-downloading = 正在下载并安装引擎…
settings-engine-stage-starting = 正在用新引擎启动模型…
settings-engine-stopped-hint = 已安装。当您在这台电脑上选择模型时会启动。
settings-engine-running-hint = 引擎正在运行。

# Starting the chosen local model from the engine card (#3087) — the
# failure sentence names the code a refused start answers with.
settings-engine-start = 启动本地模型
settings-engine-start-again = 再次启动本地模型
settings-engine-starting = 正在启动本地模型…
settings-engine-start-ok = 本地模型正在运行。
settings-engine-model-failed = 本地模型无法启动。
settings-engine-start-too-old = 引擎比此模型更旧。请更新本地引擎后再次启动。
settings-engine-start-memory = 此模型的可用内存不足。请在本页选择更小的模型。
settings-engine-start-missing = 此计算机上缺少模型文件。请重新下载后再启动。
settings-engine-start-no-model = 请先选择此计算机上的模型，然后再次启动。
settings-engine-loaded = 已加载模型：{ $model }
settings-oda-activated = { $model } 是此计算机的模型，正在运行。
settings-oda-activated-restart = { $model } 是此计算机的模型。请重启应用后使用。
settings-oda-activate-failed = 无法激活模型。{ $reason }
settings-oda-confirm-switch = 切换此计算机的模型？引擎将立即以新模型重新启动。
settings-sandbox-backends = 可用的命令后端
settings-sandbox-saving = 正在保存会话后端…

# #3246 — Vibe limits: the branch policy record (cap / run timeout / price)
# and the per-project run limits the Settings → Vibe panel edits.
settings-vibe-limits-title = Vibe 限制
settings-vibe-limits-desc = 分支可保留的项目数量、单次运行时长，以及价格表中缺失模型的单价。保存在分支记录中，而不是环境变量中。
settings-vibe-limits-cap = 每种类型的项目数
settings-vibe-limits-cap-desc = 该分支可保留的同一类型项目数。
settings-vibe-limits-timeout = 运行超时（秒）
settings-vibe-limits-timeout-desc = 单次代理运行的硬性上限。
settings-vibe-limits-price = 每百万 token 的价格
settings-vibe-limits-price-desc = 用于价格表中没有价格的模型。
settings-vibe-limits-range-cap = 1 到 100
settings-vibe-limits-range-timeout = 30 到 86400 秒（24 小时）
settings-vibe-limits-range-price = 0 或更大
settings-vibe-limits-ceiling = 允许范围：{ $range }
settings-vibe-limits-number = 请为{ $field }输入数字。
settings-vibe-limits-out-of-range = { $field }必须为{ $range }。
settings-vibe-limits-save = 保存分支限制
settings-vibe-limits-saving = 正在保存…
settings-vibe-limits-saved = 分支限制已保存。
settings-vibe-limits-save-fail = 无法保存限制：{ $error }
settings-vibe-limits-admin-only = 只有组织管理员可以更改分支限制。
settings-vibe-limits-forbidden = 你没有查看或更改这些限制的权限。
settings-vibe-limits-loading = 正在加载 Vibe 限制…
settings-vibe-limits-load-fail = 无法加载 Vibe 限制：{ $error }
settings-vibe-limits-no-branch = 还没有 Vibe 项目，因此分支限制显示代码默认值。创建项目后即可编辑。
settings-vibe-limits-project-title = 项目限制
settings-vibe-limits-project-desc = 针对单个项目覆盖运行时长和价格。项目数量上限属于分支。
settings-vibe-limits-project = 项目
settings-vibe-limits-project-none = 尚无项目
settings-vibe-limits-project-save = 保存项目限制
settings-vibe-limits-project-saved = 项目限制已保存。

# Assistant › Account and password surface (#3293).
# The assistant settings pages paint Portuguese/English text; the shell maps
# the English value back to one of these keys (A.settingsKeyFor, in
# botui/ui/suite/assistant/modules/01_state.js) so the surface reads in all
# ten locales. Keep the English value identical to the string in
# 09d_settings_profile.js: the index matches by exact text.
settings-account-title = 账户
settings-account-subtitle = 谁在使用助手
settings-account-appearance = 你在聊天中的显示方式
settings-account-name-placeholder = 我们该怎么称呼你
settings-account-avatar-colour = 头像颜色
settings-account-preview = 预览
settings-account-preview-message = 把这封信归纳为三点。
settings-account-name = 姓名
settings-account-email = 电子邮箱
settings-account-access = 访问权限
settings-account-created = 在此电脑首次运行时创建
settings-account-save-fail = 无法保存你的个人资料。
settings-account-role-user = 用户
settings-account-swatch-graphite = 石墨黑
settings-account-swatch-accent = 强调色
settings-password-change = 更改密码
settings-password-current = 当前密码
settings-password-new = 新密码
settings-password-confirm = 确认新密码
settings-password-hint = 至少 8 个字符，包含大写字母、小写字母、数字和符号。其他会话将被退出登录。
settings-password-show = 显示密码
settings-password-changed = 密码已更改。下次登录时请使用新密码。
settings-password-changed-mailboxes = 已更新登录密码和 { $count } 个邮箱的密码。
settings-password-error-too-short = 新密码至少需要 8 个字符。
settings-password-error-too-long = 新密码最多 128 个字符。
settings-password-error-needs-lowercase = 新密码需要包含小写字母。
settings-password-error-needs-uppercase = 新密码需要包含大写字母。
settings-password-error-needs-digit = 新密码需要包含数字。
settings-password-error-needs-symbol = 新密码需要包含符号，例如 ! 或 #。
settings-password-error-unchanged = 新密码必须与当前密码不同。
settings-password-error-current-wrong = 当前密码不正确。
settings-password-error-refused = 目录服务拒绝了此密码。请选择其他密码。
settings-password-error-directory-unavailable = 密码服务当前不可用。请稍后重试。
settings-password-error-not-saved = 无法保存新密码。
settings-password-error-mismatch = 新密码与确认输入不一致。
settings-password-error-generic = 无法更改密码。请重试。

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
settings-profile-saved = 个人资料已更新

# Hardcoded UI strings moved to the catalogue (#i18n gate)
settings-theme-default = default
error-save-failed = 无法保存更改。
settings-ai-pair-qr-alt = 配对二维码
settings-ai-pair-open = 打开配对页面
settings-ai-pair-expires = 代码将在 { $minutes } 分钟后过期。
settings-pair-device-title = 配对一个设备
settings-pair-device-desc = 生成二维码或短代码，无需输入密码即可在另一台设备上登录。
settings-pair-device-action-title = 在另一台设备上登录
settings-pair-device-action-desc = 在该设备上打开登录页面，扫描二维码或输入下方代码。
settings-pair-device-start = 生成代码
settings-pair-device-regenerate = 生成新代码
settings-pair-device-code-label = 配对码
settings-pair-device-open = 打开配对页面
settings-pair-device-expires = 代码将在 { $minutes } 分钟后过期。
settings-pair-device-expired = 此代码已过期。请生成新代码。
settings-pair-device-inactive = 此代码已失效。请检查另一台设备。
settings-pair-device-claimed = 设备已配对。另一台设备现已登录。
settings-pair-device-error = 无法生成配对码：{ $error }
settings-pair-device-unavailable = 配对当前不可用。
settings-pair-device-qr-alt = 用于配对设备的二维码
settings-pair-device-cancel = 取消请求
settings-pair-device-approved = 请求已批准。正在等待另一台设备。
settings-pair-device-denied = 配对请求已被拒绝。
settings-pair-device-cancelled = 配对请求已取消。
settings-pair-device-request-device = 请求设备：{ $device }
settings-pair-device-purpose = 用途：{ $purpose }

# Settings MVP: app permissions, directory policy, account preferences (#4773)
settings-app-permissions-title = 应用权限
settings-app-permissions-subtitle = 助手无需再次询问即可操作的应用。撤销权限后，下次操作需要重新审批。
settings-app-permissions-list-title = 已授予的权限
settings-app-permissions-hint = 撤销会删除已保存的授权；下次操作将再次请求同意。
settings-app-permissions-loading = 正在加载应用权限…
settings-app-permissions-scope-always = 始终
settings-app-permissions-scope-run = 本次运行
settings-app-permissions-scope-workspace = 此工作区
settings-app-permissions-scope-conversation = 此会话
settings-app-permissions-revoked-status = 已撤销
settings-app-permissions-active = 有效
settings-app-permissions-expired = 已过期
settings-app-permissions-no-expiry = 永不过期
settings-app-permissions-expires = 到期时间 {date}
settings-app-permissions-empty = 您的账户没有已保存的应用权限。
settings-app-permissions-scope = 范围
settings-app-permissions-revoke = 撤销
settings-app-permissions-denied = 您没有查看应用权限的权限。
settings-app-permissions-sign-in = 请重新登录以管理应用权限。
settings-app-permissions-error = 应用权限当前不可用，请重试。
settings-app-permissions-revoking = 正在撤销权限…
settings-app-permissions-revoked = 权限已撤销。下次操作将再次请求同意。
settings-app-permissions-not-found = 该权限已被移除。
settings-app-permissions-revoke-failed = 无法撤销该权限，请重试。
settings-directory-policy-title = 目录策略
settings-directory-policy-subtitle = 身份目录应用的密码规则以及当前生效的 MFA 策略。
settings-directory-policy-open-directory = 打开目录控制台
settings-directory-policy-password-title = 密码策略
settings-directory-policy-password-desc = 保存会将这些规则推送到身份目录，并在下次设置密码时使用。
settings-directory-policy-min-length = 最小长度
settings-directory-policy-max-length = 最大长度
settings-directory-policy-require-lowercase = 要求小写字母
settings-directory-policy-require-uppercase = 要求大写字母
settings-directory-policy-require-digit = 要求数字
settings-directory-policy-require-symbol = 要求符号
settings-directory-policy-max-length-note = 目录没有最大长度字段；设置密码时由 General Bots 强制执行最大值。
settings-directory-policy-save = 保存密码策略
settings-directory-policy-mfa-title = 多因素认证
settings-directory-policy-mfa-desc = 从目录登录策略读取的当前 MFA 策略。
settings-directory-policy-loading = 正在加载目录策略…
settings-directory-policy-mfa-note = MFA 在此故意设为只读：在账户注册验证因素之前强制启用可能导致锁定。请在目录控制台中更改。
settings-directory-policy-unavailable = 目录 MFA 策略不可用。
settings-directory-policy-yes = 是
settings-directory-policy-no = 否
settings-directory-policy-unknown = 未知
settings-directory-policy-mfa-force = 要求 MFA
settings-directory-policy-mfa-second = 第二因素
settings-directory-policy-mfa-multi = 多因素
settings-directory-policy-source-directory = 目录策略
settings-directory-policy-source-local = 本地默认值（目录不可用）
settings-directory-policy-source-unavailable = 不可用
settings-directory-policy-denied = 目录策略需要管理员访问权限。
settings-directory-policy-sign-in = 请重新登录以查看目录策略。
settings-directory-policy-load-failed = 无法加载目录策略。
settings-directory-policy-invalid-min = 最小长度至少为 8。
settings-directory-policy-invalid-max = 最大长度必须介于最小长度和 128 之间。
settings-directory-policy-invalid-classes = 至少要求一种字符类别。
settings-directory-policy-saving = 正在保存密码策略…
settings-directory-policy-saved = 密码策略已保存。
settings-directory-policy-invalid = 目录拒绝了这些规则。请检查数值后重试。
settings-directory-policy-save-failed = 无法保存密码策略，请重试。
settings-preferences-saved = 已保存到您的账户。
settings-preferences-save-failed = 无法保存您的偏好设置，请重试。
settings-preferences-load-failed = 无法加载已保存的偏好设置；将保留此浏览器的选择。

# #4638 — paired device revocation in Settings → Security.
settings-pair-device-list-title = 已配对设备
settings-pair-device-list-empty = 没有已配对设备。
settings-pair-device-unknown = 未知设备
settings-pair-device-purpose-login = 浏览器登录
settings-pair-device-purpose-free-ai = 免费 AI 路由器
settings-pair-device-last-seen = 上次出现：{ $time }
settings-pair-device-revoke = 撤销
settings-pair-device-revoked = 设备已撤销。
settings-pair-device-load-failed = 无法加载已配对设备。

# Assistant shell — chrome, chat, consent, Drive and Sources (#3293)
#
# Chinese (Simplified). The shell rewrites `.` and `_` to `-` before reading the
# catalogue (modules/01_state.js, A.t), so these ids are the dashed form of the
# `assistant.x` / `settings.x` keys the modules call.

# ─── Sidebar, chat header, composer

assistant-new-chat = 新建聊天
assistant-search = 搜索…
assistant-drive = Drive
assistant-settings = 设置
assistant-placeholder = 我能帮您做什么?
assistant-good-morning = 早上好
assistant-good-afternoon = 下午好
assistant-good-evening = 晚上好
assistant-today = 今天
assistant-yesterday = 昨天
assistant-earlier = 更早
assistant-untitled = 未命名
assistant-user = 用户
assistant-copy = 复制
assistant-copied = 已复制
assistant-wrap = 自动换行
assistant-code-lang = 代码
assistant-text-lang = 文本
assistant-nowrap = 不换行
assistant-rename = 重命名
assistant-delete = 删除
assistant-delete-confirm = 删除此对话?
assistant-connected = 已连接
assistant-connecting = 正在连接…
assistant-disconnected = 已断开
assistant-on-this-computer = 在此电脑上
assistant-on-your-network = 在您的网络中
assistant-external = 外部
assistant-send = 发送
assistant-stop = 停止生成
assistant-attach = 附加文件
assistant-sign-out = 退出登录
assistant-drive-error = 无法加载 Drive。
assistant-reasoning = 推理
assistant-thinking = 思考中…
assistant-thought-for = 思考用时
assistant-reconnecting = 正在重新连接…
assistant-reconnected = 连接已恢复
assistant-scroll-bottom = 跳到末尾
assistant-sources = 来源
assistant-details = 详情
assistant-tool-unavailable = 此版本中不提供该工具
assistant-save-send = 保存并发送
assistant-wait-response = 请等待回复结束
assistant-cancel = 取消
assistant-confirm-continue = 继续
assistant-export = 导出
assistant-export-md = 导出为 Markdown
assistant-export-error = 无法导出此对话
assistant-print = 打印 / PDF

# ─── Errors

assistant-error-generic = 发生错误,请重试。
assistant-error-model-unreachable = 无法连接到语言模型。
assistant-error-model-auth = 模型凭据被拒绝。
assistant-error-model-rate-limited = 模型正在限制请求,请稍候。
assistant-error-model-error = 模型返回了错误。
assistant-error-timeout = 请求超时。
assistant-error-context-exceeded = 此对话超出了模型一次可读取的长度。请开始新对话或发送更小的文件。
assistant-open-model-settings = 打开模型设置
assistant-retry = 重试
assistant-load-error = 无法加载此对话。

# ─── Consent and the Virtual Machine permission cards

assistant-consent-title = 权限请求
assistant-consent-allow = 允许一次
assistant-consent-deny = 拒绝
assistant-consent-granted = 已允许
assistant-consent-denied = 已拒绝
assistant-consent-failed = 无法记录决定
assistant-consent-expired = 此请求已过期。
assistant-consent-forbidden = 无法在此处记录该决定。
assistant-consent-open-row = 未处理的请求
assistant-vm-agent-chat = 助手
assistant-vm-wants-file-read = { $agent } 想要读取虚拟机中的文件
assistant-vm-wants-file-write = { $agent } 想要修改虚拟机中的文件
assistant-vm-wants-file-delete = { $agent } 想要删除虚拟机中的文件
assistant-vm-wants-browser = { $agent } 想要从虚拟机访问互联网
assistant-vm-wants-network = { $agent } 想要在虚拟机中从互联网安装软件包
assistant-vm-wants-drive-save = { $agent } 想要把虚拟机中的文件保存到您的 Drive
assistant-vm-wants-external-save = { $agent } 想要把虚拟机中的文件发送到外部驱动器({ $provider })
assistant-vm-repair = 程序的修正版本
assistant-vm-background = 在后台运行
assistant-vm-language = 语言:
assistant-vm-packages = 从互联网安装:
assistant-vm-from = 来源:
assistant-vm-protected = 此请求涉及智能体的凭据,因此只能允许一次。
assistant-vm-allow-once = 允许一次
assistant-vm-allow-conversation = 在此对话中允许
assistant-vm-allow-all = 全部允许
assistant-vm-deny = 拒绝
assistant-vm-allowed-once = 已允许一次
assistant-vm-allowed-conversation = 已在此对话中允许
assistant-vm-allowed-all = 在此对话中拥有完整权限
assistant-vm-chip = 完整权限:{ $agent }
assistant-vm-revoke = 撤销
assistant-vm-revoked = 完整权限已撤销
assistant-vm-agent-chat-subject = 助手
assistant-vm-agent-subject = { $name }
assistant-vm-send-head = 确认
assistant-vm-send-confirm = 立即发送将取消打开的权限请求。仍要发送吗?
assistant-vm-send-go = 发送
assistant-vm-send-back = 返回请求
assistant-vm-kicker = 需要您的许可
assistant-vm-where = 位置:
assistant-vm-where-vm = 虚拟机
assistant-vm-dest = 目标:
assistant-vm-where-drive = 您的 Drive
assistant-vm-where-external = 外部驱动器({ $provider })
assistant-vm-all-note = 全部允许:此对话中该智能体的所有操作,仅限虚拟机内部。
assistant-vm-outside-note = 离开虚拟机:“全部允许”不涵盖此操作。
assistant-vm-denied = 您已拒绝:未执行任何操作
assistant-vm-shown-typing = { $title }。按 Alt+P 回答。
assistant-vm-still-open = 权限请求仍处于打开状态。
assistant-vm-esc-open = 有未处理的权限请求。请选择一个选项;“拒绝”不会执行任何操作。
assistant-vm-waiting-row = 正在等待您的许可
assistant-vm-all-scope = 仅限虚拟机内部

# ─── Settings chrome

settings-back = 返回对话
settings-model = 模型
settings-agent-runtime = 智能体模式
settings-current-model = 当前模型
settings-bg-opacity = 不透明度
settings-bg-scale = 缩放
settings-frost = 磨砂层(模糊)
settings-slider-reset = 默认值
settings-retry = 重试
settings-text-small = 小
settings-text-default = 默认
settings-text-large = 大
settings-text-xlarge = 特大
settings-preview-windowed = 窗口版套件
settings-preview-windowed-title = 窗口版套件(预览)
settings-preview-windowed-desc = 打开经典套件窗口管理器,聊天在窗口中运行,所有应用均可用。助手仍是默认界面。
settings-preview-windowed-open = 打开窗口版套件
assistant-agent-label = 智能体
assistant-agent-on-tip = 智能体已开启:助手可以在此电脑上运行命令
assistant-agent-off-tip = 智能体已关闭:助手仅以文本回复
assistant-agent-unavailable = 此电脑上不提供智能体模式。所需内容请见 设置 › 模型 › 订阅智能体。

# ─── Drive

drive-name = 名称
drive-size = 大小
drive-modified = 修改时间
drive-root = Drive
drive-loading = 加载中...
drive-empty-title = 还没有文件
drive-empty-desc = 使用上方按钮上传文件,或将其拖到此处。
drive-empty-search-title = 未找到
drive-empty-search-desc = 没有名称包含“{ $query }”的文件。
drive-empty-inbox-desc = 在对话中附加的文件会显示在这里。
drive-empty-desc-long = 使用上方按钮上传文件,或将其拖到此处。然后在对话中使用它们。
drive-empty-limit = PDF · WORD · EXCEL · 图片 · 最大
drive-error-title = 加载失败
drive-error-desc = 请检查连接后重试。
drive-uploading = 上传中...
drive-upload-done = 上传完成
drive-replaced = 已替换
drive-upload-failed = 失败
drive-upload-failed-title = 上传未完成
drive-search-empty = 未找到结果
drive-folder-prompt = 新文件夹名称:
drive-folder-error = 创建文件夹失败
drive-folder-exists = 同名项目已存在
drive-delete-confirm = 删除
drive-rename-exists = 同名项目已存在
drive-rename-error = 重命名失败
drive-download-error = 下载失败
drive-preview-error = 预览失败
drive-fetching = 正在加载文件...
drive-attached = 文件已附加到对话
drive-chat-attachments = 聊天附件
drive-conversation-files = 对话文件
drive-storage-unavailable = 存储目前不可用。
drive-version-history = 版本历史
drive-share-link = 复制共享链接
drive-copy-link = 复制链接
drive-versions-loading = 正在加载版本...
drive-versions-empty = 没有更早的版本记录。覆盖文件时会自动保存版本。
drive-versions-restore = 恢复
drive-versions-restored = 版本已恢复
drive-versions-denied = 您没有查看此文件历史的权限。
drive-versions-restore-denied = 您没有恢复此版本的权限。
drive-link-creating = 正在创建链接...
drive-link-denied = 您没有共享此文件的权限。
attach-pdf-no-preview = 此浏览器不支持 PDF 预览。
attach-pasted-text = 粘贴的文本
attach-unavailable = 内容不可用
panel-close = 关闭面板
suggestion-remove = 删除建议
key-models-empty = 提供商未返回任何模型。
key-models-no-match = 没有该名称的模型。

# ─── Sources (MCP servers and Agent Skills)

settings-sources = 来源
settings-sources-heading = 服务器与技能
settings-sources-desc = 此助手在每个对话中可以调用的内容:添加工具的 MCP 服务器,以及添加流程的智能体技能。
settings-sources-mcp-title = MCP 服务器
settings-sources-mcp-hint = 智能体可通过 Model Context Protocol 调用的服务器;每个都会添加工具和界面资源。
settings-sources-loading-mcp = 正在加载 MCP 服务器…
settings-sources-mcp-empty = 未注册任何 MCP 服务器
settings-sources-mcp-empty-hint = 在“来源”应用中添加 MCP 服务器,为智能体提供更多工具。
settings-sources-mcp-count = 已配置 %n 个
settings-sources-active = 已启用
settings-sources-inactive = 已停用
settings-sources-enable = 启用
settings-sources-disable = 停用
settings-sources-tool-single = %n 个工具
settings-sources-tool-count = %n 个工具
settings-sources-skills-title = 智能体技能
settings-sources-skills-hint = 粘贴 SKILL.md 包,教此机器人一套可复用流程。
settings-sources-skills-placeholder = 粘贴 SKILL.md 文档
settings-sources-skills-import = 导入技能
settings-sources-loading-skills = 正在加载技能…
settings-sources-skills-empty = 未安装任何技能
settings-sources-skills-empty-hint = 在上方导入第一个 SKILL.md 文档。
settings-sources-skills-count = 已安装 %n 个
settings-sources-agent = 来自智能体
settings-sources-importing = 正在导入…
settings-sources-imported = 已导入 %n 个
settings-sources-import-failed = 导入失败:%n
settings-sources-paste-first = 请先粘贴 SKILL.md 文档
settings-sources-toggled = 已更新 %n 个
settings-sources-toggle-failed = 更新失败:%n
settings-sources-remove = 移除
settings-sources-removed = 已移除 %n 个
settings-sources-remove-failed = 移除失败:%n
settings-sources-remove-confirm = 删除技能 %n?此操作无法撤销。
settings-sources-unavailable = 来源不可用
settings-sources-unavailable-hint = 来源服务没有响应。
settings-sources-load-failed = 无法加载:%n

# ─── Machine, patterns and file kinds

assistant-loading = 加载中…
file-kind-archive = 压缩包
file-kind-data-json = 数据 (JSON)
file-kind-presentation-pptx = 演示文稿 (PPTX)
file-kind-spreadsheet-ods = 电子表格 (ODS)
file-kind-spreadsheet-xlsx = 电子表格 (XLSX)
file-kind-text = 文本
file-kind-text-document-odt = 文本文档 (ODT)
machine-configure = 配置智能体
machine-disk-used = 已用磁盘
machine-image = 镜像
machine-no-accounts = 未连接订阅智能体。
machine-no-activity = 本次会话没有操作。
machine-no-snaps = 没有还原点。
machine-snap-count = 还原点
machine-snaps-off = 还原点不可用。
memory-delete = 删除
pattern-none = 无
quota-no-usage-30-days = 最近 30 天没有使用。
shell-sidebar = 侧边栏
stay-on-local-model = 保持使用本地模型
vm-reason-file-not-found = 在 Drive 中找不到文件
vm-reason-too-large = 文件超过 100 MB 限制
vm-verb-drive-save = 保存到 Drive
vm-verb-external-save = 发送到外部驱动器
vm-verb-file = 文件

# ─── Login recovery and file naming (carried over from the original file)

login-recovery-save = 保存并登录
login-recovery-saving = 正在保存…
login-recovery-back = 返回登录
download-failed = 下载失败
no-file-named = 没有名称含“{$q}”的文件。

# ─── Shared keys with a shell-specific wording

assistant-shell-conversations = 对话
assistant-shell-machine = 虚拟机
assistant-shell-close = 关闭
assistant-drive-close = 关闭
assistant-drive-folders = 文件夹

# Composer (#3293)
assistant-engine = 引擎
assistant-enter-sends = Enter 发送 · Shift+Enter 换行
assistant-use-drive-file = 使用 Drive 文件

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-auth-retry = 正在重新连接工作区，将自动重试 — 请检查网络连接。

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-title = 助手

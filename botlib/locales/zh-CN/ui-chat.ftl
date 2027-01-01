# =============================================================================
# General Bots — zh-CN — Chat
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Chat
# -----------------------------------------------------------------------------
chat-title = 聊天
chat-placeholder = 输入您的消息...
chat-send = 发送
chat-new-conversation = 新的对话
chat-history = 聊天记录
chat-clear = 清除聊天
chat-export = 导出聊天记录
chat-typing = { $name } 正在输入...
chat-online = 在线
chat-offline = 离线
chat-last-seen = 最后出现{ $time }
chat-mention-title = 参考实体
chat-mention-placeholder = 消息...（输入 @ 提及）
chat-mention-search = 搜索实体...
chat-mention-no-results = 没有找到结果
chat-mention-type-hint = 输入： 进行搜索

# Additional Chat translations
chat-camera = 相机
chat-camera-title = 拍照
chat-camera-capture = 拍照
chat-camera-cancel = 取消
chat-camera-sent = 照片已发送。
chat-camera-denied = 相机权限被拒绝。请在系统设置中为桌面应用允许相机访问以拍照。
chat-camera-missing = 此设备上未找到相机。
chat-camera-error = 无法启动相机。
chat-camera-unsupported = 此桌面应用不提供相机访问。
voice-mode-title = 语音对话
voice-mode-listening = 正在聆听… 请自然说话
voice-mode-thinking = 思考中…
voice-mode-speaking = 正在说话…
voice-mode-idle = 语音对话
voice-mode-end = 结束语音对话
chat-message-placeholder = 留言...

# Chat message controls and notices
chat-copy-message = 复制消息
chat-copied = 已复制
chat-message-copied = 消息已复制
chat-copy-failed = 复制失败
chat-listen-tts = 朗读 (TTS)
chat-listen-message = 朗读此消息
chat-image-unavailable = 图片不可用
chat-open = 打开
chat-expand = 展开
chat-collapse = 收起
chat-preview = 预览
chat-consent-affected-count = 受影响的记录
chat-consent-project = 项目
chat-consent-scope = 范围
chat-consent-operation = 操作
chat-consent-intent = 意图
chat-consent-vibe-declined = 已拒绝 — 未为此项目启动任何运行。
chat-consent-vibe-expired = 此同意请求已过期，因此未启动运行。请再次请求以重试。
chat-consent-vibe-not-approved = 无法批准此请求（可能已过期）。未启动运行。
chat-consent-vibe-project-changed = 审核后所选项目已更改，因此未启动运行。
chat-consent-vibe-missing-intent = 已审核的请求缺少意图，因此未启动运行。
chat-consent-vibe-chat-unavailable = 聊天不可用于确认运行，因此未启动运行。
chat-consent-vibe-run-checking = 运行 #{ $id } — 正在检查状态…
chat-consent-vibe-run-queued = 运行 #{ $id } — 排队中
chat-consent-vibe-run-waiting = 运行 #{ $id } — 等待同意
chat-consent-vibe-run-running = 运行 #{ $id } — 运行中
chat-consent-vibe-run-completed = 运行 #{ $id } — 已完成
chat-consent-vibe-run-failed = 运行 #{ $id } — 失败
chat-consent-vibe-run-cancelled = 运行 #{ $id } — 已取消
chat-consent-vibe-run-unknown = 运行 #{ $id } — 状态不可用，请打开 Run Logger
chat-consent-vibe-run-stale = 运行 #{ $id } — 状态不可用，请打开 Run Logger
chat-consent-open-run-logger = 打开 Run Logger
chat-close-preview = 关闭预览
chat-preview-load-failed = 无法加载预览。
chat-attachment-owner-unrecorded = 此文件在上传时尚未记录附件所有者，因此无法预览或下载。请重新上传后再打开。
chat-show-more = 显示更多
chat-show-less = 显示更少
chat-tool = 工具
chat-param = 参数
chat-params = 参数
chat-tool-result = 工具结果
chat-retry = 重试
chat-open-as-document = 作为文档打开
chat-show-more-history = 显示更多…
chat-disconnected-reconnecting = 聊天已断开连接。正在重新连接...
chat-connect-retrying = 无法连接到聊天服务器。正在重试...
chat-connection-lost = 连接丢失。正在尝试重新连接...
chat-attachment-sent = 附件已发送：
chat-attachments-sent = 附件已发送：
chat-message-not-delivered = 消息未送达 — 正在重新连接
chat-attachment-read-failed = 无法读取附件。请重新附加。
chat-attachment-queued = 连接即将恢复 — 附件已排队
chat-reconnecting-queued = 正在重新连接 — 连接恢复后将发送您的消息。
chat-bot-private-signin = 此机器人为私有 — 请登录以继续
chat-approved-plan = 已批准的计划：
chat-retrying-attachment = 正在重试附件
chat-expanded-preview = 展开的预览

# #2362 — chat code/artifact control labels
chat-code-show-all = Show all
chat-code-lines = lines
chat-artifact-save-drive = Save to Drive
chat-artifact-download-svg = Download SVG
chat-artifact-download-png = Download PNG
chat-artifact-open-canvas = Open in Canvas
chat-artifact-folder = Folder (optional)
chat-artifact-kind-markdown = Markdown document
chat-artifact-kind-html = HTML page
chat-artifact-kind-code = Code
chat-artifact-words = words

# #2362 — attachment action label
chat-open-in-app = Open in app
# Assistant-look chat: transcript export and answer feedback
chat-export-actions = 对话操作
chat-export-md = 将对话导出为 Markdown
chat-export-print = 打印或保存为 PDF
chat-export-done = 对话已导出
chat-export-empty = 暂无可导出的内容
chat-export-untitled = 对话
chat-export-user = 你
chat-export-assistant = 助手
chat-feedback-label = 回答反馈
chat-feedback-good = 回答有帮助
chat-feedback-bad = 回答无帮助
chat-feedback-comment = 哪里可以改进？
chat-feedback-send = 发送
chat-staged-files = 附件
chat-staged-close = 关闭预览
chat-camera-waiting = Waiting for the camera to start…
chat-camera-waiting-frames = Permission granted; waiting for video frames
chat-camera-ready = Camera ready. Take the photo or cancel.
chat-camera-started = Camera started — tap Take photo.
chat-camera-no-device = no video device
chat-camera-device = video device
chat-camera-no-frames = The camera preview did not start. Choose a photo from the system picker instead.
chat-camera-timeout = The camera did not answer. Choose a photo from the system picker instead.

# Chat engineer status strip (#2342)
chat-status-bot = 机器人
chat-status-session = 会话
chat-status-model = 模型
chat-status-state = 状态
chat-status-no-session = —
chat-status-copy-session = 复制会话 ID
chat-status-copied = 已复制
chat-status-idle = 空闲
chat-status-streaming = 流式输出
chat-status-thinking = 思考中
chat-status-error = 错误
chat-status-stopped = 已停止

chat-response-ready = 回复就绪
chat-response-started = 助手正在回复
chat-tool-result-ready = 工具结果可用

# semantic i18n key (#2542)
chat-no-suggestions-available = 没有可用建议

# #4734 — deterministic sample chat fixture suggestions (no external model)
chat-fixture-suggestion-notes = 汇总示例笔记
chat-fixture-suggestion-tool = 运行示例工作区工具
chat-fixture-tool-description = 确认确定性的示例工作区工具在本地响应，不调用外部模型。

# semantic i18n key (#2542)
chat-start-conversation = 开始对话

# semantic i18n key (#2542)
chat-empty-hint = 在下方输入消息或使用语音输入

# semantic i18n key (#2542)
chat-no-conversations-yet = 暂无对话

# semantic i18n key (#2542)
chat-context-label = 上下文：

# semantic i18n key (#2542)
chat-select-context = 选择上下文...

# semantic i18n key (#2542)
chat-no-contexts-configured = 未配置上下文

# semantic i18n key (#2542)
projector-title = 内容查看器

# semantic i18n key (#2542)
projector-loading-content = 正在加载内容...

# semantic i18n key (#2542)
projector-slide-info = 幻灯片 1 / 1

# semantic i18n key (#2542)
projector-code-info = code.rs

# Projector viewer control (#2542)
chat-projector-rotate = 旋转
projector-input-destination = 内容查看器

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
chat-empty-title = 开始对话
chat-empty-desc = 在下方输入消息，或选择机器人给出的建议。
chat-empty-action = 写第一条消息

chat-empty-plan = 规划目标
chat-plan-goal-title = 规划目标
chat-plan-goal-context = 目标规划
chat-plan-goal-prompt = 帮我拆分一个目标
chat-plan-goal-question = 我们要拆分哪个目标？
chat-plan-goal-open = 在 Chat 中规划
chat-plan-goal-unavailable = 目前无法在 Chat 中规划目标。草稿已保留.

# -----------------------------------------------------------------------------
# #2342 — chat engineer UX: slash commands, help, inspect/copy-markdown
# -----------------------------------------------------------------------------
chat-cmd-menu-title = Commands
chat-cmd-help = Show keyboard shortcuts
chat-cmd-new = Start a new conversation
chat-cmd-clear = Clear this conversation
chat-cmd-stop = Stop generating
chat-stop = 停止
chat-cmd-failed = Command failed
chat-help = Keyboard shortcuts
chat-inspect = Inspect
chat-inspect-title = Message details
chat-inspect-sender = Sender
chat-inspect-id = Message id
chat-inspect-no-id = none
chat-inspect-length = Characters
chat-copy-markdown = Copy as Markdown
chat-copied-markdown = Copied as Markdown

# Model attribution on each bot answer
chat-model-written-by = 答案由以下模型撰写：

# Assistant parity in chat
assistant-parity-block-allow = 允许
assistant-parity-block-allowed = 已允许
assistant-parity-block-api-command = API 命令
assistant-parity-block-attachment-read = 已读取附件
assistant-parity-block-chars = 字符
assistant-parity-block-command = 命令
assistant-parity-block-decision-failed = 无法记录决定
assistant-parity-block-denied = 已拒绝
assistant-parity-block-deny = 拒绝
assistant-parity-block-detail = 详情
assistant-parity-block-drive-list = Drive 列表
assistant-parity-block-drive-read = 已读取 Drive 文件
assistant-parity-block-drive-search = Drive 搜索
assistant-parity-block-elapsed = 已用时
assistant-parity-block-error = 错误
assistant-parity-block-file = 文件
assistant-parity-block-kb-search = 知识搜索
assistant-parity-block-notice = 通知
assistant-parity-block-path = 路径
assistant-parity-block-permission = 请求权限
assistant-parity-block-query = 查询
assistant-parity-block-read = 读取
assistant-parity-block-reason = 原因
assistant-parity-block-result = 结果
assistant-parity-block-retry = 重试
assistant-parity-block-seconds = 秒
assistant-parity-block-size = 大小
assistant-parity-block-status-done = 已完成
assistant-parity-block-status-failed = 失败
assistant-parity-block-status-needs-you = 需要您输入
assistant-parity-block-status-running = 运行中
assistant-parity-block-step = 步骤
assistant-parity-block-thinking = 思考中
assistant-parity-block-tool = 工具
assistant-parity-block-tool-run = 工具运行
assistant-parity-block-total = 总计
assistant-parity-block-truncated = 已截断
assistant-parity-block-type = 类型
assistant-parity-block-yes = 是
chat-parity-attach-title = 附件预览
chat-parity-attach-unavailable = 内容不可用 - 请使用“下载”打开此文件。
chat-parity-attach-download-failed = 无法下载附件。
chat-parity-model-tiers = 自动与档位
chat-parity-model-accounts = 提供商账户
chat-parity-model-local = 本地与免费
chat-drive-parity-attaching = 正在附加...
chat-drive-parity-cancel = 取消
chat-drive-parity-close = 关闭
chat-drive-parity-copy-failed = 无法将链接复制到剪贴板。
chat-drive-parity-delete = 删除
chat-drive-parity-deleted = 已删除
chat-drive-parity-delete-failed = 无法删除文件。
chat-drive-parity-delete-question = 删除此文件？
chat-drive-parity-delete-title = 删除文件
chat-drive-parity-deleting = 正在删除...
chat-drive-parity-download = 下载
chat-drive-parity-download-failed = 无法下载文件。
chat-drive-parity-downloading = 正在下载...
chat-drive-parity-link-copied = 链接已复制到剪贴板
chat-drive-parity-link-creating = 正在创建链接...
chat-drive-parity-link-denied = 你没有共享此文件的权限。
chat-drive-parity-link-failed = 无法创建共享链接。
chat-drive-parity-more = 更多操作
chat-drive-parity-new-name = 新名称
chat-drive-parity-preview = 预览
chat-drive-parity-preview-failed = 无法预览文件。
chat-drive-parity-previewing = 正在打开预览...
chat-drive-parity-rename = 重命名
chat-drive-parity-renamed = 已重命名
chat-drive-parity-rename-failed = 无法重命名文件。
chat-drive-parity-rename-title = 重命名文件
chat-drive-parity-renaming = 正在重命名...
chat-drive-parity-share-link = 复制共享链接
chat-drive-parity-unavailable = 此部署中不可用此操作。
chat-drive-parity-use-in-chat = 在对话中使用
chat-drive-parity-versions = 版本历史
chat-drive-parity-versions-denied = 你没有查看此文件历史的权限。
chat-drive-parity-versions-empty = 没有以前的版本。覆盖文件时会保存版本。
chat-drive-parity-versions-failed = 无法加载版本历史。
chat-drive-parity-versions-loading = 正在加载版本...
chat-drive-parity-versions-restore = 恢复
chat-drive-parity-versions-restore-denied = 你没有恢复此版本的权限。
chat-drive-parity-versions-restore-failed = 无法恢复此版本。
chat-drive-parity-versions-restored = 版本已恢复
chat-drive-upload = 上传
chat-drive-upload-done = 已上传 { $count } 个文件到 Drive。
chat-drive-upload-error-forbidden = 你无法写入此文件夹。请向所有者申请编辑权限。
chat-drive-upload-error-network = 无法连接服务器。请检查网络连接后重试。
chat-drive-upload-error-read = 这台电脑无法读取该文件。
chat-drive-upload-error-rejected = 服务器拒绝了该文件：{ $detail }
chat-drive-upload-error-server = 服务器未能保存该文件。请稍后重试。
chat-drive-upload-error-too-large = 服务器拒绝了该文件：它超过了 Drive 的上传上限。
chat-drive-upload-error-unauthorized = 会话已过期。请重新登录后再上传文件。
chat-drive-upload-failed = 无法上传 { $count } 个文件：
chat-drive-upload-partial = 已上传 { $done } / { $total }。未上传：
chat-drive-upload-progress = 正在上传 { $done } / { $total }：{ $name }
chat-drive-upload-rejected = { $name } 为 { $size }；Drive 每个文件上限为 { $max } MB。
chat-parity-agent-does = 由代理执行
chat-parity-back = 返回
chat-parity-checked-now = 刚刚检查
chat-parity-close = 关闭
chat-parity-coming-soon = 即将推出
chat-parity-cost-contract = 按合同而定
chat-parity-cost-free = 免费
chat-parity-cost-free-limit = 免费，有使用限制
chat-parity-cost-sub = 您的订阅
chat-parity-cuda-no = 未检测到合适 GPU
chat-parity-cuda-yes = 已检测到显卡
chat-parity-depends-agent = 取决于代理
chat-parity-driver = 驱动程序
chat-parity-engine = 正在使用的引擎
chat-parity-feature-docs = 文档
chat-parity-feature-ocr = 图片中的文字
chat-parity-feature-photos = 照片和图表
chat-parity-feature-web = 网络搜索
chat-parity-features = 已启用功能
chat-parity-gains = 您的收益
chat-parity-go-agent = 转到代理提供商
chat-parity-go-ext = 转到外部提供商
chat-parity-go-net = 留在组织网络内
chat-parity-go-server = 转到您设置的服务器
chat-parity-guide = 不知道选哪个？
chat-parity-guide-sub = 回答两个问题。
chat-parity-in-use = 使用中
chat-parity-load-failed = 无法加载此信息。
chat-parity-loading = 加载中...
chat-parity-machine = 此计算机
chat-parity-machine-ok = 此计算机：%d，%v GB
chat-parity-machine-slow = 此计算机没有合适的显卡：运行会很慢
chat-parity-need-acp = 安装代理并登录您的账户
chat-parity-need-free = 无
chat-parity-need-local = 6 GB 或以上显卡及 4–6 GB 下载
chat-parity-need-own = 服务器地址和密钥
chat-parity-no-read = 不读取
chat-parity-no-work = 不工作
chat-parity-none-found = 未找到
chat-parity-not-yet = 尚未
chat-parity-only-net = 仅在您的网络中有服务器时
chat-parity-optional = 可选，由您开启
chat-parity-pick = 请选择一个选项
chat-parity-priv-ext = 您的对话将发送到外部主机（%h）。
chat-parity-priv-local = 您的对话留在此计算机上。
chat-parity-priv-net = 您的对话将发送到组织服务器（%h）。
chat-parity-privacy = 隐私
chat-parity-q1 = 您写的内容可以离开此计算机吗？
chat-parity-q1-help = 请考虑机密或个人的信息。
chat-parity-q1-no = 不，必须留在这里
chat-parity-q1-no-desc = 仅接受本地处理。
chat-parity-q1-yes = 是，可以离开
chat-parity-q1-yes-desc = 外部服务可能会处理它。
chat-parity-q2-no = 不，或不知道
chat-parity-q2-no-desc = 没有公司服务器或密钥。
chat-parity-q2-open = 您的组织是否提供 AI 服务器或密钥？
chat-parity-q2-open-help = 不确定请咨询 IT。
chat-parity-q2-secret = 您的组织是否允许外部 AI？
chat-parity-q2-secret-help = 某些策略禁止外部服务。
chat-parity-q2-secret-no-desc = 不允许外部 AI。
chat-parity-q2-secret-yes-desc = 允许外部 AI。
chat-parity-q2-yes = 是
chat-parity-q2-yes-desc = 有公司服务器或密钥。
chat-parity-reads = 读取
chat-parity-ready = 就绪
chat-parity-rec-free = 从免费模型开始：无需配置。涉及机密内容请优先使用本地。
chat-parity-rec-local = 使用本地：信息不外泄且此机器有显卡。
chat-parity-rec-local-slow = 此机器没有适合本地模型的显卡。请使用组织网络内的服务器。
chat-parity-rec-local-tight = 本地模型可用，但此显卡可能较慢。
chat-parity-rec-own = 使用组织的服务器或密钥：费用和限制由合同决定。
chat-parity-rec-own-net = 为保护数据，请使用组织网络内的服务器。
chat-parity-restart = 重新开始
chat-parity-retry = 重试
chat-parity-row-cost = 费用
chat-parity-row-docs = 文档
chat-parity-row-needs = 所需条件
chat-parity-row-ocr = 图片中的文字
chat-parity-row-offline = 无需网络
chat-parity-row-photos = 照片和图表
chat-parity-row-privacy = 您的文本
chat-parity-row-web = 网络搜索
chat-parity-rule = 规则
chat-parity-show-me = 查看如何启用
chat-parity-stay-here = 留在此计算机上
chat-parity-step = 问题 %n / 2
chat-parity-sub-acp = 您的代理订阅
chat-parity-sub-free = 随时可用
chat-parity-sub-local = 私密且离线
chat-parity-sub-own = 您组织的
chat-parity-suggested = 推荐
chat-parity-system-memory = 系统内存
chat-parity-verdict-bad-gpu = 无合适显卡
chat-parity-verdict-bad-gpu-long = 未找到支持 CUDA 的 NVIDIA 显卡。本地模型将在 CPU 上运行，速度慢得多：一个回答可能需要几分钟。要让文本留在网络内，请使用组织服务器。
chat-parity-verdict-capacity = 此显卡可运行需要最多 %v 显存的模型。
chat-parity-verdict-good = 运行流畅
chat-parity-verdict-low-vram = 显存不足的显卡（%v）
chat-parity-verdict-low-vram-long = 此显卡有 %v 显存；最小的本地模型需要 %m。
chat-parity-verdict-mid = 勉强可用
chat-parity-verdict-none = 无法检查此计算机
chat-parity-video-memory = 显存
chat-parity-where = 选择引擎
chat-parity-where-acp = 代理 (ACP)
chat-parity-where-free = 免费模型
chat-parity-where-local = 在此计算机上
chat-parity-where-own = 自有服务器或密钥
chat-parity-where-sub = 比较使用助手的四种方式。点击可查看详情并启用。
chat-parity-works = 可用
chat-parity-workshop = 助手工作台
chat-parity-workshop-lead = 调整助手在哪里以及如何思考。
chat-parity-workshop-title = 助手工作台
chat-parity-graphics-card = 显卡

# --- #2921 missing keys added to every locale catalogue ---
chat-confirm-title = 确认操作
chat-confirm-unavailable = 无法确认
chat-copy = 复制
chat-delete = 删除
chat-delete-message-confirm = 从对话中删除此消息？
chat-delete-title = 删除消息
chat-edit = 编辑
chat-edit-answer = 编辑消息
chat-edit-cancel = 取消
chat-edit-save = 保存
chat-edit-saved = 回答已更新
chat-edit-undo = 撤销
chat-edit-unavailable = 此处无法编辑
chat-message-actions = 消息操作
chat-regenerate = 重新生成
chat-regenerate-no-source = 没有可重新生成的上一条用户消息
chat-regenerate-unavailable = 无法重新生成此轮
chat-voice-capture-silent = 未捕获到音频
chat-voice-duplex-audio = 音频
chat-voice-duplex-closed = 语音会话已关闭
chat-voice-duplex-connect = 连接语音
chat-voice-duplex-connected = 语音已连接
chat-voice-duplex-disabled = 语音已禁用
chat-voice-duplex-error = 语音错误
chat-voice-duplex-fallback = 回退到文本
chat-voice-duplex-live = 实时语音
chat-voice-duplex-lost = 连接已断开
chat-voice-duplex-timeout = 语音会话超时
chat-voice-duplex-unavailable = 语音不可用
chat-voice-mic-failed = 麦克风不可用
chat-web-title = 网页搜索
voice-mode-connecting = 连接中...
voice-mode-fallback-idle = 空闲
voice-mode-fallback-listening = 正在聆听
voice-mode-fallback-speaking = 正在说话
voice-mode-fallback-thinking = 正在思考
voice-mode-live-listening = 正在聆听
voice-mode-live-ready = 就绪
voice-mode-live-speaking = 正在说话

# gbgov assistant parity: busy-send and actionable engine refusals (#2563)
chat-busy-send-head = 回答仍在生成中
chat-busy-send-text = 请等待回答完成，或停止当前回答并立即发送你的消息。
chat-busy-send-wait = 继续等待
chat-busy-send-stop = 停止并发送
chat-engine-error-not-linked = 你的 %label 账户尚未连接。请选择其他模型，或在设置中连接账户。
chat-engine-error-switch-off = 此对话中需要打开 %label 的“代理”开关。
chat-engine-error-unavailable = 此计算机上无法使用订阅代理。请选择其他模型。
chat-engine-error-model-unavailable = 模型 %model 在 %label 上不可用。请选择其他模型。
chat-engine-error-workspace-failed = 无法启动代理的虚拟机。请检查其状态后重试。
chat-engine-error-account-model-off = 模型 %model 未对 %label 启用。请选择其他模型。
chat-engine-error-free-unavailable = 免费模型当前不可用。请稍后重试或选择其他模型。
chat-engine-error-limit-reached = 你已达到 %label 套餐的使用上限。%when 请选择其他模型。
chat-engine-error-unsafe-version = %label（%version）版本因在操作前未请求许可而被阻止。请选择其他模型。
chat-engine-error-choose-model = 选择其他模型
chat-engine-error-back-at = 将于 %when 恢复。

# #3007 — region name for the chat composer
chat-message-composer = 消息输入区

# -----------------------------------------------------------------------------
# Connect a provider from the conversation (#3289)
# -----------------------------------------------------------------------------
chat-connect-title = 连接一个集成
chat-connect-title-name = 连接 { $name }
chat-connect-loading = 正在加载该提供方的字段…
chat-connect-unsupported = 该提供方暂时无法在聊天中连接。请打开“集成”应用进行设置。
chat-connect-no-workspace = 尚无包含活动机器人的工作区，凭据无处保存。
chat-connect-unavailable = 集成目录没有响应。请打开“集成”应用继续。
chat-connect-invalid = 数值被拒绝。请检查各字段后重试。
chat-connect-expired = 会话已过期。请重新登录后重试。
chat-connect-forbidden = 此工作区不允许连接该提供方。
chat-connect-exists = 该提供方已连接。
chat-connect-vault = 凭据保管库不可用。未保存任何内容；请稍后重试。
chat-connect-missing = 请填写：{ $list }
chat-connect-storing = 正在保存凭据…
chat-connect-display-name = { $name } 连接
chat-connect-failed = 无法创建连接。请重试。
chat-connect-submit = 安全连接
chat-connect-submit-done = 已连接
chat-connect-done = 已连接。连接 { $id } 已就绪。
chat-connect-done-plain = 已连接并就绪。
chat-connect-oauth = 该提供方通过其自己的授权页面连接；此处不输入密钥。
chat-connect-authorize = 授权 { $name }
chat-connect-cancel = 取消
chat-connect-cancelled = 连接设置已取消。未保存任何内容。
chat-connect-forbidden-role = 你的角色（{ $role }）无法在此工作区连接集成。请联系管理员。
chat-connect-verifying = 正在验证连接…
chat-connect-verified = 已创建连接。上次测试状态：{ $status }。
chat-connect-verify-failed = 验证失败（{ $status }）。未保留任何内容；请重试。
chat-connect-verify-unavailable = 已创建连接，但无法运行验证。请在聊天中继续。
chat-connect-unverified = 未验证
chat-connect-continue = { $name } 连接已就绪（验证：{ $status }）。继续我的原始请求：{ $request }
chat-connect-continue-plain = { $name } 连接已就绪（验证：{ $status }）。继续下一步。
chat-connected-status = 已连接

# #3228 — conversational AutoTask draft consent card (chat-goals.js).
chat-autotask-draft-title = AutoTask 草稿
chat-autotask-draft-goal = 绑定到
chat-autotask-draft-program = 程序源码
chat-autotask-draft-actions = 草稿操作
chat-autotask-draft-approve = 批准
chat-autotask-draft-edit = 编辑
chat-autotask-draft-discard = 丢弃
chat-autotask-draft-save = 更新草稿
chat-autotask-draft-cancel-edit = 取消编辑
chat-autotask-draft-editor-hint = 编辑程序；保存后会生成新草稿。
chat-autotask-draft-edit-hint = 新草稿。再次批准即可绑定。
chat-autotask-draft-approved = 程序已批准并绑定。首次检查点已安排。
chat-autotask-draft-saved = 程序已批准并保存。
chat-autotask-draft-discarded = 草稿已丢弃。未保存任何内容。
chat-autotask-draft-expired = 此草稿已过期。批准前请先请求新草稿。
chat-autotask-draft-bound = 此关键结果已有正在运行的 AutoTask。
chat-autotask-draft-refused = 程序被拒绝：无法解析。
chat-autotask-draft-forbidden = 您无权将程序绑定到此关键结果。
chat-autotask-draft-repo-required = 此机器人没有仓库，因此无法提交程序。
chat-autotask-draft-failed = 无法发送批准。请重试。
chat-autotask-draft-open-runs = 打开“运行”标签页
chat-drive-parity-share-link-title = 分享链接
chat-drive-parity-copy-link = 复制链接

# -----------------------------------------------------------------------------
# OAuth return banner (#3289): provider connection outcome
# -----------------------------------------------------------------------------
chat-oauth-connected = 提供商已成功连接。
chat-oauth-not-completed = 提供商连接未完成。
chat-oauth-retry = 重试

# #3465 — 将当前选择交给聊天，不自动发送，也不丢失草稿
selection-context-label = { $app } · { $type } · { $title }
selection-context-remove = 移除上下文
selection-context-announce = 已添加上下文：{ $title }。你的草稿已保留。
selection-context-cleared = 已移除上下文。
selection-prefill-line = [上下文：{ $app } · { $type } · { $title } · #{ $id }]
selection-type-text = 文本
selection-type-item = 项目

# #3490 — ask about a message without losing the draft
chat-ask-about = 询问此消息
chat-ask-about-context = 关于 {author}：“{excerpt}”
chat-ask-about-unavailable = 此消息已不可用。
chat-ask-about-audience = 受众：{audience}
chat-ask-about-jump = 跳回消息
chat-ask-about-remove = 移除引用
chat-ask-about-insert = 插入问题
chat-ask-about-removed = 已移除引用。
chat-ask-about-added = 已添加引用。你的草稿已保留。
chat-ask-about-reply = 已添加回复引用。你的草稿已保留。
chat-ask-about-question = 这条消息是什么意思？

chat-ask-about-notes-included = Speaker notes included
chat-ask-about-notes-remove = Remove speaker notes
chat-ask-about-notes-remove-short = Remove
chat-ask-about-notes-removed = Speaker notes removed.
chat-ask-about-notes-added = Speaker notes added to the draft. Nothing is sent.
chat-reply = 回复
chat-you = 你
chat-assistant = 助手
chat-this-conversation = 此对话
chat-message = 消息
chat-ask-about-notes-label = Speaker notes (private draft):
chat-controls-web-hint = 使用网络搜索获取最新信息

# #3707 — 聊天回复选项
chat-controls-options = 选项
chat-controls-summary-web = 网页
chat-controls-summary-agent = 代理
chat-controls-summary-live = 实时
chat-controls-summary-fast = 快速
chat-controls-model-section = 模型与目标
chat-controls-model-change = 更改模型
chat-controls-model-unknown = 模型未加载
chat-controls-response-section = 回复设置
chat-controls-web-label = 网页搜索
chat-controls-agent-label = 代理（虚拟机）
chat-controls-agent-hint = 允许在工作区/虚拟机中执行
chat-controls-live-label = 实时生成
chat-controls-live-hint = 通过界面提示在应用（文档/画布）中生成
chat-controls-media-label = 媒体类型
chat-controls-media-hint = 所需的输出/产物
chat-controls-usage-section = 用量与速度
chat-controls-tools-section = 更多工具

# Chat header / app chrome (#3987)
chat-conversation-untitled = 无标题对话
chat-conversation-active = 当前对话：{ $title }
chat-conversation-clear = 清除上下文
chat-conversation-cleared = 对话上下文已清除
chat-conversation-copy-link = 复制链接
chat-conversation-delete = 删除
chat-conversation-delete-confirm = 删除此对话？
chat-conversation-delete-failed = 删除对话失败
chat-conversation-delete-title = 删除对话
chat-conversation-delete-unavailable = 确认对话框不可用
chat-conversation-deleted = 对话已删除
chat-conversation-export-json = 导出记录 (.json)
chat-conversation-export-md = 导出记录 (.md)
chat-conversation-exported = 对话已导出
chat-conversation-link-copied = 对话链接已复制
chat-conversation-link-copy-failed = 复制链接失败
chat-conversation-menu = 对话菜单
chat-conversation-rename = 重命名
chat-conversation-rename-failed = 重命名对话失败
chat-conversation-renamed = 对话已重命名
chat-conversation-title = 对话标题
chat-parity-where-browser = 浏览器插件 · 免费 AI
chat-parity-sub-browser = 已配对的浏览器插件
chat-parity-browser-title = 浏览器插件 · 免费 AI
chat-parity-browser-desc = 浏览器插件连接您的免费提供商；凭据保留在浏览器中，提示仅发送到您选择的提供商。
chat-parity-browser-connected = 浏览器插件已连接。
chat-parity-browser-unpaired = 此账户未连接浏览器插件。
chat-parity-browser-connect = 打开 设置 → AI 账户
chat-parity-browser-no-models = 浏览器插件未宣布任何已启用的提供商或模型。
chat-parity-browser-use = 在聊天中使用
chat-parity-browser-used = 聊天现在使用浏览器插件模型 {model}。
chat-parity-browser-error = 无法检查浏览器插件：{error}
chat-parity-browser-auto = 自动（插件选择）
chat-parity-need-browser = 已配对并启用了提供商的 General Bots 浏览器插件
chat-parity-go-browser = 发送到浏览器插件中启用的提供商

# #4302 — deterministic Tasks deadline chat turns.
tasks-chat-no-date = No deadline
tasks-chat-read-only = Read-only: 0 sends, 0 writes, 0 AutoTask executions.
tasks-chat-status-title = Overdue tasks ({count}) — {scope}
tasks-chat-status-empty = No matching tasks.
tasks-chat-open-task = Open task
tasks-chat-has-more = More tasks exist; narrow the scope to see the rest.
tasks-chat-ambiguous-project = More than one project matches ({names}). Which project should I use? No change was made.
tasks-chat-scope-required = Select a task, project or owner before listing deadlines. I will not default to the whole branch. No change was made.
tasks-chat-scope-mine = my tasks
tasks-chat-scope-project = project tasks
tasks-chat-ambiguous-task = Several tasks match that title ({count}). Select or name the task by ID; nothing was changed.
tasks-chat-select-task = Select a task first (or include its task ID). No follow-up policy or transfer was created.
tasks-chat-preview-title = Follow-up preview — no message sent yet
tasks-chat-preview-owner = Affected owner: {owner}
tasks-chat-unassigned = unassigned
tasks-chat-preview-mode = Mode: {mode} (no transfer)
tasks-chat-preview-timezone = Time zone: {timezone}
tasks-chat-preview-grace = Grace period: {minutes} minutes
tasks-chat-preview-escalation = Escalation path: {path}
tasks-chat-preview-no-escalation = owner, then lead review
tasks-chat-preview-stop = Stop date: {stop}
tasks-chat-preview-no-expiry = until paused or cancelled
tasks-chat-preview-stats = Preview writes: {writes}; sends: {sends}
tasks-chat-preview-actions = Reply "aprovar" to approve this preview, "cancelar" to discard it, or "pausar" to pause later. Approval schedules at most one follow-up for this preview.
tasks-chat-redistribute-title = Redistribution preview — nothing transferred
tasks-chat-redistribute-questions = Unresolved conditions: which task/scope, the backup candidate, and whether a transfer is allowed. Default rule: follow up the current owner first; no automatic transfer without explicit approval.
tasks-chat-redistribute-rule = Proposed rule: trigger {trigger}; grace {grace} business day(s); transfer mode {mode}.
tasks-chat-redistribute-result = Proposed owner: {owner}; eligible backups: {count}; requires approval: {approval}; capacity before → after: {before} → {after}; writes: {writes}; transfers: {transfers}
tasks-chat-none = none
tasks-chat-yes = yes
tasks-chat-no = no
tasks-chat-paused = Follow-up paused. Pending sends are suppressed and the pause is visible in Tasks. No transfer was executed.
tasks-chat-no-preview = No follow-up preview is waiting for approval. No change was made.
tasks-chat-already-approved = This preview is already approved with the same request ID; no duplicate follow-up was scheduled.
tasks-chat-approved = Follow-up policy approved (status: {status}, mode: {mode}). Only this one follow-up rule is bound to request {request}. Confirmed by the service; no transfer was executed.
tasks-chat-cancelled-preview = Preview cancelled. No policy was approved, no message was sent and no transfer was made.
tasks-chat-not-handled = I can list overdue/due-soon tasks read-only, preview a follow-up, or preview redistribution. No change was made.
tasks-chat-failed = The task service did not confirm the operation ({detail}). No success is claimed and nothing was changed.
tasks-chat-working = Checking Tasks…

# #3680 work item / narrow / review strings
chat-conversation-search-label = 搜索对话
chat-conversation-search-placeholder = 搜索对话…
chat-conversation-search-loading = 正在搜索对话…
chat-conversation-search-empty = 没有与“{query}”匹配的对话
chat-conversation-search-failed = 对话搜索失败
chat-conversation-search-open = 打开对话：{title}

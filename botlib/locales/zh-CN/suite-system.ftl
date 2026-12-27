# System and developer apps (about, editor, monitoring, plugins, recycle, terminal) — #2093

about-all-features-enabled = 所有已编译的功能均已启用
about-architecture = 架构
about-architecture-desc = 基于 Rust 的高性能服务器,配备 HTMX 驱动的响应式界面
about-built-with = 用 ❤️ 构建
about-cache = 缓存
about-compiled-features = 已编译功能
about-compiled-features-desc = 此构建包含的功能
about-copyright = © 2026 General Bots. 保留所有权利。
about-database = 数据库
about-dependency-tree = 功能依赖树
about-dependency-tree-desc = 各功能之间的相互关系
about-disabled-features = 未编译 / 已禁用
about-disabled-features-desc = 未包含或在配置中已禁用的功能
about-documentation = 文档
about-documentation-link = 文档
about-enabled-apps = 已启用应用
about-enabled-apps-desc = 此实例中处于活动状态的应用程序
about-feature-matrix = 功能矩阵
about-github = GitHub
about-license = 许可证
about-licenses-link = 第三方许可证
about-licenses-title = 第三方许可证
about-licenses-desc = General Bots 随附的所有组件的许可证及源代码链接。
about-licenses-path = 安装位置
about-licenses-notice-title = 声明
about-licenses-record-title = 组件记录
about-licenses-loading = 正在加载许可证记录...
about-licenses-unavailable = 此版本中不提供许可证记录。
# #2978 — public third-party licensing disclosure
about-disclosure-title = 第三方许可披露
about-disclosure-otterio = OtterIO 采用 Apache-2.0 许可；Drive 将其用作自托管对象存储。
about-disclosure-others = Zitadel 采用 AGPL-3.0-only 许可；其发布方也提供商业许可选项。
about-disclosure-signing = 第三方二进制文件可以嵌入已签名的应用程序而无需由我们签名——我们的情况正是如此。
about-modular = 模块化设计
about-modular-desc = 按功能编译,以最小化二进制体积和资源占用
about-multi-agent = 多智能体 AI
about-multi-agent-desc = 具有专业角色的协作式 AI 智能体,用于复杂任务自动化
about-platform = 平台
about-resources = 资源
about-security = 企业级安全
about-security-desc = RBAC、符合 SOC 2、多租户架构
about-system-info = 系统信息
about-tagline = AI 操作系统
about-vector-db = 向量数据库
about-version = 版本
editor-column-number = 列 { $number }
editor-magic-apply = 应用更改
editor-magic-connection-error = 连接 AI 服务时出错。
editor-magic-default-explanation = 改进了代码结构和模式。
editor-magic-failed = 分析失败。请重试。
editor-magic-no-suggestions = 您的代码看起来不错!目前没有建议。
editor-magic-suggested-improvements = 建议的改进:
editor-save-failed = 保存失败
editor-saved = 文件已保存
monitoring-auto-refresh = 自动刷新
monitoring-export = 导出
monitoring-loading-data = 正在加载监控数据...
monitoring-nav-alerts = 警报
monitoring-nav-dashboard = 仪表板
monitoring-nav-health = 健康状态
monitoring-nav-logs = 日志
monitoring-nav-metrics = 指标
monitoring-nav-monitoring = 监控
monitoring-prometheus = Prometheus 指标
monitoring-range-15m = 最近 15 分钟
monitoring-range-1h = 最近 1 小时
monitoring-range-24h = 最近 24 小时
monitoring-range-30d = 最近 30 天
monitoring-range-6h = 最近 6 小时
monitoring-range-7d = 最近 7 天
monitoring-refresh = 刷新
monitoring-requests = 请求
monitoring-service-unavailable = 服务不可用
monitoring-system-operational = 所有系统运行正常
plugins-loading = 正在加载插件...
plugins-title = 插件管理器
plugins-upload-manifest = 上传清单
recycle-deleted-at = 删除时间
recycle-empty-confirm = 永久删除回收站中的所有项目?
recycle-empty-state = 回收站为空。🎉
recycle-empty-trash = 🗑 清空回收站
recycle-preview-failed = 无法检查还原位置。请刷新后重试。
recycle-load-failed = 无法加载回收站。
recycle-retry-load = 重试
recycle-refresh = ↻ 刷新
recycle-restore = 恢复
recycle-empty-cancel = 取消
recycle-empty-cancelled = 已取消清空回收站。未删除任何内容。
recycle-empty-confirm-many = 从回收站永久删除 { $count } 个项目？倒计时结束前不会删除任何内容。
recycle-empty-confirm-one = 永久删除此项目？倒计时结束前不会删除任何内容。
recycle-empty-countdown = 尚未删除任何内容。将在 { $seconds } 秒后清空…
recycle-empty-dismiss = 关闭
recycle-empty-done = 已永久删除 { $count } 个项目。
recycle-empty-nothing = 没有可删除的内容。
recycle-empty-now = 立即删除
recycle-empty-partial = { $count } 个项目无法删除，仍保留在回收站中。
recycle-empty-progress = 正在删除第 { $done } 个，共 { $total } 个…
recycle-empty-retry = 重试 { $count } 个失败项
recycle-empty-stopped = 已停止。回收站中还剩 { $remaining } 个项目。
recycle-restore-conflict = 还原“{ $name }”将替换 { $path } 中的当前项目。被替换的版本会保留在文件历史中。
recycle-restore-conflict-badge = 替换现有项目
recycle-restore-conflict-folder = 将“{ $name }”还原到 { $path } 会替换同名文件。被替换的版本会保留在文件历史中。
recycle-restore-confirm = 将“{ $name }”还原到 { $path }？
recycle-restore-to = 还原到：{ $path }
recycle-restored = 文件已还原。
recycle-title = 回收站
terminal-clear = 清除
terminal-connected = 已连接
terminal-connecting = 正在连接...
terminal-context-changed = 项目已更改 — 请选择重新连接。
terminal-disconnected = 已断开
terminal-error-agent-vm-unavailable = 终端需要智能体 VM,但此构建中不可用。
terminal-error-api-missing = 此构建中终端不可用(终端 API 未编译)。
terminal-error-desktop-build = 终端需要智能体 VM,但此桌面版中不可用。
terminal-error-forbidden = 终端无法访问工作区 VM。请检查 Incus 权限。
terminal-error-incus-unavailable = 终端需要 Incus,但此机器上未安装或不可用。
terminal-error-no-workspace-vm = 没有正在运行的工作区 VM。请在聊天中发送消息以启动工作区,然后重新打开终端。
terminal-error-unavailable = 此构建中终端不可用。
terminal-error-unavailable-detail = 终端不可用
terminal-error-vm-stopped = 您的工作区 VM 未运行。请在聊天中发送消息以启动它,然后重新打开终端。
terminal-find = 查找
terminal-find-shortcut = 查找 (Ctrl+Shift+F)
terminal-help-action = 终端 { $action }
terminal-help-new-tab = 打开新的终端标签页 (Ctrl+T)
terminal-help-vm = 为此 shell 选择工作区或项目 VM
terminal-hint-chat-still-works = 聊天和文件输出仍然可用;终端需要桌面版的智能体 VM。
terminal-hint-no-workspace-vm = 您的账户没有可用的工作区 VM。
terminal-hint-start-vm = 请在聊天中发送消息以启动工作区 VM,然后重新打开终端。
terminal-metric-size = 大小
terminal-metric-size-title = 终端大小(列 x 行)
terminal-metric-tabs = 标签页
terminal-metric-tabs-title = 已打开的终端标签页
terminal-metric-ws-title = 终端 WebSocket 状态
terminal-new-tab = 新建标签页
terminal-no-vm = 无 VM
terminal-ready = 就绪
terminal-reconnecting = 连接已关闭。3 秒后重新连接…
terminal-resolving-vm = 正在解析 VM…
terminal-vm-resolution-timeout = 未能加载 VM 详细信息。请选择“重新连接”后重试。
terminal-service-unavailable = 服务不可用
terminal-start-failed = 启动终端失败
terminal-switching-vm = 正在切换 VM — 新 shell
terminal-transport-connected = 传输已连接;正在等待 VM shell…
terminal-tab-label = 终端 { $number }
terminal-unavailable = 不可用
terminal-vm-label = VM:
terminal-vm-loading = 正在加载 VM…
terminal-vm-picker-title = 工作区或项目 VM 内的 shell
terminal-vm-workspace = 工作区 VM
terminal-ws-connected = 已连接
terminal-ws-disconnected = 已断开
terminal-ws-error = 错误
terminal-ws-timeout = 超时
monitoring-logs-search-label = 搜索
monitoring-logs-search-placeholder = 搜索日志...
monitoring-logs-service = 服务
monitoring-logs-all-services = 所有服务
monitoring-logs-time-range = 时间范围
monitoring-logs-live = 实时
monitoring-logs-fatal = 致命
monitoring-logs-pause = 暂停
monitoring-logs-clear = 清除
monitoring-logs-download = 下载
monitoring-logs-total = 总计
monitoring-logs-waiting = 正在等待日志...
monitoring-logs-placeholder-hint = 日志将在此处实时显示
monitoring-alerts-all-severities = 所有严重级别
monitoring-alerts-critical = 严重
monitoring-alerts-warning = 警告
monitoring-alerts-info = 信息
monitoring-alerts-all-status = 所有状态
monitoring-alerts-firing = 触发中
monitoring-alerts-pending = 待处理
monitoring-alerts-acknowledged = 已确认
monitoring-alerts-no-active = 没有活动警报
monitoring-alerts-all-normal = 所有系统运行正常
monitoring-alerts-all-rules = 所有规则
monitoring-alerts-enabled = 已启用
monitoring-alerts-disabled = 已禁用
monitoring-alerts-all-categories = 所有类别
monitoring-alerts-all-outcomes = 所有结果
monitoring-alerts-resolved-state = 已解决
monitoring-alerts-expired = 已过期
monitoring-alerts-loading-history = 正在加载历史记录...


# semantic i18n key (#2542)
monitoring-active-alerts-section = 活动告警

# semantic i18n key (#2542)
monitoring-search-alerts = 搜索告警...

# semantic i18n key (#2542)
monitoring-alert-rules-section = 告警规则

# semantic i18n key (#2542)
monitoring-alert-history-section = 告警历史

# semantic i18n key (#2542)
monitoring-loading-rules = 正在加载规则...

# semantic i18n key (#2542)
monitoring-search-services = 搜索服务...

# semantic i18n key (#2542)
monitoring-service-status-list = 服务状态列表

# semantic i18n key (#2542)
monitoring-health-check-endpoints = 健康检查端点

# semantic i18n key (#2542)
monitoring-search-metrics = 搜索指标...

# semantic i18n key (#2542)
monitoring-all-metrics = 所有指标


# semantic i18n key (#2542)
monitoring-metric-name = 指标名称
monitoring-metric-type = 类型
monitoring-metric-value = 值
monitoring-metric-category = 类别
monitoring-metric-description = 描述
monitoring-metric-actions = 操作
monitoring-metrics-loading = 正在加载指标...

# semantic i18n key (#2542)
monitoring-loading-services = 正在加载服务...

# semantic i18n key (#2542)
system-versions-title = 系统版本

# semantic i18n key (#2542)
system-versions-desc = 组件版本和更新可用性

# semantic i18n key (#2542)
system-versions-loading = 正在加载版本信息...

# semantic i18n key (#2542)
monitoring-log-details = 日志详情

# semantic i18n key (#2542)
monitoring-scroll-to-top = 滚动到顶部

# semantic i18n key (#2542)
monitoring-scroll-to-bottom-auto = 滚动到底部（自动滚动）

# semantic i18n key (#2542)
monitoring-log-stream = 日志流

# semantic i18n key (#2542)
monitoring-log-level-info-badge = INFO

# semantic i18n key (#2542)
monitoring-log-service-placeholder = 服务名称

# semantic i18n key (#2542)
monitoring-log-message-placeholder = 日志消息内容显示在此处

# semantic i18n key (#2542)
monitoring-all-status-filter = 所有状态

# semantic i18n key (#2542)
monitoring-service-details = 服务详情

# semantic i18n key (#2542)
monitoring-service-name-label = 服务名称

# semantic i18n key (#2542)
monitoring-service-description-placeholder = 服务描述显示在此处

# semantic i18n key (#2542)
monitoring-cpu-usage = CPU 使用率

# semantic i18n key (#2542)
monitoring-cores-detail = -- 核心 @ -- GHz

# semantic i18n key (#2542)
monitoring-memory-usage = 内存使用率

# semantic i18n key (#2542)
monitoring-gb-detail = -- GB / -- GB

# semantic i18n key (#2542)
monitoring-disk-usage = 磁盘使用率

# semantic i18n key (#2542)
monitoring-network-io = 网络 I/O

# semantic i18n key (#2542)
monitoring-connections-active = -- 个活动连接

# semantic i18n key (#2542)
monitoring-last-sync-placeholder = 上次同步：--

# semantic i18n key (#2542)
monitoring-avg-latency = 平均延迟

# semantic i18n key (#2542)
monitoring-active-users = 活跃用户

# semantic i18n key (#2542)
monitoring-request-rate = 请求率

# semantic i18n key (#2542)
monitoring-chart-type-line = 折线

# semantic i18n key (#2542)
monitoring-chart-type-area = 面积

# semantic i18n key (#2542)
editor-save-as = 另存为

# semantic i18n key (#2542)
editor-undo = ↩️ 撤销

# semantic i18n key (#2542)
editor-redo = ↪️ 重做

# semantic i18n key (#2542)
editor-magic = ✨ 魔法

# semantic i18n key (#2542)
editor-add-column = ➕ 列

# semantic i18n key (#2542)
editor-ai-improvements-title = ✨ AI 改进

# semantic i18n key (#2542)
editor-analyzing-code = 正在分析代码...

# semantic i18n key (#2542)
editor-files-header = 文件

# semantic i18n key (#2542)
editor-no-project-selected = 未选择项目。

# semantic i18n key (#2542)
editor-plain-text = 📄 纯文本

# semantic i18n key (#2542)
editor-ln-col-initial = 第1行，第1列

# semantic i18n key (#2542)
editor-loading = 正在加载编辑器…

# semantic i18n key (#2542)
editor-unavailable = 编辑器不可用

# semantic i18n key (#2542)
monitoring-all-health-checks-passing = 所有健康检查均已通过

# semantic i18n key (#2542)
monitoring-uptime-30-days = 正常运行时间（30 天）

# semantic i18n key (#2542)
monitoring-last-incident = 上次事件

# semantic i18n key (#2542)
monitoring-avg-response-time = 平均响应时间

# semantic i18n key (#2542)
monitoring-last-check = 上次检查

# semantic i18n key (#2542)
monitoring-dependency-openai-api = OpenAI API

# semantic i18n key (#2542)
monitoring-dependency-openai-url = api.openai.com

# semantic i18n key (#2542)
monitoring-dependency-whatsapp-api = WhatsApp Business API

# semantic i18n key (#2542)
monitoring-dependency-whatsapp-url = graph.facebook.com

# semantic i18n key (#2542)
monitoring-dependency-email-service = 邮件服务

# semantic i18n key (#2542)
monitoring-dependency-email-url = smtp.sendgrid.net

# semantic i18n key (#2542)
monitoring-no-recent-incidents = 近期无事件

# semantic i18n key (#2542)
monitoring-system-stable = 系统一直保持稳定

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
plugins-state-empty-title = 未安装插件
plugins-state-empty-desc = 插件为这个机器人添加工具和渠道。上传清单即可安装。
plugins-state-empty-action = 上传清单

# #2328 — plugin upload error states
plugins-upload-failed = 上传失败
plugins-upload-bad-response = 上传响应无效

# --- #2921 missing keys added to every locale catalogue ---
about-dependency-tree-missing = 依赖关系树不可用

# -----------------------------------------------------------------------------
# Editor toolbar
# -----------------------------------------------------------------------------
editor-save = 保存

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
about-version-unavailable = 版本不可用 — 服务未提供版本信息。
about-built-date = 构建于 { $date }
about-commit = 提交 { $hash }

# #3383 plugin lifecycle · #3385 telemetry provenance
plugins-signing-missing-title = 未配置插件签名
plugins-signing-missing-desc = 在服务器拥有签名密钥之前，上传和启用/停用更改都会被阻止。请在本地生成密钥并在启动 botserver 前设置：
plugins-signing-missing-note = 请将密钥保存在环境变量或密钥库中，切勿提交到仓库。
plugins-status-enabled = 已启用
plugins-status-disabled = 已停用
plugins-meta-auth = 认证
plugins-meta-functions = 函数
plugins-meta-permissions = 权限
plugins-functions-title = 公开函数
plugins-action-enable = 启用
plugins-action-disable = 停用
plugins-action-remove = 移除
plugins-usage-title = 运行时使用情况
plugins-usage-calls = 启动以来调用次数
plugins-usage-last-call = 最后调用
plugins-usage-last-error = 最后错误
plugins-usage-bots = 机器人
plugins-usage-functions = 已调用函数
plugins-usage-unused = 已安装并签名，服务器启动以来没有调用
plugins-usage-unknown = 未知 — 未在此服务器进程中注册
plugins-toggle-failed = 无法更改插件状态
plugins-remove-failed = 无法移除插件
plugins-signing-required = 服务器未配置插件签名
plugins-toggle-done = 插件状态已保存
plugins-remove-done = 插件已移除
plugins-action-reload = 重新加载
plugins-reload-done = 插件注册表已重新加载
plugins-reload-failed = 无法重新加载插件注册表
plugins-reload-unsupported = 此版本无法重新发现插件
plugins-audit-title = 最近操作
monitoring-telemetry-waiting = 正在等待遥测…
monitoring-telemetry-live = 实时遥测
monitoring-telemetry-stale = 已过期 — 显示最后的样本
monitoring-telemetry-offline = 遥测不可用
monitoring-telemetry-unknown = 尚无样本
monitoring-telemetry-retry = 重试
monitoring-telemetry-updated = 更新时间
monitoring-telemetry-no-traffic = 未记录实时流量
monitoring-telemetry-sessions = 活动会话
monitoring-telemetry-messages = 消息
monitoring-telemetry-avg-response = 平均响应
monitoring-telemetry-cpu = CPU
monitoring-telemetry-memory = 内存
monitoring-telemetry-disk = 磁盘
monitoring-telemetry-gpu = GPU
monitoring-telemetry-running = 运行中
monitoring-telemetry-stopped = 已停止
monitoring-telemetry-stale-label = 已过期
monitoring-telemetry-never = 从不
monitoring-telemetry-probe = 探测
monitoring-telemetry-not-probed = 未探测
monitoring-telemetry-view-title = 实时系统视图
plugins-install-done = 插件已安装
plugins-runtime-title = 运行时注册表
plugins-usage-last-success = 最后成功
monitoring-telemetry-window = 新鲜度窗口
monitoring-tile-title = 读取历史
monitoring-tile-open = 打开读取历史
monitoring-tile-close = 关闭读取历史
monitoring-tile-summary = 摘要
monitoring-tile-readings = 读取
monitoring-tile-transitions = 状态变化
monitoring-tile-trace = 来源追踪
monitoring-tile-count = 读取
monitoring-tile-min = 最小值
monitoring-tile-max = 最大值
monitoring-tile-avg = 平均值
monitoring-tile-window = 窗口
monitoring-tile-empty = 尚无读取记录
monitoring-tile-none = 此窗口内没有状态变化
monitoring-tile-unavailable = 此图块没有探针支持
monitoring-tile-load-failed = 无法加载读取历史
monitoring-tile-action-retry = 立即重试
monitoring-tile-action-logs = 打开服务日志
monitoring-tile-action-diagnostics = 打开诊断
monitoring-tile-status-live = 实时
monitoring-tile-status-stale = 已过期
monitoring-tile-status-unknown = 未知
monitoring-tile-status-offline = 离线
monitoring-tile-status-sampled = 已采样
monitoring-tile-stage-observe = 已观测
monitoring-tile-stage-classify = 已分类
monitoring-tile-stage-error = 错误
monitoring-tile-stage-history = 历史
monitoring-tile-stage-scope = 范围
monitoring-tile-stage-next = 下一步

# #3491-#3495: terminal find/tabs, preview siblings, memory review,
# explorer destination preview/undo and editor change navigation.
terminal-tabs-label = 终端会话
terminal-toolbar-label = 终端操作
terminal-toolbar-hint = Ctrl+T 新建 · Ctrl+PageDown 下一个会话 · Ctrl+F 查找 · Esc 关闭
terminal-new-tab-shortcut = 新建终端 (Ctrl+T)
terminal-close-tab = 关闭标签页
terminal-close-tab-confirm-title = 关闭终端标签页
terminal-close-tab-confirm = 关闭此标签页并结束 shell 会话吗？输出将被丢弃。
terminal-title = 终端
terminal-ask-assistant = 询问助手
terminal-ask-question = 此终端工具栏有什么作用？
terminal-find-title = 查找输出 (Ctrl+F)
terminal-find-placeholder = 在输出中查找
terminal-find-prev = 上一个匹配 (Shift+F3)
terminal-find-next = 下一个匹配 (F3)
terminal-find-close = 关闭查找 (Esc)
terminal-find-none = 无匹配
terminal-return-live = 返回实时输出
terminal-new-lines = { $count } 条新内容
terminal-disconnect = 断开连接
terminal-disconnect-shortcut = 断开此标签页 (Ctrl+Shift+D)
terminal-reconnect = 重新连接
terminal-disconnected-hint = 已断开。输入已禁用；选择“重新连接”以启动新 shell。
terminal-reconnect-new-shell = 正在启动新 shell — 不会重新发送之前的命令。
terminal-state-connected = 已连接
terminal-state-connecting = 连接中
terminal-state-disconnected = 已断开
terminal-state-unavailable = 不可用
terminal-state-error = 错误
terminal-unavailable-agent-vm = Terminal requires the agent VM, which is not available in this build.
terminal-unavailable-incus = Terminal needs Incus, but it is not available on this machine.
terminal-unavailable-forbidden = The terminal cannot access the workspace VM. Check the Incus permissions.
terminal-unavailable-build = Terminal is not available in this build.
terminal-error-http = Request failed ({ $status })
terminal-error-resolve-vm = Could not resolve your VM. Please try again.
terminal-connecting-to = Connecting to VM { $vm }…
terminal-session-failed = Terminal session failed — { $error }
terminal-connected-to = Connected to VM terminal ({ $vm })
terminal-container-line = Container: { $vm }
terminal-error-line = Error: { $message }
terminal-connection-error = Connection error.
terminal-library-missing = Terminal library not found.
terminal-context-no-vm = 此项目没有 { $env } 虚拟机。请使用“运行”启动它，然后重新打开终端。
terminal-context-vm-failed = 此项目的 { $env } 虚拟机启动失败。请使用“运行”重试，然后重新打开终端。
terminal-context-vm-stopped = 此项目的 { $env } 虚拟机已停止。请使用“运行”启动它，然后重新打开终端。
terminal-context-vm-not-running = 此项目的 { $env } 虚拟机未在运行（{ $status }）。请使用“运行”启动它，然后重新打开终端。
terminal-context-vm-unavailable = 此项目的 { $env } 虚拟机提供程序不可用。请使用“运行”恢复它，然后重新打开终端。
terminal-context-vm-busy = 此项目的虚拟机操作已在进行中。请在完成后重试。
terminal-context-forbidden = 您无权访问此项目的 { $env } 虚拟机。
terminal-context-lookup-failed = 无法验证此项目的 { $env } 虚拟机。请使用“运行”启动它，或重试。
terminal-shell-attach-failed = 无法连接到虚拟机 shell（退出码 { $code }）。请使用“运行”启动虚拟机，然后选择“重新连接”。
terminal-shell-exited = 终端 shell 已退出（代码 { $code }）。请选择“重新连接”以启动新的 shell。
terminal-vm-unavailable = 工作区虚拟机不可用。请使用“运行”启动它，然后选择“重新连接”。
terminal-vm-busy = 虚拟机操作已在进行中。请在完成后重试。
editor-unsaved-changes = 未保存的更改
editor-close-file = 关闭文件
editor-change-count = 已更改 { $count } 行
editor-change-line = 第 { $line } 行
editor-change-index = 第 { $index } 处更改，共 { $count } 处
editor-no-changes = 无更改
editor-previous-change = 上一处更改
editor-next-change = 下一处更改
editor-compare = 比较
editor-compare-title = 已保存版本与当前缓冲区
editor-conflict-title = 磁盘上的文件已更改
editor-disk-version = 已保存到磁盘
editor-my-version = 你的版本
editor-use-disk = 使用磁盘版本
editor-keep-mine = 保留我的版本
editor-decide-later = 稍后决定
editor-changed-files = 已更改的文件
editor-save-before-close = 关闭此文件前请保存或放弃更改。
editor-concurrent-change = 此文件已在磁盘上更改。保存前请比较两个版本。
editor-file-load-failed = 无法打开 { $path }。
editor-file-saved = 已保存。
editor-save-failed-inline = 保存失败：{ $error }。草稿已保留。
editor-save-timeout = 保存超时。
editor-save-invalid-response = 服务器未确认保存。
editor-ask-assistant = 询问助手
editor-ask-question = 解释此更改。
editor-use-change-context = 使用路径和行范围作为上下文
editor-ask-context-line = { $path } · line { $line }
editor-ask-context-range = { $path } · lines { $start }-{ $end }
editor-project-load-failed = 无法加载项目工作区。
editor-workspace-empty = 工作区为空——请运行代理或创建文件。
terminal-ask-action-question = { $action } 有什么作用？
monitoring-compare-open = 比较更新
monitoring-compare-title = 暂停期间的变化
monitoring-compare-times = 暂停样本：{ $before } · 最新样本：{ $latest }
monitoring-compare-before = 之前
monitoring-compare-latest = 最新
monitoring-compare-change = 变化
monitoring-compare-empty = 这些样本中没有可比较的测量值。
monitoring-compare-missing = 最新样本中缺失
monitoring-compare-new = 暂停样本中没有
monitoring-compare-unit-changed = 单位已更改（{ $from } → { $to }）
monitoring-compare-unavailable = 不可用
monitoring-compare-unchanged = 未变化
monitoring-compare-changed = 已变化
monitoring-compare-offline = 最新样本不可用 — 遥测已离线。

terminal-runtime-unavailable = 代理运行时不可用：{ $reason }
terminal-runtime-unavailable-generic = 此主机上的代理运行时不可用。请安装 Incus（DEPENDENCIES.sh）并重新打开终端。
terminal-error-auth-required = 请重新登录以使用终端。
terminal-error-csrf = 会话安全令牌已过期。请刷新页面后重试。
terminal-history-open = 历史
terminal-history-title = 会话与命令审计
terminal-history-loading = 正在加载历史…
terminal-history-empty = 尚无保存的会话或命令审计记录。
terminal-history-unavailable = 终端历史暂时不可用。
terminal-history-saved-sessions = 已保存的会话
terminal-history-commands = 命令审计
terminal-history-close = 关闭
terminal-history-retry = 刷新
terminal-history-live = 活动
terminal-history-read-failed = 无法加载命令详情。
terminal-history-session-column = 会话
terminal-history-command-column = 命令
terminal-history-decision-column = 决定
terminal-history-when-column = 时间
terminal-history-exit-column = 退出
terminal-history-output = 输出
recycle-empty-failed = 清空失败。
recycle-restore-failed = 恢复失败。

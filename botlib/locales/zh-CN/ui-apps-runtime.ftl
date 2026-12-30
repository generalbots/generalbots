# =============================================================================
# General Bots — zh-CN — App runtime strings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# Dashboards widget editing
dashboards-edit-widget = 编辑小工具
dashboards-widget-title = 标题
dashboards-widget-title-placeholder = 小部件标题
dashboards-widget-type = 类型
dashboards-width = 宽度
dashboards-height = 身高
dashboards-data-source = 数据来源
dashboards-x-axis = X 轴字段
dashboards-y-axis = Y 轴字段

# Office app chrome labels (i18n)
slides-sorter = 幻灯片排序
slides-title = 幻灯片
slides-undo-save-style-failed = 无法保存样式更改
slides-undo-delete-failed = 无法保存删除操作
slides-undo-restore-failed = 无法恢复元素
collab-undo-skipped = 协作者已更改此项目，未执行撤销。
collab-undo-other-worksheet = 该更改属于另一个工作表，请切换到该工作表再撤销。
collab-undo-cell-gone = 该单元格已不在工作表中，未执行撤销。
collab-undo-other-slide = 该更改属于另一张幻灯片，请切换到该幻灯片再撤销。
collab-undo-element-gone = 该元素已不在幻灯片中，未执行撤销。
collab-undo-other-deck = 该更改属于另一个演示文稿，请打开它再撤销。
collab-undo-partial = 仅撤销了你的更改：{ $count } 项由协作者修改。
collab-offline-queued = 离线 — 更改将在重新连接时同步。
collab-offline-synced = 已重新上线 — 已合并 { $count } 项离线更改。
docs-files = 文件
docs-panels = 面板
docs-outline = 大纲
docs-styles = 样式
docs-footnotes = 脚注
docs-endnotes = 尾注
docs-toc = 目录
docs-ai-panel = AI 面板
sheet-files = 文件
sheet-panels = 面板
sheet-font-family = 字体
sheet-font-size = 字号
docs-font-family = 字体
docs-font-size = 字号
slides-font-family = 字体
slides-font-size = 字号
slides-font-identity-any = 字体
slides-font-identity-heading = 标题
slides-font-identity-body = 正文
slides-font-identity-mono = 等宽
docs-no-documents-yet = 还没有文档。点击 + 新建。
# #3866 — Docs startup: the file area announces progress and offers a way back.
docs-loading = 正在加载文档…
docs-auth-required = 请重新登录以打开您的文档。
docs-sign-in = 登录
docs-load-failed = 无法加载您的文档。
docs-retry = 重试
docs-open-failed = 无法打开文档。
docs-references = 参考文献
docs-reference-numbered = 参考文献 { $number }
docs-no-references-yet = 尚无参考文献 — 请在下方添加一条，然后插入引文。
docs-presenting = 演示中

# semantic i18n key (#2542)
templates-channel-notification = 通知

# semantic i18n key (#2542)
templates-create = 创建模板

# semantic i18n key (#2542)
templates-name-label = 模板名称

# semantic i18n key (#2542)
templates-channel-label = 渠道

# semantic i18n key (#2542)
templates-subject-label = 主题（用于电子邮件）

# semantic i18n key (#2542)
templates-ai-prompt-label = AI 提示（可选）

# semantic i18n key (#2542)
templates-available-variables = 可用变量

# semantic i18n key (#2542)
templates-preview-title = 模板预览

# semantic i18n key (#2542)
project-loading-projects = 正在加载项目...

# semantic i18n key (#2542)
project-list-empty = 未找到项目

# semantic i18n key (#2542)
project-list-load-failed = 无法加载项目

# semantic i18n key (#2542)
project-list-error = 加载项目时出错

# semantic i18n key (#2542)
project-list-retry = 重试

# semantic i18n key (#2542)
project-list-session-expired = 会话已过期。请登录以查看项目。

# semantic i18n key (#2542)
project-list-sign-in = 登录

# semantic i18n key (#2542)
project-select-project-title = 选择项目

# semantic i18n key (#2542)
project-no-project-selected-status = 未选择项目

# semantic i18n key (#2542)
project-no-project-selected-title = 未选择项目

# semantic i18n key (#2542)
project-status-planning = 规划中

# semantic i18n key (#2542)
project-status-not-started = 未开始

# semantic i18n key (#2542)
project-progress-label = 进度：

# semantic i18n key (#2542)
project-action-comments = 💬 评论

# semantic i18n key (#2542)
project-action-open = 📂 打开

# semantic i18n key (#2542)
project-action-export = ⬇ 导出

# semantic i18n key (#3698)
project-import-mpp-unsupported = 无法在此读取原生 Microsoft Project (.mpp) 文件。请在 Microsoft Project 中选择“文件”>“另存为”>“XML”，然后再次选择“打开”。未创建任何项目。
project-import-choose-xml = 选择 XML
project-import-mpp-action = Microsoft Project (.mpp)
project-import-mpp-help = Microsoft Project 2010 及更高版本可直接打开。更早版本请使用“文件”>“另存为”>“XML”。
project-export-mpp-unavailable = 此版本不支持原生保存 Microsoft Project (.mpp)。请改为将项目导出为 XML (.xml)；未覆盖任何内容。
project-export-mpp-action = 保存 Microsoft Project 副本 (.mpp)
project-export-save-copy-anyway = 仍然保存副本
project-export-overwrite-refused = 由于无法确认原生 Microsoft Project 保存的保真度，破坏性覆盖已被拒绝。原始文件保持不变；请保存副本或将项目导出为 XML。
project-export-xml-action = 导出项目 XML
project-export-unsupported-fields = 有 {count} 个字段无法以完全保真度保存：{fields}。请保存副本或将项目导出为 XML。
project-export-original-action = 下载原始文件
project-export-original-title = 下载上传的原始文件（未编辑）
project-export-original-unavailable = 此项目未保留上传的原始文件。请改为将项目导出为 XML (.xml)；未写入任何编辑后的 .mpp 文件。
project-export-original-corrupt = 保留的原始文件未通过完整性检查，因此不会被下载。请改为将项目导出为 XML (.xml)。
project-task-xml-rename-title = 在保留的项目 XML 中重命名
project-task-xml-rename-label = 新任务名称
project-task-xml-rename-action = 重命名并保留 XML
project-task-xml-rename-success = 已在保留的项目 XML 中重命名；仅该 Name 片段发生变化（修订 {revision}）。
project-task-xml-rename-failed = 逐字节保留 XML 的重命名被拒绝：{error}。任务和源字节均未更改。
project-task-xml-rename-unavailable = 此项目没有可原地修补的保留项目 XML。可在项目模型中重命名任务，但导出的 XML 将被重新生成。
project-task-xml-rename-fallback-action = 仅在项目模型中重命名
project-task-xml-rename-fallback-success = 已在项目模型中重命名任务。导出的项目 XML 将重新生成，而不是逐字节保留。
project-export-preserved-action = 下载保留的项目 XML
project-export-preserved-unavailable = 没有与当前项目修订匹配的最新逐字节保留 XML 候选。请改为导出项目 XML 以重新生成文档。
project-export-regenerated-xml-action = 导出重新生成的项目 XML
# #4088 — 资源超负荷模拟
project-load-title = 资源负荷
project-load-hint = 临时预览 — 不会保存
project-load-total-over = 总超负荷
project-load-over-days = 超出容量的天数
project-load-missing = 缺少估算
project-load-hours = { $hours } 小时
project-load-resource = 资源
project-load-day = 日期
project-load-assigned = 已分配
project-load-available = 可用
project-load-over = 超出
project-load-tasks = 任务
project-load-empty = 没有可模拟的带日期工时。为分配添加小时数即可查看负荷。
project-load-table-caption = 按人员与日期的负荷
project-load-reason-holiday = 假日
project-load-reason-time-off = 请假
project-load-reason-weekend = 非工作日
project-load-candidate = 相关分配
project-load-target = 移动到
project-load-preview-action = 预览移动
project-load-discard = 放弃预览
project-load-select-empty = 没有可移动的超负荷分配
project-load-status-feasible = 可行
project-load-status-overload = 仍然超负荷
project-load-status-blocked = 被依赖关系阻止
project-load-status-delay = 推迟里程碑
project-load-status-unknown = 未知 — 缺少估算
project-load-status-cycle = 被依赖循环阻止
project-load-status-invalid = 无法预览
project-load-preview-title = 临时移动
project-load-milestone = 里程碑
project-load-contractual-milestone = 合同里程碑
project-load-load-line = 受影响日期的超负荷
project-load-violation = { $task } 无法在 { $requested } 开始：{ $predecessor } 在 { $required } 结束。
project-load-snapped = 目标日期不是工作日；已使用最近的工作日。
project-load-critical-changed = 关键路径发生了变化。
project-load-impacted = 受影响的任务
project-load-task = 任务
project-load-before = 之前
project-load-after = 之后
project-load-stale = 由于项目已更改，此预览已被放弃。

# #4292 — whole-schedule resource leveling
project-load-level-action = 资源平衡
project-load-level-allow-reassign = 允许重新分配
project-load-level-allow-overtime = 允许加班
project-load-level-allow-splitting = 允许拆分
project-load-level-preserve-deadlines = 保持截止日期
project-load-level-title = 建议的平衡方案
project-load-level-before-total = 之前超额
project-load-level-after-total = 之后超额
project-load-level-moves = 建议的调整
project-load-level-milestones = 受影响的里程碑
project-load-level-none = 没有需要平衡的超负荷。
project-load-level-pinned = 已固定
project-load-level-pin = 固定
project-load-level-reject = 拒绝
project-load-level-task = 任务
project-load-level-owner = 负责人
project-load-level-original = 原计划
project-load-level-proposed = 建议
project-load-finish = 完成
project-load-level-daily-hours = 每日工时
project-load-level-float = 浮动时间
project-load-level-reason = 原因
project-load-level-unresolved = 未解决的瓶颈
project-load-level-scarce-role = 稀缺角色：{ $role }
project-load-level-feasible = 超负荷已解决
project-load-level-infeasible = 已证明不可行
project-load-level-limit = 因时间限制停止搜索
project-load-level-shift-reason = 在 { $float } 天浮动时间内移至 { $date }，消除 { $day } 的 { $hours } 超负荷。
project-load-level-reassign-reason = 在不更改日期的情况下重新分配给合格的 { $resource }，消除 { $day } 的 { $hours } 超负荷。
project-load-level-unresolved-reason = { $resource } 在 { $start }..{ $end } 仍超出容量 { $hours }。
project-load-level-alt-unlock = 解除锁定任务、允许加班、增加合格人力或延长截止日期。
project-load-level-alt-role = 稀缺角色：{ $role }。
project-load-level-explanation = 超额 { $before } → { $after }；{ $count } 项调整。
project-load-level-explanation-unresolved = 超额 { $before } → { $after }；{ $count } 个未解决瓶颈。
project-import-mpp-version-unsupported = 此文件为 {version}。仅 Microsoft Project 2010 及更高版本可直接读取。请在 Microsoft Project 中选择“文件”>“另存为”>“XML”。未创建任何项目。
project-import-mpp-password = 此 Microsoft Project (.mpp) 文件受密码保护，无法读取其内容。请在 Microsoft Project 中移除密码后重试，或将其另存为 XML。未创建任何项目。

# semantic i18n key (#2542)
project-zoom-quarter = 季度

# semantic i18n key (#2542)
project-fit-to-screen = 适应屏幕

# semantic i18n key (#2542)
project-col-task-name = 任务名称

# semantic i18n key (#2542)
project-col-duration = 持续时间

# semantic i18n key (#2542)
project-col-progress = 进度

# semantic i18n key (#2542)
project-col-assignee = 负责人

# semantic i18n key (#2542)
project-select-to-view-tasks = 选择一个项目以查看任务

# semantic i18n key (#2542)
project-no-tasks-to-display = 没有可显示的任务

# semantic i18n key (#2542)
project-select-to-view-timeline = 选择一个项目以查看时间线

# semantic i18n key (#2542)
project-select-from-sidebar = 从侧边栏选择一个项目或创建新项目

# semantic i18n key (#2542)
project-select-task-details = 选择一个任务以查看详细信息

# semantic i18n key (#2542)
campaign-wizard-step-channel = 渠道

# semantic i18n key (#2542)
campaign-wizard-audience = 受众

# semantic i18n key (#2542)
campaign-wizard-schedule = 计划

# semantic i18n key (#2542)
campaign-wizard-review = 审查

# semantic i18n key (#2542)
campaign-wizard-choose-channels = 选择渠道

# semantic i18n key (#2542)
campaign-wizard-channels-hint = 多渠道分发会按渠道并行发送。

# semantic i18n key (#2542)
campaign-wizard-channel-push = 推送

# semantic i18n key (#2542)
campaign-wizard-campaign-name = 活动名称

# semantic i18n key (#2542)
campaign-wizard-saved-list = 已保存列表

# semantic i18n key (#2542)
campaign-wizard-dynamic-segment = 动态细分

# semantic i18n key (#2542)
campaign-wizard-tag-filter = 标签筛选

# semantic i18n key (#2542)
campaign-wizard-list-segment = 列表 / 细分

# semantic i18n key (#2542)
campaign-wizard-all-contacts = 所有联系人

# semantic i18n key (#2542)
campaign-wizard-vip-customers = VIP 客户

# semantic i18n key (#2542)
campaign-wizard-recent-leads = 最近的潜在客户

# semantic i18n key (#2542)
campaign-wizard-estimated-reach = 预计覆盖范围

# semantic i18n key (#2542)
campaign-wizard-estimated-contacts = — 联系人

# semantic i18n key (#2542)
campaign-wizard-generate-copy-ai =  使用 AI 生成文案

# semantic i18n key (#2542)
campaign-wizard-ai-image-instagram =  AI 图片（Instagram）

# semantic i18n key (#2542)
campaign-wizard-ai-video-script =  AI 视频脚本

# semantic i18n key (#2542)
campaign-wizard-manual-template =  手动 / 模板

# semantic i18n key (#2542)
campaign-wizard-ai-prompt = AI 提示词

# semantic i18n key (#2542)
campaign-wizard-template = 模板

# semantic i18n key (#2542)
campaign-wizard-template-promo = 促销

# semantic i18n key (#2542)
campaign-wizard-template-newsletter = 新闻通讯

# semantic i18n key (#2542)
campaign-wizard-template-event-invite = 活动邀请

# semantic i18n key (#2542)
campaign-wizard-mode = 模式

# semantic i18n key (#2542)
campaign-wizard-send-now = 立即发送

# semantic i18n key (#2542)
campaign-wizard-at-specific-time = 在指定时间

# semantic i18n key (#2542)
campaign-wizard-drip-sequence = 滴灌序列

# semantic i18n key (#2542)
campaign-wizard-when = 时间

# semantic i18n key (#2542)
campaign-wizard-timezone-sao-paulo = 美洲/圣保罗

# semantic i18n key (#2542)
campaign-wizard-timezone-new-york = 美洲/纽约

# semantic i18n key (#2542)
campaign-wizard-timezone-lisbon = 欧洲/里斯本

# semantic i18n key (#2542)
campaign-wizard-channels = 渠道

# semantic i18n key (#2542)
campaign-wizard-launch-campaign = 启动活动

# semantic i18n key (#3376)
campaign-new = 新建活动

# semantic i18n key (#3376)
campaigns-all = 监控

# semantic i18n key (#3376)
campaigns-lists = 列表

# semantic i18n key (#3376)
campaigns-templates = 模板

# semantic i18n key (#3376)
campaigns-title = 活动工作室

# semantic i18n key (#3376)
templates-title = 消息模板

# semantic i18n key (#2542)
campaigns-loading = 正在加载活动…

# semantic i18n key (#2542)
campaigns-unavailable = 活动不可用

# semantic i18n key (#2542)
campaigns-email-filter = 📧 邮件

# semantic i18n key (#2542)
campaigns-instagram-filter = 📸 Instagram

# semantic i18n key (#2542)
campaigns-facebook-filter = 📘 Facebook

# semantic i18n key (#2542)
campaigns-table-campaign = 活动

# semantic i18n key (#2542)
campaigns-table-delivered = 已送达

# semantic i18n key (#2542)
campaigns-table-opened = 已打开

# semantic i18n key (#2542)
campaigns-table-clicked = 已点击

# semantic i18n key (#2542)
campaigns-table-replied = 已回复
campaigns-table-suppressed = 已抑制
campaigns-table-failed = 失败
campaigns-table-pending = 待处理
campaigns-table-queued = 队列中

# semantic i18n key (#2542)
campaigns-new-list = 新建列表

# semantic i18n key (#2542)
campaigns-loading-lists = 正在加载列表...

# semantic i18n key (#2542)
campaigns-new-template = 新建模板

# semantic i18n key (#2542)
campaigns-loading-templates = 正在加载模板...

# semantic i18n key (#2542)
campaigns-publish-campaign-title = 🚀 发布活动

# semantic i18n key (#2542)
campaigns-recipient-list = 收件人列表

# semantic i18n key (#2542)
campaigns-whatsapp-business = WhatsApp Business
campaigns-whatsapp-channels-unsupported = WhatsApp Business 消息使用所选收件人列表和已配置的传输方式。不支持向 WhatsApp 频道发布内容。

campaigns-instagram-feed-post =  📸 Instagram（动态帖子）

# semantic i18n key (#2542)
campaigns-publishing = 正在发布…

# semantic i18n key (#2542)
campaigns-publish-btn = 🚀 发布
# #3078 — publish totals must name every counter, not only sent/failed.
campaigns-edit-title = 编辑活动
campaigns-create-title = 创建活动
campaigns-published-totals = 已发布：{ $channels } 发送 { $sent }、失败 { $failed }、跳过 { $skipped }。
campaigns-published-errors = 没有可用的服务商：{ $channels }。这些渠道没有发送任何内容。
campaigns-published-unavailable = 渠道不可用：{ $channels }。这些渠道没有发送任何内容。请配置投递传输并重试。

# semantic i18n key (#2542)
campaigns-ai-image-generator = 🖼 AI 图像生成器

# semantic i18n key (#2542)
campaigns-prompt = 提示词

# semantic i18n key (#2542)
campaigns-style = 风格

# semantic i18n key (#2542)
campaigns-no-style = 无风格

# semantic i18n key (#2542)
campaigns-photorealistic = 写实风格

# semantic i18n key (#2542)
campaigns-minimalist = 极简风格

# semantic i18n key (#2542)
campaigns-vibrant = 鲜艳风格

# semantic i18n key (#2542)
campaigns-generating = 正在生成…

# semantic i18n key (#2542)
campaigns-generate-image-btn = 🖼 生成

# semantic i18n key (#2542)
campaigns-ai-content-writer = ✨ AI 内容撰写器

# semantic i18n key (#2542)
campaigns-goal = 目标

# semantic i18n key (#2542)
campaigns-persuasive = 有说服力

# semantic i18n key (#2542)
campaigns-length = 长度

# semantic i18n key (#2542)
campaigns-short = 短

# semantic i18n key (#2542)
campaigns-long = 长

# semantic i18n key (#2542)
campaigns-generating-with-ai = 正在使用 AI 生成…

# semantic i18n key (#2542)
campaigns-generate-btn = ✨ 生成

# semantic i18n key (#2542)
campaigns-list-name = 列表名称

# semantic i18n key (#2542)
campaigns-static = 静态

# semantic i18n key (#2542)
campaigns-dynamic-query-based = 动态（基于查询）

# semantic i18n key (#2542)
campaigns-segment-query-optional = 细分查询（可选）

# semantic i18n key (#2542)
campaigns-create-list = 创建列表

# semantic i18n key (#2542)
hr-management-title = 人力资源管理

hr-dashboard-cycle = 绩效评估周期
hr-dashboard-source-updated = 源数据更新时间
hr-dashboard-on-leave = 休假中
hr-sync-incomplete = 人力资源仪表板收到的响应不完整。
hr-cycle-unconfigured = 没有活动的评估周期（未配置）
hr-refreshed-label = 已核查
hr-sync-denied-data = 访问被拒绝 — 显示最后获授权的数据。
hr-sync-denied = 访问被拒绝 — HR 数据需要获授权的角色。
hr-sync-stale = 数据已过期 — 刷新失败；显示最后加载的数据。
hr-sync-error = 不可用 — 无法加载 HR 数据。
hr-sync-partial = 部分加载 — 某些 HR 数据无法加载；总计可能不完整。

# semantic i18n key (#2542)
hr-tab-recruitment = 招聘

# semantic i18n key (#2542)
hr-tab-attendance = 考勤

# semantic i18n key (#2542)
hr-tab-payroll = 薪资

# semantic i18n key (#2542)
hr-tab-benefits = 福利

# semantic i18n key (#2542)
hr-stat-headcount = 员工人数

# semantic i18n key (#2542)
hr-stat-on-leave-today = 今日休假

# semantic i18n key (#2542)
hr-stat-open-requisitions = 开放职位

# semantic i18n key (#2542)
hr-stat-pending-reviews = 待处理评审

# semantic i18n key (#2542)
hr-stat-turnover-90d = 离职率（90天）

# semantic i18n key (#2542)
hr-employee-directory = 员工目录

# semantic i18n key (#2542)
hr-add-employee = 添加员工

# semantic i18n key (#2542)
hr-filter-all-departments = 所有部门

# semantic i18n key (#2542)
hr-dept-engineering = 工程

# semantic i18n key (#2542)
hr-status-on-leave = 休假中

# semantic i18n key (#2542)
hr-status-terminated = 已离职

# semantic i18n key (#2542)
hr-filter-all-locations = 所有地点

# semantic i18n key (#2542)
hr-location-remote = 远程

# semantic i18n key (#2542)
hr-field-hire-date = 入职日期

# semantic i18n key (#2542)
hr-field-employment-type = 雇佣类型

# semantic i18n key (#2542)
hr-employment-full-time = 全职

# semantic i18n key (#2542)
hr-employment-part-time = 兼职

# semantic i18n key (#2542)
hr-employment-contractor = 承包商

# semantic i18n key (#2542)
hr-employment-intern = 实习生

# semantic i18n key (#2542)
hr-job-postings = 内部空缺

# semantic i18n key (#2542)
hr-post-job = 添加内部空缺

# semantic i18n key (#2542)
hr-pipeline-overview = 流程概览

# #4441 — internal vacancies and truthful pipeline states
hr-internal-vacancies = 内部空缺
hr-add-internal-vacancy = 添加内部空缺
hr-internal-vacancies-empty = 尚未保存内部空缺。
hr-vacancies-unavailable = 无法加载内部空缺。
hr-vacancy-internal = 内部
hr-vacancy-candidates = { $count } 名候选人
hr-vacancy-view-details = 查看职位：{ $title }
hr-vacancy-opened = 开放日期：{ $date }
hr-vacancy-opened-label = 开放日期
hr-vacancy-status-open = 开放
hr-vacancy-status-closed = 关闭
hr-vacancy-details = 内部空缺详情
hr-vacancy-visibility = 可见性
hr-vacancy-public-posting = 公开发布
hr-vacancy-public-unavailable = 不可用。此页面仅保存内部空缺，不存在公开职位页面。
hr-vacancy-applications = 申请流程
hr-vacancy-applications-unavailable = 不可用。内部空缺不保存申请阶段；导入的联系人和审核决定不计为申请。
hr-internal-vacancy-note = 仅保存用于内部 HR 跟踪。不会创建公开职位页面或外部通知。
hr-vacancy-title-label = 空缺标题
hr-vacancy-select-department = 选择部门
hr-vacancy-title-required = 请输入空缺标题。
hr-vacancy-department-required = 请选择部门。
hr-save-internal-vacancy = 保存内部空缺
hr-vacancy-saved = 内部空缺已保存。
hr-vacancy-save-failed = 无法保存内部空缺。
hr-vacancy-not-found = 空缺详情不可用。请重新加载列表。
hr-pipeline-applied = 已申请
hr-pipeline-screening = 筛选
hr-pipeline-interview = 面试
hr-pipeline-hired = 已录用
hr-pipeline-unavailable-note = 内部空缺不保存申请阶段。导入的联系人和审核决定不计为申请。
hr-pipeline-partial-note = 没有已存数据的阶段显示为不可用。
hr-pipeline-load-failed-note = 由于无法加载招聘数据，流程计数不可用。
hr-dept-hr = 人事

# semantic i18n key (#2542)
hr-todays-attendance = 今日考勤

# semantic i18n key (#2542)
hr-col-employee = 员工

# semantic i18n key (#2542)
hr-col-clock-in = 上班打卡

# semantic i18n key (#2542)
hr-col-clock-out = 下班打卡

# semantic i18n key (#2542)
hr-col-hours = 工时

# semantic i18n key (#2542)
hr-department-summary = 部门汇总

# semantic i18n key (#2542)
hr-review-cycles = 评审周期

# semantic i18n key (#2542)
hr-start-new-cycle = 开始新周期

# semantic i18n key (#2542)
hr-goal-completion = 目标完成情况

# semantic i18n key (#2542)
hr-payroll-runs = 薪资发放记录

# semantic i18n key (#2542)
hr-run-payroll = 运行薪资

# semantic i18n key (#2542)
hr-col-period = 周期

# semantic i18n key (#2542)
hr-col-gross = 税前总额

# semantic i18n key (#2542)
hr-col-taxes = 税费

# semantic i18n key (#2542)
hr-benefits-enrollment = 福利登记

# semantic i18n key (#2542)
hr-col-plan = 计划

# semantic i18n key (#2542)
hr-col-enrolled = 已登记

# semantic i18n key (#2542)
hr-col-monthly-cost = 月度费用

# semantic i18n key (#2542)
hr-training-certifications = 培训与认证

# semantic i18n key (#2542)
hr-add-course = + 添加课程

# semantic i18n key (#2542)
hr-col-course = 课程

# semantic i18n key (#2542)
hr-col-duration = 时长

# semantic i18n key (#2542)
hr-col-assigned = 已分配

# semantic i18n key (#2542)
hr-analytics-title = 人力资源分析

# semantic i18n key (#2542)
hr-report-headcount-by-department = 各部门员工人数

# semantic i18n key (#2542)
hr-report-attrition-12m = 流失率（12个月）

# semantic i18n key (#2542)
hr-report-time-to-hire = 招聘周期

# semantic i18n key (#2542)
hr-report-compensation-distribution = 薪酬分布

# semantic i18n key (#2542)
templates-search-placeholder = 搜索模板...
templates-name-placeholder = 例如：欢迎邮件
templates-subject-placeholder = 例如：欢迎来到 {{company}}！
templates-body-placeholder = 在此输入您的消息。可使用 {{contact.name}}、{{company}} 等变量。
templates-ai-prompt-placeholder = 描述 AI 应如何生成内容...

# semantic i18n key (#2542)
project-search-placeholder = 搜索项目...

# semantic i18n key (#2542)
docs-font-size-placeholder = 12 pt

# semantic i18n key (#2542)
hr-search-employees-placeholder = 搜索员工...
hr-manager-placeholder = 经理姓名或邮箱

# semantic i18n key (#2542)
dashboards-loading = 正在加载仪表板

# semantic i18n key (#2542)
dashboards-query-results = 查询结果
# semantic i18n key (#2542)
campaign-wizard-campaign-name-placeholder = 2026 春季促销
campaign-wizard-ai-prompt-placeholder = 描述活动目标、语气和主要优惠…
campaigns-img-prompt-placeholder = 例如：现代咖啡馆室内，暖光，木桌上的产品，适用于 Instagram 的 4:5 竖版构图
campaigns-ai-goal-placeholder = 例如：本周末向回头客宣布 20% 折扣
campaigns-ai-audience-placeholder = 例如：对科技感兴趣的 25-40 岁现有客户
campaigns-list-name-placeholder = 例如：新闻通讯订阅者
campaigns-segment-query-placeholder = 例如：status = 'active' AND country = 'BR'
# semantic i18n key (#2542)
dashboards-width-placeholder = 4
dashboards-height-placeholder = 2
dashboards-x-axis-placeholder = 日期
dashboards-y-axis-placeholder = 值
# semantic i18n key (#2542)
campaigns-list-name-required = 列表名称为必填项
campaigns-failed-save-list = 保存列表失败
campaigns-delete-list-confirm = 删除此列表？
campaigns-failed-delete-list = 删除列表失败
campaigns-no-lists-yet = 还没有列表 — 创建第一个吧。
campaigns-members = 位成员
campaigns-failed-load-lists = 加载列表失败
campaigns-template-name-required = 模板名称为必填项
campaigns-failed-save-template = 保存模板失败
campaigns-delete-template-confirm = 删除此模板？
campaigns-failed-delete-template = 删除模板失败
campaigns-no-templates-yet = 还没有模板 — 创建第一个吧。
campaigns-failed-load-templates = 加载模板失败
# semantic i18n key (#2542)
dashboards-widget-kpi-card = KPI 卡片
dashboards-widget-map = 地图
dashboards-widget-embed = 嵌入
dashboards-widget-filter = 筛选器
dashboards-widget-date-range = 日期范围
# semantic i18n key (#2542)
sheet-formula-placeholder = 输入值或公式

# semantic i18n key (#2542)
slides-files = 文件

canvas-clear = 清空画布

project-dependency-lag-days = 延迟天数
project-critical-task = 关键
project-dependency-lag = 延迟 { $days }

project-more-actions = 更多操作
project-action-details = 详情
project-view-label = 视图
project-view-gantt = 甘特图
project-view-timeline = 时间线
project-view-list = 列表
project-view-board = 看板
project-view-resources = 资源
project-mobile-actions = 项目操作

player-seek-back-10 = 后退 10 秒
player-play-pause = 播放/暂停
player-seek-forward-10 = 前进 10 秒
player-loop = 循环
viewer-zoom-in = 放大
viewer-zoom-out = 缩小
code-line-numbers = 行号
code-word-wrap = 自动换行

# Artifact download (#2542)
artifact-drawing-not-started = 绘图尚未开始。

# Shared app kit toasts (#2521)
app-kit-api-error = API 错误
app-kit-download-complete = 下载完成
app-kit-download-failed = 下载失败

# ============================================================================
# Tasks quick-intent result card strings (#2838)
# ============================================================================
tasks-intent-processing = 正在处理您的请求...
tasks-intent-done = 完成！
tasks-intent-open-app = 打开应用 →
tasks-intent-task-id = 任务 ID：
tasks-intent-error = 出错了
tasks-intent-failed = 处理响应失败

docs-export-degraded = 导出时未包含表格/图表：源数据不可用（已跳过 {count} 项）

# 3073 campaign approval gate
campaigns-col-approval = 审批
campaigns-col-recipients = 收件人
campaigns-approval-request = 请求审核
campaigns-approval-approve = 批准
campaigns-approval-reject = 拒绝
campaigns-approval-none = 未请求
campaigns-approval-pending = 审核中
campaigns-approval-approved = 已批准
campaigns-approval-rejected = 已拒绝

# Campaign review actions (#3100)
campaigns-failed-request-review = 请求审核失败：{ $message }
campaigns-failed-record-approval = 记录审批失败：{ $message }

slides-ai-stale-slide = 演示文稿或幻灯片已更改。请检查所选内容后重试。
slides-deck-prompt-label = 描述幻灯片
slides-deck-prompt-placeholder = 例如：港口物流，6 页幻灯片
slides-deck-page-count-placeholder = 页数
slides-deck-audience-placeholder = 例如：董事会
slides-deck-generate = 生成
slides-deck-prompt-needed = 请先描述幻灯片。
slides-deck-generating = 正在生成幻灯片和海报…
slides-deck-generated = 已生成 {count} 页幻灯片。
slides-deck-generated-poster = 海报也已创建。
slides-deck-error = 无法生成幻灯片。
slides-deck-refine-label = 修改一页幻灯片
slides-deck-refine-placeholder = 例如：把第 3 页改成图表
slides-deck-refine-apply = 应用
slides-deck-refine-needed = 请先输入修改命令。
slides-deck-refining = 正在应用修改…
slides-deck-refined = 已应用修改：{action}
slides-deck-refine-error = 修改被拒绝。

# Slides AI notes proposal (#3845)
slides-ai-notes-review = 查看第 {n} 张幻灯片的备注
slides-ai-notes-preview = 建议的演讲者备注
slides-ai-notes-current = 当前备注
slides-ai-notes-empty = 没有当前备注
slides-ai-notes-apply = 应用
slides-ai-notes-discard = 放弃
slides-ai-notes-undo = 撤销
slides-ai-notes-applying = 正在应用建议的备注…
slides-ai-notes-applied = 已将备注应用到第 {n} 张幻灯片。
slides-ai-notes-restoring = 正在恢复之前的备注…
slides-ai-notes-undone = 之前的备注已恢复。
slides-ai-notes-failed = 无法保存备注。请重试。

# XRM quote/order approval (#3077)
xrm-approve = 批准
xrm-approved = 已批准
xrm-approve-failed = 批准失败
xrm-recheck = 重新检查
xrm-recheck-title = 已批准但没有发票。请重新检查发票。
xrm-quote-product = 产品
xrm-quote-no-product = 无目录产品
sheet-delete-workbook = 删除工作簿
sheet-delete-confirm = 为所有共享对象删除此工作簿？
sheet-delete-done = 工作簿已删除
sheet-ai-close = 关闭助手
sheet-ai-panel = 表格助手

# Sheet co-editing version cursor (#3208)
sheet-conflict-title = 编辑期间此单元格已更改
sheet-conflict-body = { $cell }：{ $actor } 保存了“{ $value }”。你的编辑未应用。
sheet-conflict-empty = (空)
sheet-conflict-someone = 另一位作者
sheet-conflict-keep = 保留我的
sheet-conflict-take = 采用对方的
sheet-conflict-merge = 合并两者
sheet-conflict-took-theirs = 已保留另一位作者的值。
sheet-conflict-resolved = 已解决 — 你的编辑已保存。
sheet-conflict-unavailable = 单元格已更改；请重新加载后再编辑。
sheet-conflict-peer-updated = 另一位作者先保存了此单元格 — 正在显示其值
sheet-collab-reconciled = 已同步你错过的 { $count } 处更改

# Sheet recalculation report (#3309)
sheet-recalc-warning-title = 重新计算提前停止
sheet-recalc-warning-body = 保留原值的单元格 { $count } 个：{ $cells }。
sheet-recalc-warning-more = 另有 { $count } 个
sheet-recalc-warning-cap = 已达到重新计算上限；请提高 BOTSHEET_MAX_RECALC_CELLS 后重新计算。
sheet-recalc-warning-cycle = 其中 { $count } 个处于循环引用中，无法计算。
sheet-recalc-warning-dismiss = 关闭
slides-deck-no-deck = 在细化幻灯片之前，请打开或创建演示文稿。
slides-deck-prompt-refused = 细化被拒绝，请换一条指令。
slides-deck-read-retry = 无法读取演示文稿。当前幻灯片未被更改，请重试。
slides-deck-open-from-drive-retry = 无法从 Drive 打开文件。当前幻灯片未被更改，请重试。
slides-deck-rename-retry = 无法重命名演示文稿。你的编辑已保留，请重试。
slides-retry-action = 重试
slides-save-not-persisted = 未保存 — 此演示文稿尚无服务器副本。您的编辑已保留，请重试。

# #3362 — audit fixes
project-load-failed = 无法加载所选项目。
project-tasks-load-failed = 无法加载此项目的任务。
project-loading-tasks = 正在加载任务…
project-loading-resources = 正在加载资源…
project-not-loaded = 请等待项目加载完成后再试。

# #3357 — mobile layouts, contextual draft and denied-action feedback
hr-candidates = 候选人
hr-position = 职位
hr-queue-applications = 申请记录
hr-queue-review = 待审核的导入
hr-queue-description = 此处仅显示明确的申请。请单独审核未分类的导入。
hr-queue-restricted = 需要 HR 管理员访问权限
hr-open-profile = 打开个人资料
hr-none = 没有匹配的记录

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
campaigns-service-unavailable = 营销活动当前不可用，未发送任何内容。
# #4098 — monitor counts only measured activity; missing telemetry is explicit.
campaigns-metric-not-measured = 未测量
campaigns-totals-summary = { $count } 个营销活动
campaigns-totals-unmeasured = { $count } 个未测量 — 总计不完整
campaigns-publish-failed = 发布失败：{ $error }
dashboards-state-denied = 您无权访问仪表板。
dashboards-state-unavailable = 仪表板当前不可用。

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
templates-channel-bot = 机器人
templates-new = 新建模板

# #3444 — actionable candidate review queue
hr-candidate-queue-title = 选择队列
hr-review-keyboard-hint = 打开记录的审核面板，将其推进到职位、暂缓、拒绝或标记为无关。必须填写原因，决定会记录审核人和时间。
hr-review-disposition = 决定
hr-review-state-advance = 已推进
hr-review-state-hold = 暂缓
hr-review-state-reject = 已拒绝
hr-review-state-unrelated = 无关
hr-review-state-none = 待审核
hr-review-state-application = 申请
hr-review-open = 审核决定
hr-review-change = 更改决定
hr-review-vacancy = 职位
hr-review-reason = 原因
hr-review-reason-placeholder = 为何做出此决定？
hr-review-save = 保存审核
hr-review-none-vacancy = 无职位
hr-review-unknown-actor = 未知审核人
hr-review-restricted = 审核状态不可用（需要 HR 访问权限）。
hr-review-reason-required = 保存前请填写原因。
hr-review-vacancy-required = 请选择职位以推进此候选人。
hr-review-saved = 审核已保存。
hr-review-failed = 无法保存审核。

# #3376 — Message Templates moved into Campaigns.
templates-edit = 编辑模板
templates-save-changes = 保存更改
templates-use-in-campaign = 用于活动
templates-loading = 正在加载模板…
templates-load-failed = 无法加载消息模板。请检查网络连接后重试。
templates-no-match = 没有模板匹配此筛选或搜索。
templates-clear-search-hint = 清除搜索或选择其他渠道。
templates-name-required = 模板名称为必填项
templates-saving = 正在保存…
templates-save-failed = 无法保存模板：{ $reason }
templates-delete-failed = 无法删除模板：{ $reason }
templates-delete-confirm = 删除此模板？
templates-copy-suffix = （副本）
templates-duplicate-failed = 无法复制模板：{ $reason }
templates-invalid-json = 无效的 JSON 文件
templates-import-failed = 无法导入文件：{ $reason }
templates-body-label = 正文
templates-variable-hint = 使用 {{variable}} 进行个性化
templates-unnamed = 未命名
templates-moved-to-campaigns = 消息模板已移至活动。
templates-open-in-campaigns = 在活动中打开
templates-channel-email = 电子邮件
templates-channel-whatsapp = WhatsApp
templates-channel-social = 社交
templates-empty-catalog = 还没有消息模板 — 创建第一个模板。
templates-unknown-variable = [变量]

# #3614 — 模板更改影响定时消息之前的预览。
templates-impact-title = 受影响的定时消息
templates-impact-summary = 仍有 { $count } 条定时消息引用此模板。除非重新固定，否则它们会保留已固定的内容。
templates-impact-checking = 正在检查受影响的定时消息…
templates-impact-failed = 无法检查受影响的定时消息：{ $reason }
templates-impact-confirm = 保存并重新固定 { $count } 条消息
templates-impact-cancel = 继续编辑
templates-impact-unscheduled = 未设置发送时间
templates-impact-status = 状态
templates-impact-channel = 渠道
templates-impact-scheduled-for = 定时发送
templates-impact-preview-note = 仅预览 — 不会发送或加入队列。
templates-impact-old = 当前发送内容
templates-impact-proposed = 建议内容
templates-impact-pinned = 已固定内容 { $version }
templates-impact-untracked = 没有已固定内容
templates-impact-changed = 已更改的变量：{ $vars }
templates-impact-missing = 未映射的变量：{ $vars }
templates-impact-approval = 批准不会续期：建议内容不在现有批准范围内。
templates-impact-back-to-campaign = 返回活动
campaigns-template-draft-kept = 已返回 { $campaign }。模板草稿已保留。
campaigns-template-draft-restored = 已恢复 { $template } 的未保存模板草稿。

# #3593 — 表格名称、结果数量和排序方向
table-result-count = { $count } 条结果
table-result-count-one = 1 条结果
table-no-results = 无结果
table-sort-ascending = 已按 { $column } 升序排序
table-sort-descending = 已按 { $column } 降序排序

# #3504-#3509 — paragraph preview, filmstrip, paper actions, task move, KR panel, project status
project-status-panel-title = Project status
project-blockers-none = No blocked tasks.
project-next-milestone = Next milestone
project-no-date = No date
project-no-milestone = No upcoming milestone.
project-linked-tasks = Linked tasks
project-no-linked-tasks = No tasks are linked by a dependency yet.
project-blockers = Blockers
project-status-counts = {open} open · {done} complete · {total} total
project-complete-preview-title = Open tasks before completing
project-complete-preview-hint = These tasks are still open. Completing the project does not close them.
project-complete-no-open = No open tasks.
project-complete-apply = Mark complete
project-status-cancelled = Status change cancelled. Nothing was saved.
project-status-saving = Saving the new status…
project-status-saved = Status saved. Reloading the project…
project-status-rejected = The status change was rejected: {error}. The project and its tasks are unchanged.
slides-delete-confirm = 删除此演示文稿？
slides-deleted = 演示文稿已删除
slides-delete-failed = 删除失败：{error}

# #3474 — campaign audience, validation and contextual Chat.
campaigns-audience-title = 受众
campaigns-audience-all = 所有符合条件的联系人
campaigns-audience-all-source = 所有联系人
campaigns-audience-eligible = 符合条件
campaigns-audience-suppressed = 因同意设置被排除
campaigns-audience-sample = 收件人预览
campaigns-audience-pick-list = 选择列表以精确计算排除人数。
campaigns-audience-calculating = 正在计算受众…
campaigns-audience-ready = 已重新计算：{eligible} 人符合条件，{excluded} 人被排除。
campaigns-audience-denied = 无权预览此受众。排程保持锁定。
campaigns-audience-unavailable = 受众预览不可用。恢复前排程保持锁定。
campaigns-audience-load-failed = 列表不可用，无法显示受众数量。
campaigns-audience-no-matches = 此受众没有符合条件的收件人。
campaigns-audience-ready-frequency = 资格已重新计算：{eligible} 个符合、{held} 个被频率上限保留、{excluded} 个被排除。
campaigns-frequency-title = 联系频率
campaigns-frequency-hint = 统计滚动窗口内跨活动符合条件的送达。预览不会预留发送名额。
campaigns-frequency-enable = 应用滚动联系上限
campaigns-frequency-legend = 滚动策略
campaigns-frequency-limit = 每个联系人消息数
campaigns-frequency-window = 滚动窗口（天）
campaigns-frequency-eligible = 符合
campaigns-frequency-held = 被频率保留
campaigns-frequency-suppressed = 因同意被排除
campaigns-frequency-sample = 被频率上限保留的联系人
campaigns-frequency-calculating = 正在重新统计最近的送达…
campaigns-frequency-stale = 频率资格已过期。安排前请重新计算。
campaigns-frequency-unavailable = 无法计算频率计数。恢复前安排保持阻止。
campaigns-frequency-ready = 符合 {eligible}、被频率上限保留 {held}、因同意被排除 {suppressed}。
campaigns-frequency-next = 下一个联系人将在 {time} 符合条件。
campaigns-frequency-none-next = 没有保留联系人具有更晚的资格时间。
campaigns-frequency-none-held = 所有匹配联系人仍在限制内。
campaigns-frequency-held-item = {name} — 被频率保留（{limit} 中的 {exposure}），将在 {time} 再次符合。
campaigns-frequency-roster = {matched} 个匹配，频率上限后有 {eligible} 个符合。
campaigns-frequency-validation-stale = 频率资格已过期。安排前请重新计算。
campaigns-validation-content = 排程前请添加消息内容。
campaigns-validation-denied = 受众预览被拒绝，不允许排程。
campaigns-validation-unavailable = 无法验证受众资格，不允许排程。
campaigns-validation-approval = 此版本的审批已过期。
campaigns-validation-name = 保存前请为活动命名。
campaigns-approval-stale = 此版本与已记录的审批不再一致。排程前请申请重新审核。
campaigns-approval-already = 此活动已获批准。
campaigns-approval-delivery = 已开始发送，无法再更改审批决定。
campaigns-approval-draft = 只能审核草稿。
campaigns-approval-empty = 没有符合条件的收件人。请检查受众后再申请审核。
campaigns-approval-ended = 此审核已不再待处理。请查看最新决定。
campaigns-approval-changed = 活动已更改。请检查最新版本后重试。
campaigns-chat-question = 解释排除原因并建议更清晰的主题。
campaigns-chat-save-first = 请先保存活动，以便 Chat 获得版本参考。
campaigns-chat-campaign = 活动
campaigns-chat-audience = 受众：{eligible} 人符合条件，{excluded} 人因同意设置被排除。
campaigns-saving = 正在保存…
campaigns-save-failed = 无法保存活动：{message}。草稿仍保留。
campaigns-load-failed = 无法加载此活动。草稿未更改。
campaigns-run-confirm = 立即运行此活动？
campaigns-run-started = 活动正在运行。
campaigns-run-failed = 无法启动活动：{message}。
campaigns-publish-desc = 发送 {name}（{channel}）。测试与正式发送保持分离。
campaigns-no-lists = 没有列表
campaigns-lists-error = 列表不可用
campaigns-pick-list = 请选择收件人列表。
campaigns-pick-channel = 请至少选择一个渠道。
campaigns-live-ack = 这是正式发送，不是测试。
campaigns-live-note = 编辑器预览是唯一的测试方式；发布将发送到所选列表。
campaigns-live-ack-required = 发布前请确认这是正式发送。
campaigns-review-requested = 已申请审核。
campaigns-approval-recorded = 审批决定已记录。
campaigns-delete-confirm = 永久删除此活动？
campaigns-deleted = 活动已删除。
campaigns-delete-failed = 无法删除活动：{message}
campaigns-list-created = 列表已创建。
campaigns-list-deleted = 列表已删除。
campaigns-delete-list-hint = 请在桌面外壳中确认。
campaigns-preview-subject-empty = 未设置主题
campaigns-preview-message-empty = 您的消息将显示在这里
campaigns-preview-caption-empty = 您的配文将显示在这里
campaigns-preview-post-empty = 您的帖子将显示在这里
campaigns-preview-sms-empty = 您的短信将显示在这里
campaigns-preview-brand = @your.brand
campaigns-preview-page = 您的页面
campaigns-preview-generated-image = 生成的图像
campaigns-sms-chars = 字符
campaigns-sms-split = 字符 — 将被拆分

# #3509 — project blockers contextual chat
project-blockers-chat = Summarize the blockers for this milestone
project-blockers-context = Project {project} · milestone {milestone}
project-blockers-question = Summarize the blockers for this milestone. Use only this project and its tasks.
project-blockers-placeholder = Ask about the blockers in this project
project-blockers-stale = The project changed. Select the milestone again; the draft was not created.
project-blockers-no-milestone = Select a milestone before summarizing its blockers.
campaigns-image-need-prompt = 请先描述图像。
campaigns-image-applied = 图像已生成，已自动应用到 {channel} 预览。
campaigns-image-regenerate-prompt = 此图像的新提示词（重新生成）？
campaigns-ai-need-input = 请先描述目标和受众。
campaigns-ai-draft-ready = AI 草稿已就绪，请检查主题和正文后保存。
campaigns-instagram-scheduled = Instagram 活动已排程（AI 内容管道）。
campaigns-instagram-failed = Instagram 活动失败：{message}

# #3480 — live variable preview in message templates.
templates-live-preview = 实时预览
templates-sample-values = 合成值 — 不会发送任何内容
templates-insert-at-caret = 在光标处插入
templates-ask = 询问原因
templates-ask-question = 建议一个保留所有变量的更短版本。
templates-unresolved = 未解析字段：{fields}
templates-missing-count = {count} 个未解析
templates-dirty = 未保存的更改
templates-revision = 修订 {revision}
templates-preview-empty = 暂无可预览的内容。
templates-context-revision = 修订：{revision}
templates-context-unresolved = 未解析字段：{fields}
templates-context-body = 当前正文：{body}
templates-access = 你已无权访问此模板。
templates-import-title = 导入

# Missing keys restored from the UI fallbacks (#i18n gate)
campaigns-delete-list-title = Delete list?
collab-undo-worksheet = Worksheet { $index }
collab-undo-cell = that cell
collab-undo-element = element
collab-undo-slide = Slide { $index }
collab-undo-present = present
collab-undo-deleted = deleted
collab-undo-element-change = Element change
sheet-open-failed-kept = 之前的工作簿仍然打开且未被更改。请重试打开请求的文件。
sheet-pivot-table = 数据透视表
sheet-pivot-stale-sheet = 此数据透视表属于另一个工作表。请关闭并重新打开该数据透视表。
sheet-ai-stale-workbook = 此 AI 请求属于另一个工作簿。请关闭并重新打开助手。
sheet-ai-change-range = 更改范围
sheet-ai-range-use = 使用范围
sheet-ai-range-cancel = 取消选择
sheet-ai-select-cells = 请选择单元格…
sheet-ai-range-updated = AI 目标已更新为 {range}
sheet-ai-range-invalid = 请输入有效的范围，例如 B2:D8。
sheet-ai-waiting = 正在等待助手…
sheet-ai-cancel-request = 取消请求
sheet-ai-request-cancelled = 请求已取消。
sheet-ai-offline = 无法连接助手。请检查连接后重试。
sheet-ai-request-error = 助手无法回答。请重试请求。
sheet-ai-invalid-proposal = 无法读取助手的建议。
sheet-ai-unsupported = 助手建议的更改无法在此对话框中应用。
sheet-ai-discarded = 建议已放弃。
sheet-ai-undone = 更改已撤销。
sheet-ai-undo-failed = 无法撤销更改。请重试。
sheet-ai-apply-failed = 更改未保存。请重试。
sheet-ai-applied = 更改已应用。
sheet-ai-applying = 正在应用建议的更改…
sheet-ai-stale-preview = 等待建议期间单元格已更改。应用前请刷新。
sheet-ai-empty-cell = （空）
sheet-ai-refresh-proposal = 刷新建议
sheet-ai-discard = 放弃
sheet-ai-proposal = 建议的更改

# Worksheet rename and cell-note dialogs (#3794)
sheet-tab-rename-title = Rename worksheet
sheet-tab-rename-prompt = Worksheet name
sheet-tab-rename-action = Rename
sheet-tab-rename-empty = Enter a worksheet name.
sheet-tab-rename-duplicate = A worksheet with that name already exists.
sheet-tab-rename-error = The worksheet could not be renamed. Try again.
sheet-tab-rename-offline = You are offline. The worksheet was not renamed.
sheet-note-add = Add note
sheet-note-edit = Edit note
sheet-note-clear = Clear note
sheet-note-clear-error = The note could not be cleared. Try again.
sheet-note-comment = Note
sheet-note-empty = No note on this cell.
sheet-note-error = The note could not be saved. Try again.
sheet-note-offline = You are offline. The note was not saved.
sheet-note-prompt = Note text
sheet-note-save = Save note
sheet-note-dialog-title = Note on { $ref }
sheet-panel-back = 返回工作表
docs-ai-prompt-required = 在请求 AI 之前请先输入指令。
sheet-cell-update-failed = 无法更新 {cell}。已保留之前的值。
sheet-cell-update-queued = {cell} 尚未保存 — 更改已排队，等待下次连接。
sheet-cell-update-stale = 无法更新 {cell}。工作簿已先更改，因此保留了之前的值。

# #3745 — inclusive task duration and the computed schedule values
project-days-value = { $days }天
project-analysis-title = 进度分析
project-analysis-late-start = 最晚开始
project-analysis-late-finish = 最晚完成
project-analysis-total-float = 总浮动时间
project-analysis-free-float = 自由浮动时间
project-analysis-elapsed-span = 总工期
open-chat = 打开聊天
preview-recent-title = 最近的预览
entity-chat-suggestions-loading = 正在准备建议…
entity-chat-suggestions-unavailable = 建议不可用——请打开聊天或输入你的问题。
entity-chat-suggestions-ready = 建议
mail-inline-completion = 建议接下来的词
entity-chat-contextual-title = 询问 {app}
entity-chat-open-conversation = 打开聊天
entity-chat-context-label = 此问题使用的上下文
entity-chat-suggestions = 建议
mail-inline-insert = 插入建议
vision-copied = 已复制到剪贴板
vision-copy-all = 全部复制
vision-copy-empty = 请先选择文本
vision-copy-failed = 无法复制文本
vision-copy-selection = 复制所选内容
vision-mode-unavailable = 此模式尚不可用，请使用“读取文本”。
vision-recognized-text = 已识别的文本
vision-revert-text = 还原
vision-text-reverted = 文本已还原

vision-word-review-heading = 检查不确定的词语
vision-word-review-threshold = 检查置信度低于 {percent}% 的词语
vision-word-review-threshold-explanation = 只有引擎评分低于此阈值的词语会进入队列。缺失的评分绝不会当作零。
vision-word-review-remaining = 待检查：{count}
vision-word-review-done = 本次运行已没有不确定的词语。
vision-word-review-current = 当前文本
vision-word-review-original = 原始文本
vision-word-review-position = 第 {position} 个词语，共 {total} 个
vision-word-review-confidence = 引擎评分：{percent}%
vision-word-review-location = 源区域：左 {left}%，上 {top}%，宽 {width}%，高 {height}%
vision-word-review-no-region = 此词语没有记录源区域。
vision-word-review-next = 下一个不确定的词语
vision-word-review-keep = 保留原文
vision-word-review-correct = 更正
vision-word-review-undo = 撤销
vision-word-review-redo = 重做
vision-word-review-unscored-heading = 没有评分的词语
vision-word-review-unscored-hint = 这些词语没有引擎评分，因此不参与排序。请选择一个并与源图核对。
vision-word-review-no-score = 无评分
vision-word-review-trail-heading = 更正记录
vision-word-review-trail-count = 已更正 {count} 个
vision-word-review-select = 检查此词语
video-image-to-video-check-status = 检查状态
video-image-to-video-job-restored = 之前的片段仍可用，请使用“检查状态”读取。
video-image-to-video-new-clip = 创建另一个片段
video-image-to-video-status-error = 暂时无法检查此片段，请重试。
vibe-git-no-files-selected = 提交前请至少选择一个文件。
plugins-find-placeholder = 名称或命令
plugins-find-label = 查找插件或命令
plugins-find-empty = 没有已安装的插件或命令与此搜索匹配。
o365-empty-folder-title = 文件夹为空
editor-save-verify-failed = 无法验证最新的文件版本，未写入任何更改。
editor-save-ahead = 已保存，较新的编辑尚未保存。
editor-save-project-changed = 保存期间活动项目已更改。草稿已保留。
editor-save-buffer-invalid = 此文件已不再处于打开保存状态。草稿已保留。
vibe-deploy-start-failed = 部署启动失败：
vibe-deploy-error = 部署错误：
vibe-db-no-table = 未选择表
video-image-to-video-history-no-match = 没有已完成的片段与此搜索匹配。
video-image-to-video-history-search = 查找已完成的片段
video-image-to-video-history-search-placeholder = 搜索模板或提示词
video-image-to-video-history-unknown = 动态片段
video-image-to-video-selection-expired = 之前的模板已不可用，请选择新模板。
video-image-to-video-history-empty = 尚未生成任何片段。
video-image-to-video-history-error = 无法加载最近的片段，请重试。
video-image-to-video-history-failed = 此片段不可用。
video-image-to-video-history-loading = 正在加载最近的片段…

# #3799 — Sheet task dialogs: rename worksheet and cell note.
sheet-tab-rename-description = 重命名“{ $sheet }”中的“{ $name }”。单元格、备注和格式都会保留。
sheet-tab-rename-field = 工作表名称
sheet-tab-rename-hint = 最多 31 个字符。名称在此工作簿中必须唯一。
sheet-tab-rename-too-long = 请使用 31 个字符或更少。
sheet-tab-rename-duplicate-name = 已存在名为“{ $name }”的工作表。
sheet-note-description = 备注附加到 { $ref }，所有能打开此工作簿的人都能看到。
sheet-note-field = 备注
sheet-note-hint = 保持简短。要删除，请使用单元格菜单中的“清除备注”。
sheet-note-required = 请输入备注，或使用“清除备注”将其删除。

# #4109 — HR review progress: participant roster, private drafts and agreed follow-ups.

hr-review-progress-title = 评估进度
hr-review-progress-hint = 打开员工以查看带日期的证据、添加您的意见并约定后续目标。
hr-review-roster-title = 评估名单
hr-review-loading = 正在加载评估…
hr-review-load-error = 无法加载评估。
hr-review-retry = 重试
hr-review-count = {total} 项评估中已完成 {done} 项
hr-review-empty-cycle = 没有进行中的评估周期。请先启动周期以打开评估名单。
hr-review-empty-roster = 此周期尚未有员工参与。
hr-review-stage-self = 自评
hr-review-stage-manager = 主管评估
hr-review-stage-revision = 已请求修改
hr-review-stage-completed = 已完成
hr-review-pending-you = 等待您的意见
hr-review-employee-id = 员工 ID
hr-review-reviewer = 评估人
hr-review-reviewer-change = 更换评估人
hr-review-private-restricted = 私人备注仅员工和指定评估人可见。
hr-review-dated-evidence = 带日期的证据
hr-review-evidence-empty = 尚未记录证据。
hr-review-employee-input = 员工意见
hr-review-employee-input-hint = 此草稿在您分享前保持私密。
hr-review-manager-feedback = 主管反馈
hr-review-manager-feedback-hint = 分享反馈后员工即可阅读。
hr-review-private-draft = 私人草稿
hr-review-shared = 已共享
hr-review-not-shared = 尚未共享
hr-review-share = 与评估人共享
hr-review-share-feedback = 与员工共享反馈
hr-review-save-draft = 保存草稿
hr-review-save-feedback = 保存反馈
hr-review-acknowledge = 确认收到
hr-review-agree = 同意
hr-review-disagree = 不同意
hr-review-agreement-separate = 确认收到并不代表同意。
hr-review-acknowledged = 已于 {date} 确认收到
hr-review-followups = 约定的后续目标
hr-review-followup-title = 后续目标
hr-review-followup-owner = 负责人
hr-review-followup-due = 截止日期
hr-review-followup-add = 添加后续目标
hr-review-followup-empty = 尚无约定的后续目标。
hr-review-followup-required = 后续目标需要目标、负责人和截止日期。
hr-review-followup-open = 进行中
hr-review-followup-done = 已完成
hr-review-followup-reopen = 重新打开
hr-review-followup-owned-by = 负责人：{owner}
hr-review-followup-due-on = 截止：{date}
hr-review-request-revision = 请求修改
hr-review-finalize = 完成评估
hr-review-stale = 此评估已在别处更改。您的文本已保留。
hr-review-interrupted = 保存中断——您的文本仍在。
hr-review-resume = 继续保存
hr-review-actions-error = 无法保存评估操作。

# CI i18n remediation
editor-background-conflict = This file has a pending version conflict
editor-recovery-title = RECOVERY
editor-compare-more = Show more
editor-compare-no-changes = No changes
editor-compare-page = Page
editor-conflict-postponed = Conflict postponed
editor-conflict-recheck = Recheck conflict
editor-draft-available = Draft available
editor-draft-base-revision = Base revision
editor-draft-discard = Discard draft
editor-draft-restore = Restore draft
editor-draft-restored = Draft restored
editor-draft-server-changed = The server file changed
editor-draft-unavailable = Draft unavailable

project-load-conflict = { $resource } 于 { $date }：容量 { $capacity }，已分配 { $allocated }，超出 { $excess }。相关任务：{ $tasks }。
project-load-incomplete = 资源负荷不完整。需要完整数据的决策已禁用。
project-load-last-good = 上次完整视图：{ $date }
project-import-unsaved = 导入未持久保存。当前计划未更改。
project-import-revision-title = 导入进度计划
project-import-compare-help = 选择创建新项目，还是按计划谱系和源 UID 将此文件与当前项目比较。
project-import-as-new = 作为新项目导入
project-import-compare = 与当前项目比较
project-import-preview-loading = 正在比较进度计划…
project-import-preview-failed = 无法比较进度计划：{error}
project-import-preview-new-title = 新项目预览
project-import-preview-dates = 项目日期：{start} – {finish}
project-import-preview-counts = {tasks} 个任务 · {resources} 个资源 · {assignments} 个分配 · {calendars} 个日历
project-import-preview-create = 创建项目
project-import-preview-hierarchy-detail = 父级 UID {parent} · 大纲级别 {level}
project-import-preview-milestone-detail = 里程碑
project-import-preview-unsupported = 不支持的字段
project-import-lineage-verified = 源计划谱系已验证
project-import-lineage-uncertain = 无法验证源计划谱系
project-import-lineage-mismatch = 源计划不同 — 请作为新项目导入
project-import-changes-summary = 新增 {added} · 移动 {moved} · 更改 {changed} · 删除 {deleted} · 冲突 {conflicting}
project-import-already-applied = 此修订已应用；再次应用不会创建另一个修订。
project-import-duplicate-uids = 重复的源 UID
project-import-unresolved-references = 未解析的引用
project-import-entity = 实体
project-import-source-uid = 源 UID
project-import-row = 行
project-import-details = 详细信息
project-import-change-added = 新增
project-import-change-moved = 移动
project-import-change-changed = 更改
project-import-change-deleted = 删除
project-import-change-conflicting = 冲突
project-import-change-unchanged = 未更改
project-import-pending-decisions = 需要决定
project-import-choose-decision = 选择决定…
project-import-apply-revision = 应用修订
project-import-decision-required = 应用前，请为每个冲突或未解析的行选择决定。
project-import-applied = 修订 {revision} 已作为一个持久更改应用。
project-import-decision-accept-uncertain-lineage = 仍按源 UID 比较
project-import-decision-import-as-new = 作为新项目导入
project-import-decision-skip-duplicates = 跳过后续重复 UID
project-import-decision-keep-local = 保留本地实际值
project-import-decision-use-incoming = 使用传入实际值
project-import-decision-remove = 移除已批准工作
project-import-decision-keep = 保留已批准工作

# #4278 / #4279 / #4281 — baselines, actuals, earned value and engineering views
project-view-variance = Variance
project-view-earned-value = Earned Value
project-command-bar = Project commands
project-presets-label = Engineering view
project-preset-entry = Entry
project-preset-tracking = Tracking Gantt
project-preset-variance = Variance
project-preset-resource-usage = Resource Usage
project-reset-default = Reset to default
project-task-commands = Task commands
project-cmd-insert = Insert
project-cmd-indent = Indent
project-cmd-outdent = Outdent
project-cmd-link = Link
project-cmd-unlink = Unlink
project-cmd-undo = Undo
project-cmd-redo = Redo
project-tracking-toolbar = Baseline and actuals
project-status-date = Status date
project-baseline-slot = Baseline slot
project-save-baseline = Save approved baseline
project-reschedule-remaining = Move remaining work
project-handover-report = Handover report
project-import-csv = Open
project-col-id = ID
project-col-indicators = Indicators
project-col-mode = Task mode
project-col-wbs = WBS
project-col-start = Start
project-col-finish = Finish
project-col-predecessors = Predecessors
project-col-resources = Resource names
project-select-to-view-variance = Select a project with an approved baseline to view variance
project-select-to-view-earned-value = Select a project to view earned value
project-task-mode-manual = Manual
project-task-mode-auto = Auto scheduled
project-expand-summary = Expand summary
project-collapse-summary = Collapse summary
project-physical-short = phys
project-work-short = work
project-indicator-milestone = Milestone
project-indicator-baseline = Baselined
project-indicator-actual = Actuals recorded
project-indicator-error = Cell error
project-predecessor-parse-error = Use expressions like 7FS+2d or 12SS-4h.
project-predecessor-row-missing = Predecessor row { $id } does not exist.
project-predecessor-duplicate = Predecessor { $id } is listed more than once.
project-predecessor-cycle = That dependency creates a cycle.
project-predecessor-self = A task cannot depend on itself.
project-impact-preview = Preview: finish { $before } → { $after }; { $changed } critical milestone(s) changed.
project-impact-span = Span { $before }d → { $after }d.
project-impact-saved = Saved — { $finish }.
project-duration-invalid = Duration must be a whole number of working days.
project-progress-invalid = Progress must be between 0 and 100.
project-date-invalid = Enter a date as YYYY-MM-DD.
project-date-order = Finish cannot be before start.
project-task-update-failed = Could not save the task change.
project-tasks-label = tasks
project-new-task-name = New task
project-task-inserted = Task inserted.
project-indent-first = The first row cannot be indented.
project-indent-done = Task indented.
project-outdent-done = Task outdented.
project-link-needs-predecessor = Select a task with a previous row to link.
project-undo-failed = Could not undo the change.
project-undo-done = Undo applied as one operation.
project-undo-empty = Nothing to undo.
project-redo-empty = Nothing to redo.
project-baseline-empty = empty
project-baseline-bar-label = Baseline { $slot } r{ $revision }: { $start } → { $end }
project-gantt-bar-aria = { $name }, { $start } to { $finish }, { $percent }% complete
project-status-line-label = Status date { $date }
project-loading-variance = Loading variance…
project-variance-unavailable = Approve a baseline before comparing variance.
project-tracking-variance-title = Tracking variance
project-baseline-summary = Approved baseline { $slot } ({ $name }) revision { $revision } · approved by { $approver } · status date { $status }
project-original-task-count = Original task count (baseline): { $count }
project-current-task-count = Current task count: { $count }
project-total-finish-variance = Finish variance
project-total-work-variance = Work variance
project-total-cost-variance = Cost variance
project-working-days = working days
project-overdue-milestones = Overdue milestones
project-baseline-start = Baseline start
project-baseline-finish = Baseline finish
project-working-day-delta = Working-day delta
project-work-delta = Work delta
project-cost-delta = Cost delta
project-accountable-owner = Accountable owner
project-variance-reason = Approval reason: { $reason }
project-metric-undefined = Undefined
project-evc-chart-label = Cumulative planned and actual cost by reporting period ({ $currency })
project-evc-legend = Planned value / earned value / actual cost
project-evc-revision = Project revision { $revision } · Reporting date { $date }
project-evc-measures-label = Performance measures for Goals
project-evc-goal-key-result = Goal key result ID
project-evc-export-snapshot = Export snapshot
project-evc-exporting = Exporting reporting snapshot…
project-evc-exported = Reporting snapshot exported.
project-evc-export-failed = Could not export the reporting snapshot: { $error }
project-evc-publish-goals = Publish selected to Goals
project-evc-publishing = Publishing selected measures…
project-evc-published = Published { $count } measure(s) at project revision { $revision }, reporting date { $date }.
project-evc-publish-failed = Could not publish measures.
project-evc-select-measure = Select at least one performance measure.
project-evc-published-title = Published measures
project-evc-no-publications = No measures have been published to Goals yet.
project-evc-missing-inputs = Missing inputs
project-evc-work-intervals = Work intervals
project-evc-published-measure = Measure
project-evc-published-value = Value
project-evc-published-unit = Unit
project-evc-published-revision = Project revision
project-evc-published-date = Reporting date
project-evc-published-baseline = Baseline revision
project-loading-earned-value = Loading earned value…
project-earned-value-unavailable = Earned value is unavailable for this project.
project-earned-value-title = Earned value report
project-evc-source = Status date { $status } · Approved baseline { $slot } r{ $revision } · Currency { $currency } · Method { $method }
project-evc-missing-baseline = No approved baseline is available; planned value and baseline-based figures are incomplete.
project-evc-bac = Budget at completion
project-evc-pv = Planned value
project-evc-ev = Earned value
project-evc-ac = Actual cost
project-evc-sv = Schedule variance (cost units)
project-evc-cv = Cost variance
project-evc-spi = Schedule performance index
project-evc-cpi = Cost performance index
project-evc-eac = Estimate at completion (constant CPI)
project-evc-etc = Estimate to complete
project-evc-vac = Variance at completion
project-calendar-delay = Calendar delay
project-source-completeness = Source completeness
project-report-warnings = Warnings
project-report-no-warnings = No warnings.
project-evc-packages-title = WBS packages (aggregate amounts)
project-package = Package
project-evc-detail-title = Task, resource and accrual drill-down
project-actual-work = Actual work
project-fixed-cost-accrual = Fixed cost accrual
project-resources-and-rates = Resources / rates
project-save-baseline-title = Save approved baseline: { $slot }
project-save-baseline-hint = Capturing a baseline records a dated, approved revision. Rescheduling later will not overwrite it.
project-baseline-author = Author
project-baseline-reason = Reason
project-baseline-approver = Approved by
project-save-baseline-confirm = Approve and save baseline
project-baseline-fields-required = Enter a reason and an approver to save the baseline.
project-baseline-saving = Saving approved baseline…
project-baseline-save-failed = Could not save the baseline.
project-baseline-saved = Baseline { $slot } revision { $revision } saved.
project-reschedule-title = Move remaining work
project-reschedule-hint = Incomplete work moves to the target working day. Actual work and approved baselines are preserved.
project-move-remaining-to = Move remaining work to
project-reschedule-confirm = Move remaining work
project-status-date-required = Set a status date first.
project-reschedule-saving = Moving remaining work…
project-reschedule-failed = Could not move remaining work.
project-reschedule-done = Moved remaining work on { $count } task(s).
project-handover-exported = Handover report exported for { $slot }.
project-handover-failed = Could not export the handover report: { $error }
project-reset-default-done = Default Entry split view restored.
project-status-date-failed = Could not set the status date.
project-status-date-saved = Status date set to { $date }.
project-edit-conflict = 项目已在其他位置更改。您的草稿已保留；保存前请重新加载。
project-edit-conflict-revisions = 预期修订 { $expected }，当前修订 { $current }。
project-predecessor-conflict = 该依赖关系与任务约束或截止日期冲突。
project-row-label = 第 { $row } 行
project-redo-done = 已重做。
project-paste-done = 已粘贴 { $rows } 行。
project-zoom-day = 日
project-gantt-week-label = 第 { $date } 周
project-gantt-quarter-label = 第 { $quarter } 季度 { $year }
project-gantt-keyboard-hint = Alt+左/右移动条形；Enter 选择任务。

# #4287 — 自然语言项目计划录入
project-intake-open = 用 AI 制定进度计划
project-intake-short = AI
project-intake-title = 用 AI 制定进度计划
project-intake-hint = 用自然语言描述项目。规划器会创建可编辑草稿；发布前不会向项目、分配或通知提交任何内容。
project-intake-suggestions-label = 示例请求
project-intake-example-schedule = 创建进度计划
project-intake-example-schedule-prompt = 为商用飞机开发制定进度计划，200 名工程师，36 个月完成。
project-intake-example-allocate = 分配团队
project-intake-example-allocate-prompt = 按角色分配团队并显示谁超负荷。
project-intake-example-delay = 解释延误
project-intake-example-delay-prompt = 解释项目延误以及是什么阻碍了截止日期。
project-intake-example-compare = 比较修订期限
project-intake-example-compare-prompt = 将修订期限与当前预测比较并显示差距。
project-intake-brief-label = 项目简介
project-intake-brief-placeholder = 示例：为商用飞机开发制定进度计划，200 名工程师，36 个月完成。
project-intake-submit = 创建草稿
project-intake-manual = 使用此简介手动继续
project-intake-drafts = 草稿
project-intake-resume = 继续
project-intake-no-drafts = 暂无规划草稿。
project-intake-nothing-committed = 录入期间不会创建项目行、分配或通知。
project-intake-constraints = 已知约束
project-intake-name = 草稿名称
project-intake-start-date = 开始日期
project-intake-target-finish = 结束日期
project-intake-horizon = 时间跨度（月）
project-intake-headcount = 人数上限
project-intake-budget = 预算
project-intake-currency = 货币
project-intake-calendar = 现场日历
project-intake-calendar-none = 标准日历
project-intake-calendar-site = 现场日历
project-intake-save-constraints = 保存约束
project-intake-roster = 团队
project-intake-roster-count = 团队快照 { $count } 人
project-intake-roster-missing = 未提供团队：按角色规划；具名分配不可用。
project-intake-missing-title = 规划器仍需核实的内容
project-intake-no-missing = 没有会改变结果的缺口。
project-intake-assumptions = 假设与限制
project-intake-tasks = 草稿任务
project-intake-followup = 后续说明或修改
project-intake-followup-placeholder = 添加约束或完善草稿，暂不提交。
project-intake-send = 更新草稿
project-intake-cancel = 取消草稿
project-intake-question-label = 提问而不更改计划
project-intake-question-placeholder = 谁超负荷了？
project-intake-ask = 提问
project-intake-status = 草稿状态
project-intake-cancelled = 草稿已取消。未向项目提交任何内容。
project-intake-loading = 正在加载草稿…
project-intake-saving = 正在更新草稿…
project-intake-asking = 正在检查草稿…
project-intake-error = 无法更新规划草稿。
project-intake-unavailable = 规划功能不可用。简介已保留；请手动继续。
project-intake-disabled = 自动化已禁用。简介已保留；请手动继续。
project-intake-viewer = 查看者权限为只读。简介已保留；请手动继续。
project-intake-conflict = 项目或草稿已更改。请重新加载草稿后再试。
project-intake-question-readonly = 只读回答；计划未更改。
project-intake-suggest-schedule = 用 AI 制定进度计划
project-intake-suggest-allocate = 分配团队
project-intake-suggest-delay = 解释延误
project-intake-suggest-deadline = 比较修订期限
project-intake-suggest-overloaded = 谁超负荷了？
project-intake-suggest-missing = 发布前显示缺少的信息

# #4278 — actuals entry, baseline revision comparison and export loss decision
project-record-actuals = 录入实际值
project-actuals-title = 录入实际值：{ $task }
project-actuals-hint = 输入实际进度、剩余工作和分期实际工时。保存前会标记不一致的值。
project-actuals-task = 任务
project-actuals-status-date = 状态日期
project-actuals-start = 实际开始
project-actuals-finish = 实际完成
project-actuals-remaining-duration = 剩余工期（天）
project-actuals-remaining-work = 剩余工作（小时）
project-actuals-physical = 实际完成百分比
project-actuals-percent-work = 工作完成百分比
project-actuals-percent-complete = 完成百分比
project-actuals-work = 分期实际工作（每行：YYYY-MM-DD=小时）
project-actuals-work-placeholder = 2026-03-02=8
project-actuals-work-invalid = 实际工作第 { $line } 行必须为 YYYY-MM-DD=小时 格式。
project-actuals-number-invalid = { $field } 必须是数字。
project-actuals-select-task = 请先选择包含任务的项目。
project-actuals-saving = 正在保存实际值…
project-actuals-saved = 已为 { $task } 保存实际值。
project-actuals-failed = 无法保存实际值。
project-actuals-confirm = 保存实际值
project-baseline-compare-title = 基准修订对比
project-baseline-compare-summary = 之前 r{ $previous }（{ $previousApprover }）→ 最新 r{ $latest }（{ $latestApprover }）
project-baseline-compare-changed = 修订间有 { $count } 个任务发生变化
project-baseline-compare-none = 两个修订之间没有任务值发生变化。
project-baseline-compare-work = 工作
project-baseline-compare-cost = 成本
project-export-csv-loss = 此格式无法保留已批准的基准或跟踪字段。受影响行：{ $rows }
project-export-csv-ack = 仍然导出精简 CSV
project-total-baseline-work = 基准工作
project-total-forecast-work = 预测工作

# #4276 — task scheduling, constraints and Task Inspector
project-schedule-direction = 排程方向
project-schedule-direction-forward = 从项目开始
project-schedule-direction-backward = 从项目完成
project-schedule-direction-failed = 无法更改排程方向：{ $error }
project-task-inspector = 任务检查器
project-task-scheduling = 排程
project-task-constraint = 约束
project-task-constraint-date = 约束日期
project-task-deadline = 截止日期
project-task-scheduling-save = 保存排程
project-task-scheduling-saving = 正在保存排程…
project-task-scheduling-saved = 排程已保存。
project-task-scheduling-failed = 无法保存排程：{ $error }
project-schedule-rules-ack = 我了解这些排程规则
project-schedule-rules-confirm = 应用此更改前，请检查并确认排程规则。
project-constraint-asap = 尽早开始
project-constraint-alap = 尽晚开始
project-constraint-snet = 开始不早于
project-constraint-snlt = 开始不晚于
project-constraint-fnet = 完成不早于
project-constraint-fnlt = 完成不晚于
project-constraint-mso = 必须开始于
project-constraint-mfo = 必须完成于
project-link-fs = 完成 → 开始
project-link-ss = 开始 → 开始
project-link-ff = 完成 → 完成
project-link-sf = 开始 → 完成
project-dependency-state-upcoming = 即将到来
project-dependency-state-satisfied = 已满足
project-dependency-state-blocking = 阻塞
project-conflict-cycle = 依赖循环
project-conflict-constraint = 约束冲突
project-conflict-start-no-later = 开始晚于最晚开始约束
project-conflict-finish-no-later = 完成晚于最晚完成约束
project-conflict-deadline = 超过截止日期
project-conflict-negative-float = 负时差
project-conflict-constraint-date-missing = 缺少约束日期
project-conflict-manual-constraint = 手动任务忽略约束
project-conflict-manual-link = 手动任务忽略链接
project-conflict-project-finish = 项目完成冲突
project-conflict-generic = 排程冲突
project-analysis-negative-float = 负时差
project-inspector-no-conflicts = 没有排程冲突。
project-inspector-none = 没有驱动前置任务
project-inspector-delays = 被此任务延迟
project-inspector-no-milestones = 没有下游里程碑。
project-inspector-driving-predecessor = 驱动前置任务
project-inspector-restriction = 控制约束
project-inspector-calendar = 控制日历
project-inspector-remaining-float = 剩余时差
project-inspector-dates = 计划开始 / 完成
project-inspector-conflicts = 冲突
project-inspector-dependencies = 依赖状态
project-inspector-downstream-milestones = 下游里程碑影响
project-task-calendar-task = 任务日历 { $uid }
project-task-calendar-project = 项目日历

project-accelerate-action = Simulate earlier delivery
project-accelerate-months = Months earlier
project-accelerate-title = Earlier delivery scenario
project-accelerate-select-project = Select a project to simulate earlier delivery.
project-accelerate-loading = Simulating earlier delivery…
project-accelerate-unavailable = Simulation unavailable: { $error }
project-accelerate-stale = The preview was discarded because the project changed.
project-accelerate-move-staff = { $task }: { $from } → { $to } ({ $hours }h)
project-accelerate-move-date = { $task }: { $from } → { $to }
project-accelerate-pin = Pin package
project-accelerate-pinned = Pinned: { $tasks }
project-accelerate-goal-line = { $title }: { $baseline } → { $projected }
project-accelerate-gap = Residual gap: { $days } working days (~{ $months } months)
project-accelerate-driving-path = Driving path
project-accelerate-bottleneck = Bottleneck
project-accelerate-peak-load = Peak load
project-accelerate-before = before
project-accelerate-cost-delta = Cost delta
project-accelerate-roster = Roster: { $count } existing people, no headcount increase
project-accelerate-moves = People moved / package changes
project-accelerate-risks = Residual risks
project-accelerate-assumptions = Evidence and assumptions
project-accelerate-goals = Linked Goals milestones
project-accelerate-compare = Compare in Tracking Gantt
project-accelerate-why = Why not earlier?
project-accelerate-approve = Approve selected revision
project-accelerate-reject-all = Reject all alternatives
project-accelerate-revision = Bound to revision { $revision }
project-accelerate-month-rule = Month-end rule: { $rule }
project-accelerate-original = Current finish
project-accelerate-requested = Requested finish
project-accelerate-feasible = Target feasible
project-accelerate-infeasible = Target infeasible
project-accelerate-baseline = Approved baseline
project-accelerate-earliest = Earliest legal finish: { $date }
project-accelerate-controlling = Controlling activities
project-accelerate-approve-required = Explicit approval is required before any change is saved.
project-accelerate-no-candidates = No legal alternative meets the requested date.
project-accelerate-compare-status = Showing { $candidate } against the unchanged plan in Tracking Gantt.
project-accelerate-no-gap = The requested date is already feasible within the existing roster.
project-accelerate-approve-confirm = Apply the selected alternative to the project? The original baseline and actuals are preserved.
project-accelerate-saving = Saving approved revision…
project-accelerate-approve-failed = Could not approve the selected alternative.
project-accelerate-approved = Approved and applied to revision { $revision }.
project-accelerate-rejected = All proposed alternatives rejected; the unchanged plan is kept.

# #4291 — generated Project plan review and exactly-once publication
project-planning-actions = Actions
project-planning-add-recipient = Add recipient
project-planning-approved-revision = Approving revision { $revision }
project-planning-approve-publish = 批准并发布
project-planning-assignments = Assignments
project-planning-assumptions = Assumptions
project-planning-before-after = Before { $beforeFinish } / { $beforeCost } → after { $afterFinish } / { $afterCost }
project-planning-binding = Bound to project { $project }, source revision { $source }, availability snapshot { $snapshot }
project-planning-booked = Booked (h)
project-planning-cancel = Cancel draft
project-planning-cancelled = Draft cancelled; nothing was published.
project-planning-capacity = Capacity (h)
project-planning-change-counts = +{ $added } added · -{ $removed } removed · ~{ $changed } changed
project-planning-change-summary = Change summary
project-planning-committed-ids = Committed tasks: { $tasks } · assignments: { $assignments } · resources: { $resources }
project-planning-committed-list = Committed IDs
project-planning-confirm-external = I have separate authorization to send external communications
project-planning-confirm-review = I reviewed the changed proposal and its conflicting rows.
project-planning-conflicts = The plan changed and needs review before publishing:
project-planning-cost-detail = Partial: { $unrated }h unrated, { $unstaffed }h unstaffed
project-planning-critical-path = Critical path
project-planning-dates = Dates
project-planning-dates-affected = Dates affected
project-planning-dates-value = { $start } → { $finish } (target { $target })
project-planning-downstream = Downstream actions
project-planning-draft-meta = Draft revision { $revision } · { $status }
project-planning-edit-failed = Could not update the row: { $error }
project-planning-edit-saved = Plan draft updated.
project-planning-effort = Effort range (h)
project-planning-empty = No generated plan drafts to review.
project-planning-empty-rows = No rows.
project-planning-estimate-cost = Estimated cost
project-planning-estimate-work = Estimated work
project-planning-existing-project = Existing project { $id }
project-planning-export = Export capabilities
project-planning-gantt = Gantt
project-planning-goal-id = Goal ID
project-planning-goal-link = Goal { $goal } (milestone { $milestone })
project-planning-goal-required = Enter a Goal ID for every selected milestone link.
project-planning-goals-links = Goals links
project-planning-goals-preview = Selected milestone links: { $count }. Publishing never accepts a gate, changes a KPI or replaces an approved target.
project-planning-hours = Hours
project-planning-load-failed = Could not load the plan draft.
project-planning-loading = Loading plan draft…
project-planning-locked = Locked
project-planning-milestones = Dated milestones
project-planning-missing = Missing evidence and invalid inputs
project-planning-mpp-label = Native MPP: { $state }
project-planning-new-project = New project
project-planning-no-assumptions = No assumptions recorded.
project-planning-no-overloads = No capacity overloads.
project-planning-notification-queued = Queued after publication.
project-planning-notifications = Optional notifications
project-planning-open = Review plan
project-planning-open-project = Open project
project-planning-overload = Overload (h)
project-planning-overloads = Overloads
project-planning-people = People
project-planning-picker-title = Generated plan drafts
project-planning-pinned = Pinned
project-planning-preview-only = Preview only; not queued.
project-planning-project = Project
project-planning-published = Published revision { $revision } to project { $project }.
project-planning-publish-failed = Could not publish the plan: { $error }
project-planning-publish-progress = Publishing plan…
project-planning-recipient-email = Email
project-planning-recipient-message = Message
project-planning-recipient-name = Name
project-planning-recipient-preview = Preview recipients and content
project-planning-reconciliation = Reconciliation: { $state }
project-planning-remaining = Remaining (h)
project-planning-rerun-done = Selected packages rerun.
project-planning-rerun-failed = Could not rerun packages: { $error }
project-planning-rerun-hint = Selected packages rerun; pinned decisions stay locked.
project-planning-rerun-selected = Rerun selected packages
project-planning-resource = Resource
project-planning-resource-usage = Resource Usage
project-planning-retry-done = Downstream work retried without recreating the project.
project-planning-retry-downstream = Retry failed downstream work
project-planning-role = Role
project-planning-row-error = Row { $row }: { $message }
project-planning-scope = Scope
project-planning-select-goal = Link milestone { $name } to Goal
project-planning-shortfall = Shortfall: { $days } working day(s)
project-planning-supported = supported
project-planning-title = Plan review
project-planning-unfilled = Unfilled roles
project-planning-units = Units
project-planning-unsupported = unsupported
project-planning-week = Week
project-planning-xml-label = Project XML (.xml): { $state }
project-link-filtered = 该任务或里程碑被当前筛选条件隐藏。
project-link-archived = 该任务或里程碑已归档。
project-link-removed = 该任务或里程碑已不在该项目中。
project-link-inaccessible = 你无权打开该任务或里程碑。

# #4442 — 发布职位、申请表单和站点地图。

## HR 发布控制
hr-vacancy-public-page = 公开页面
hr-vacancy-publish = 发布公开页面
hr-vacancy-update-public = 更新公开页面
hr-vacancy-withdraw-public = 撤回公开页面
hr-vacancy-publish-title = 发布公开职位
hr-vacancy-edit-public-title = 编辑公开职位
hr-vacancy-public-state = 公开页面
hr-vacancy-public-published = 已发布公开页面
hr-vacancy-public-closed = 已从公开网站撤回
hr-vacancy-public-internal = 仅内部 — 无公开页面
hr-vacancy-public-create-hint = 只有在准备好显示在公开招聘页面时才发布此职位。
hr-vacancy-public-url = 公开 URL
hr-vacancy-public-open = 打开公开页面
hr-vacancy-public-saved = 公开页面已保存。
hr-vacancy-public-save-failed = 无法保存公开页面。
hr-vacancy-public-withdrawn = 公开页面已撤回。新申请已关闭。
hr-vacancy-public-withdraw-failed = 无法撤回公开页面。
hr-vacancy-public-withdraw-confirm = 撤回此公开页面？新申请将立即停止。
hr-vacancy-employer-label = 雇主
hr-vacancy-description-label = 描述
hr-vacancy-duties-label = 职责
hr-vacancy-location-label = 地点
hr-vacancy-work-mode-label = 工作方式
hr-vacancy-work-mode-onsite = 现场
hr-vacancy-work-mode-hybrid = 混合
hr-vacancy-work-mode-remote = 远程
hr-vacancy-employment-type-label = 雇佣类型
hr-vacancy-employment-temporary = 临时
hr-vacancy-language-label = 公开页面语言
hr-vacancy-deadline-label = 申请截止日期
hr-vacancy-deadline-hint = 可选。此日期后停止接受申请。
hr-vacancy-employer-required = 请输入雇主名称。
hr-vacancy-description-required = 请输入描述。
hr-vacancy-duties-required = 请输入职责。
hr-vacancy-location-required = 请输入地点或选择远程。
hr-vacancy-publish-note = 发布后会创建公开页面。HR 内部备注保持私密。
hr-vacancy-internal-note-public = 已保存为内部职位。在您明确发布之前不会创建公开页面。
hr-vacancy-applications-title = 申请
hr-vacancy-applications-count = { $count } 份申请
hr-vacancy-applications-empty = 尚未收到申请。
hr-vacancy-applications-restricted = 查看申请需要 HR 管理员权限。
hr-vacancy-applications-load-failed = 无法加载申请。
hr-vacancy-applications-derived-note = 计数来自为该职位存储的申请。筛选、面试和录用阶段未存储。
hr-vacancy-applications-col-name = 候选人
hr-vacancy-applications-col-email = 电子邮箱
hr-vacancy-applications-col-date = 接收时间

## 公开招聘页面
hr-careers-open-positions = 在招职位
hr-careers-list-description = 该组织当前在招的职位。
hr-careers-list-empty-note = 该组织没有已发布的职位。
hr-careers-no-openings = 当前没有在招职位。
hr-careers-back = 所有在招职位
hr-careers-employer = 雇主
hr-careers-department = 部门
hr-careers-location = 地点
hr-careers-location-remote = 远程
hr-careers-work-mode = 工作方式
hr-careers-work-mode-onsite = 现场
hr-careers-work-mode-hybrid = 混合
hr-careers-work-mode-remote = 远程
hr-careers-employment-type = 雇佣类型
hr-careers-employment-full-time = 全职
hr-careers-employment-part-time = 兼职
hr-careers-employment-contractor = 合同工
hr-careers-employment-intern = 实习生
hr-careers-employment-temporary = 临时
hr-careers-posted = 发布日期
hr-careers-deadline = 申请截止
hr-careers-about = 职位介绍
hr-careers-duties = 职责
hr-careers-apply-title = 申请此职位
hr-careers-contact-hint = 我们仅使用您的联系方式来审核和回复此申请。
hr-careers-privacy = 您的姓名、电子邮箱、电话和留言仅为此职位存储，仅授权 HR 审核人员可见。
hr-careers-label-name = 姓名
hr-careers-label-email = 电子邮箱
hr-careers-label-phone-optional = 电话（可选）
hr-careers-label-message-optional = 求职信（可选）
hr-careers-form-errors = 请修正高亮的字段。
hr-careers-submit = 提交申请
hr-careers-confirmation = 谢谢 — 我们已收到您的申请。
hr-careers-confirmation-note = 您可以关闭此页面。我们将通过您提供的联系方式与您联系。
hr-careers-closed-title = 职位已关闭
hr-careers-closed-message = 此职位已不再接受申请。
hr-careers-not-found-title = 未找到职位
hr-careers-not-found-message = 此职位不存在或不可用。
hr-careers-rate-limited-title = 请求过多
hr-careers-rate-limited-message = 请稍候再提交。
hr-careers-unavailable-title = 暂时不可用
hr-careers-unavailable-message = 目前无法加载招聘页面。
hr-careers-error-name = 请输入您的姓名。
hr-careers-error-email = 请输入有效的电子邮箱。
hr-careers-error-phone = 请输入有效的电话号码。
hr-careers-error-message = 求职信过长。
hr-careers-error-long = 此字段过长。

# Missing user-facing strings added for UI coverage
editor-shared-leave-recovery = 恢复本地草稿前，请先退出共享编辑。
project-intake-summary = { $tasks } 项任务，预计完成 { $finish }，修订 { $revision }
slides-files-new = 新建演示文稿
slides-open-device = 从设备打开
slides-open-drive = 从 Drive 打开
slides-open-recent = 最近
slides-files-actions = 演示文稿操作
slides-files-search-label = 搜索演示文稿
slides-files-search-placeholder = 搜索演示文稿
slides-files-empty-recent = 没有最近的演示文稿。
slides-files-browse = 浏览
slides-files-empty = 还没有演示文稿。请新建一个，或从此设备或 Drive 打开 PowerPoint 文件。
slides-files-permission = 登录以查看您的演示文稿。
slides-files-unavailable = 演示文稿当前不可用。请检查连接后重试。
slides-files-read-failure = 无法读取演示文稿列表。请重试。
slides-file-last-opened-unknown = 未知
slides-file-meta = 来源：Drive · 上次打开：{when} · 位置：我的云端硬盘
slides-file-actions-menu = 文件操作
slides-files-search-empty = 没有与搜索匹配的演示文稿。
slides-drive-loading = 正在从 Drive 加载文件…
slides-drive-empty = Drive 中没有 PowerPoint 文件。
slides-drive-file-meta = Drive · {location}
slides-zoom-reset = 100%
slides-filmstrip-save-order = 保存顺序
campaigns-action-pause = 暂停
campaigns-action-download-eml = 下载 EML
campaigns-eml-unavailable = 此活动未保存 EML 快照。
campaigns-action-resume = 继续
campaigns-action-stop = 停止
campaigns-add-recipients = 添加收件人
campaigns-add-recipients-prompt = 请添加收件人邮箱，用逗号或换行分隔
campaigns-add-recipients-empty = 请输入至少一个邮箱地址。
campaigns-recipients-added = 已添加 {added} 位收件人；跳过 {skipped} 个重复地址。
campaigns-add-recipients-failed = 无法添加收件人：{message}
campaigns-add-recipients-invalid = 这些邮箱地址无效：{list}
campaigns-control-failed = 无法更新活动：{message}
campaigns-paused = 活动已暂停。
campaigns-resumed = 活动已继续。
campaigns-stopped = 活动已停止。
campaigns-control-done = 活动已更新。
project-import-preview-source-kind = 来源类型
project-import-preview-schedule-precision = 进度计划精度
project-import-preview-save-status = 内部保存状态
project-import-preview-output-filename = 输出文件名
project-import-preview-affected-tasks = 预计受影响的任务
project-import-preview-blocked = 无法应用此修订
project-import-restore-action = 恢复上一修订
project-import-restored = 已将上一修订恢复为修订 {revision}。
project-import-preview-stale = 预览已过期。应用前请重新预览此修订。
project-import-approval-required = 请重新预览此修订，以在应用前获取最新批准。
docs-comment = 评论
docs-compare-failed = 比较失败：{error}
docs-compare-ids-required = 需要两个文档 ID。
docs-compare-no-differences = 未发现差异。
docs-compare-running = 正在比较…
docs-export-replacements = 已应用替换：{count}
docs-open-from-drive-failed = 从 Drive 打开失败：{error}
docs-opened-from-drive = 已从 Drive 打开
docs-page-count = {count} 页
docs-status-offline = 离线
docs-status-online = 在线
docs-word-count = {count} 个词
sheet-advanced-ranges = 高级操作
sheet-ai-assistant = AI 助手
sheet-array-formulas = 数组公式
sheet-bold = 粗体
sheet-charts = 图表
sheet-comments = 评论
sheet-conditional-format = 条件格式
sheet-custom-format = 自定义数字格式
sheet-data-validation = 数据验证
sheet-external-links = 外部链接
sheet-find-replace = 查找和替换
sheet-insert-chart = 插入图表
sheet-invalid-value = 无效值
sheet-italic = 斜体
sheet-loading = 加载中...
sheet-merge-cells = 合并单元格
sheet-merge-refresh-failed = 合并后无法刷新工作表
sheet-my-sheets = 我的工作表
sheet-named-ranges = 命名区域
sheet-new = + 新建
sheet-none = 尚无电子表格。创建一个即可开始。
sheet-panel-load-error = 加载面板时出错。
sheet-print = 打印
sheet-protection = 保护
sheet-sheets-count = {count} 个工作表
sheet-sidebar-load-error = 加载工作表时出错。
sheet-sidebar-load-first = 请先加载电子表格。
sheet-strikethrough = 删除线
sheet-tab-add = 新建工作表
sheet-tab-confirm-delete = 删除工作表 {name}？
sheet-tab-delete = 删除工作表
sheet-underline = 下划线
sheet-untitled = 无标题电子表格
sheet-validations = 验证
slides-save-failed = 保存失败：{error}
slides-saving = 正在保存…
tasks-status-awaiting = 等待中
tasks-status-blocked = 已阻塞
tasks-status-complete = 已完成
tasks-status-paused = 已暂停
tasks-status-running = 运行中
slides-ai-failed = 无法生成幻灯片。请重试。
slides-ai-generating = 正在生成幻灯片…
slides-ai-prompt-required = 继续前请先描述演示文稿。
slides-input-destination = 幻灯片演示文稿
slides-default-title = 无标题演示文稿
slides-opened = 已打开演示文稿
slides-deck-not-found = 找不到演示文稿
slides-open-file = 文件
slides-open-permission = 登录以打开 { $file }。当前演示文稿未被更改。
slides-open-too-large = { $file } 太大，无法导入。当前演示文稿未被更改。
slides-open-drive-missing = 在 Drive 中找不到 { $file }。当前演示文稿未被更改。
slides-open-offline = 您似乎处于离线状态。未打开 { $file }，当前演示文稿未被更改——请在联网后重试。
slides-open-invalid = 无法打开 { $file }。它可能已损坏、受密码保护，或不是受支持的演示文稿文件。当前演示文稿未被更改。
slides-open-temporary = 现在无法打开 { $file }。当前演示文稿未被更改——请重试。
slides-open-failed = 无法打开 { $file }。当前演示文稿未被更改。
slides-open-unsupported = { $file } 不是受支持的演示文稿文件。请选择 .pptx 文件。
slides-open-cancelled = 已取消打开——保留了当前演示文稿。
slides-open-importing = 正在导入 { $file }…
slides-opened-from-drive = 已从 Drive 打开

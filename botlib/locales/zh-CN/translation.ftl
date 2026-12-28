# =============================================================================
# General Bots — zh-CN — 翻译工作台 (#3096)
#
# English is the source of truth: botlib/locales/en/translation.ftl owns the
# keys; this file only translates them, never invents one.
# =============================================================================

# -----------------------------------------------------------------------------
# 界面结构
# -----------------------------------------------------------------------------
translation-title = 翻译
translation-subtitle = 翻译文档、审阅每个片段并批准版本。
translation-refresh = 刷新
translation-new-draft = 新建草稿
translation-review = 审阅
translation-drafts = 草稿
translation-drafts-empty = 还没有草稿。
translation-segments = 片段
translation-segments-empty = 此草稿没有片段。
translation-segments-count = 片段：{ $count }
translation-review-empty = 新建草稿或从列表中选择一个。
translation-versions = 版本
translation-versions-empty = 还没有已批准的版本。
translation-export-empty = 还没有可导出的内容。

# -----------------------------------------------------------------------------
# 输入面板
# -----------------------------------------------------------------------------
translation-field-title = 标题
translation-field-title-placeholder = 未命名草稿
translation-field-source = 源文本
translation-field-source-placeholder = 粘贴要翻译的文本
translation-field-source-language = 源语言
translation-field-target-language = 目标语言
translation-field-strategy = 策略
translation-field-mode = 模式
translation-field-glossaries = 术语表
translation-field-glossary-name = 术语表名称
translation-field-glossary-terms = 术语
translation-field-glossary-terms-placeholder = 每行一条：源 = 目标
translation-mode-fast = 快速
translation-mode-faithful = 精确
translation-mode-hint = 快速模式一遍完成翻译。精确模式会在每个片段上强制使用术语表。
translation-glossary-new = 添加术语
translation-glossary-none = 还没有术语表。
translation-glossary-required = 精确模式需要术语表或至少一个术语。
translation-glossary-skipped = 跳过的行：{ $count }
translation-source-lang-auto = 自动检测

# -----------------------------------------------------------------------------
# 操作
# -----------------------------------------------------------------------------
translation-action-detect = 检测语言
translation-action-start = 创建草稿
translation-action-translate = 翻译
translation-action-cancel = 取消运行
translation-action-approve = 批准版本
translation-action-save = 保存
translation-action-restore = 恢复
translation-action-create-glossary = 保存术语表
translation-action-export-csv = 导出 CSV
translation-action-export-text = 导出文本

# -----------------------------------------------------------------------------
# 审阅
# -----------------------------------------------------------------------------
translation-col-position = 位置
translation-col-source = 源
translation-col-target = 目标
translation-col-status = 状态
translation-detected = 检测到：{ $language }（{ $confidence }%）
translation-detected-none = 尚未检测语言。
translation-approve-note = 批准备注
translation-approve-note-placeholder = 变更说明（用于审计）
translation-meta-pair = { $source } 到 { $target }
translation-meta-version = 版本 { $version }
translation-meta-cost = 费用：{ $cost } { $unit }
translation-unit-usd = USD

# -----------------------------------------------------------------------------
# 预算
# -----------------------------------------------------------------------------
translation-budget-unlimited = 预算：不限
translation-budget-left = 剩余预算：{ $amount }
translation-budget-reached = 预算已用尽

# -----------------------------------------------------------------------------
# 片段与运行状态
# -----------------------------------------------------------------------------
translation-status-pending = 待处理
translation-status-translated = 已翻译
translation-status-edited = 已编辑
translation-status-draft = 草稿
translation-status-approved = 已批准
translation-run-queued = 排队中
translation-run-running = 运行中
translation-run-done = 已完成
translation-run-failed = 失败
translation-run-cancelled = 已取消

# -----------------------------------------------------------------------------
# 提示与拒绝
# -----------------------------------------------------------------------------
translation-notice-started = 草稿已创建。
translation-notice-translating = 正在翻译。每个片段准备就绪后立即显示。
translation-notice-translated = 翻译已完成。
translation-notice-approved = 版本已批准。
translation-notice-restored = 版本已恢复。
translation-notice-saved = 片段已保存。
translation-notice-glossary = 术语表已保存。
translation-empty-source = 请先粘贴要翻译的文本。
translation-empty-glossary = 无法从该文本中读取任何术语对。
translation-error-generic = 工作台无法完成该请求。
translation-error-access-denied = 您无权访问此翻译工作区。
translation-error-no-provider = 此机器人未配置翻译提供方。
translation-error-budget = 本次运行的翻译预算已用尽。
translation-error-nothing-pending = 此草稿的所有片段都已翻译。

# -----------------------------------------------------------------------------
# 术语表审查 (#3544)
# -----------------------------------------------------------------------------
translation-glossary-differences = 术语表差异
translation-glossary-difference = { $source } 应为 { $target }
translation-action-resolve = 应用术语
translation-notice-resolved = 已应用术语表术语。
translation-error-difference = 该术语表差异已不再适用。

# ---------------------------------------------------------------------------
# #3533-#3547 utility app interaction improvements
# ---------------------------------------------------------------------------
translation-next-unreviewed = 下一个未审核
translation-direction = { $source } → { $target }
translation-estimate-done = 没有待处理的付费操作。
translation-estimate-usage = 预计用量：{ $count } 个片段约 { $tokens } 个 token
translation-review-complete = 审核完成。没有待审核的片段。
translation-review-wrap = 已到达审核末尾。返回第一个未审核片段。

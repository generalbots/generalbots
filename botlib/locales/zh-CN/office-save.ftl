# =============================================================================
# General Bots — zh-CN — 办公套件保存/导出结果 (#3270)
# 占位符（{path}、{count}、{reason}、{code}、{fidelity}）会保留。
# =============================================================================

office-save-title-saved = 已保存
office-save-title-degraded = 已保存，但有警告
office-save-title-failed = 保存失败
office-save-title-exported = 已导出
office-save-title-export-degraded = 已导出，但有警告

office-save-target-in-place = 已写入原文件：{path}
office-save-target-copy = 已写入副本：{path}（打开的文件保持不变）
office-save-target-model-only = 仅保存在 General Bots 中 — 此项目没有可更新的 Drive 文件。
office-save-target-unknown = 服务器未说明写入了哪个文件。
office-save-export-file = 文件：{path}

office-save-fidelity-preserved = 保真度：已保留 — 原始包保持不变
office-save-fidelity-regenerated = 保真度：已重新生成 — 从编辑器模型重建
office-save-fidelity-regenerated-theme = 保真度：已重新生成 — 重建并保留原始主题
office-save-fidelity-in-place = 保真度：原文件 — 已修改打开的文件
office-save-fidelity-model-only = 保真度：仅编辑器模型
office-save-fidelity-not-written = 保真度：未写入 Drive
office-save-fidelity-unknown = 保真度：{fidelity}

office-save-reason = 原因：{reason}
office-save-reason-structural-change = 幻灯片结构已改变
office-save-reason-text-patch-failed = 无法修改原始包
office-save-reason-source-unreadable = 无法读取原始包
office-save-reason-no-source-package = 未保留原始包
office-save-reason-write-failed = 无法写入 Drive 文件
office-save-reason-export-failed = 无法生成导出文件
office-save-reason-bucket-not-writable = 源存储桶不可写入
office-save-reason-no-snapshot = 未保留源工作簿
office-save-reason-non-ooxml-source = 源文件不是 OOXML 包

office-save-cells-preserved = 按字节保留的单元格：{count}
office-save-cells-reemitted = 重新输出的单元格：{count}

office-save-warning-degraded = 源文件的部分格式可能丢失。
office-save-warning-not-written = 编辑器内容已保存，但 Drive 文件未更新。
office-save-warning-rich-text-flattened = 富文本已转换为纯文本。
office-save-warning-formula-structure-lost = 公式的共享/数组结构已丢失。
office-save-warning-worksheet-not-patched = 某个工作表部分未被修改；其单元格可能与编辑器不一致。
# #3301 — a refused write-back: the untouched file, the reason and the
# change that could not be preserved.
office-save-target-untouched = 打开的文件未被修改：{path}
office-save-reason-doc-save-fidelity-refused = 无法在不丢失格式的情况下重写该文件
office-save-reason-package-not-refreshed = 无法刷新已存储的 Word 包
office-save-reason-not-representable = Docs 只能写回 .docx 和 .html 文件
office-save-reason-regenerate-failed = 无法根据文本重建文档
office-save-patch-not-preserved = 无法保留的更改：
office-save-patch-paragraph-count-drift = 文件有 {source} 个段落，编辑器有 {model} 个：按位置匹配会损坏文件。
office-save-patch-unpatchable-paragraph = 第 {paragraph} 段没有可在不破坏其格式的情况下重写的文本。
office-save-patch-package-unreadable = 无法读取已存储的包（{detail}）。
office-save-patch-table-style-change = 表 {table} 的样式或格式已更改，无法安全写回。
office-save-patch-table-structure-change = 表 {table} 的行、列、合并或单元格（包括空行）已更改，无法安全写回。
office-save-patch-docx-source-read-failed = 无法读取已存储的 Word 包（{detail}）。
office-save-patch-docx-source-missing = 缺少已存储的 Word 包（{detail}）。
office-save-patch-docx-preservation-conflict = 此编辑会分离受保护的内容，因此未修改已存储的 Word 包（{detail}）。
office-save-rebuild-copy-action = 保存重建的副本
office-save-rebuild-copy-detail = 打开的 Drive 文件将根据编辑器文本重建；不支持的表格格式将不会保留。
office-save-warning-unknown = 警告：{code}
office-save-more-warnings = 以及另外 {count} 条警告

office-save-dismiss = 关闭保存通知
office-save-no-report = 服务器未报告保存结果。

office-save-classification-export = 分类：{label}
office-save-classification-downgrade = 分类：{label} — 此导出未应用水印。
office-save-reason-source-conflict = 打开的文件在打开后已在 Drive 上更改
# #4690/#4691/#4693 — Sheets typed refusal reasons, next steps and localized failure.
office-save-reason-write-denied = 打开的文件为只读，或此账户无法覆盖它
office-save-reason-derived-reference = 由于更改后的公式引用了派生或无法追踪的引用（已定义名称、结构化表、溢出/数组范围、循环、外部工作簿或缺失的工作表），工作簿无法安全重写
office-save-reason-untraceable-reference = 无法离线追踪已定义名称或结构化表引用
office-save-reason-link-revoke-failed = 更新前无法撤销文件的共享链接
office-save-reason-storage-unavailable = 工作簿存储暂时不可用
office-save-reason-access-denied = 此账户没有执行此操作的权限
office-save-reason-not-found = 未找到工作簿
office-save-reason-preview-incomplete = 工作簿仍是首个窗口的预览，尚未完全加载
office-save-reason-resource-limit = 请求超出了电子表格的内存、大小或范围限制
office-save-reason-server-busy = 服务器正忙于另一个 Office 导出任务
office-save-reason-destination-exists = 副本目标已存在
office-save-reason-destination-mismatch = 副本目标不是规范的兄弟路径
office-save-reason-destination-unsafe = 副本目标不是安全的兄弟路径
office-save-reason-copy-unavailable = 此工作簿状态无法使用“保存副本”
office-save-reason-copy-invalid = 生成的副本不是有效的 OOXML 工作簿
office-save-reason-worksheet-protected = 工作表或范围受保护，无法进行此更改
office-save-reason-calculation-not-checked = 未检查已保存工作簿的计算新鲜度
office-save-failure-keeps-edits = Drive 文件未更新；你的编辑仍保留在工作模型中。
office-save-next-step = 下一步：{step}
office-save-next-step-write-denied = 使用“保存副本”写入同级工作簿，或向所有者申请编辑权限。
office-save-next-step-derived-reference = 移除或简化受影响的公式或引用，然后重试；你的编辑仍保留在工作模型中。
office-save-next-step-link-revoke-failed = 重试保存；如果仍失败，请让管理员检查文件的共享链接。
office-save-next-step-source-conflict = 再次保存前，重新加载最新的 Drive 文件或使用“保存副本”；你的编辑仍保留在工作模型中。
office-save-next-step-write-failed = 等待自动重试，或在连接恢复后再次保存；你的编辑仍保留在工作模型中。
office-save-next-step-storage-unavailable = 连接恢复后重试；你的编辑仍保留在工作模型中。
office-save-next-step-access-denied = 向工作簿所有者申请编辑权限，或使用正确的账户登录后重试。
office-save-next-step-not-found = 重试前重新加载工作簿列表或再次保存工作簿。
office-save-next-step-preview-incomplete = 等待完整工作簿加载完成，然后再次保存。
office-save-next-step-resource-limit = 减小工作簿大小、单元格数量或请求范围，然后重试。
office-save-next-step-server-busy = 等待几秒钟后重试；你的编辑仍保留在工作模型中。
office-save-next-step-destination-exists = 选择其他目标或移除现有文件，然后重试。
office-save-next-step-destination-mismatch = 使用保存状态提供的规范兄弟目标 .gbsheet.xlsx。
office-save-next-step-destination-unsafe = 使用保存状态提供的规范兄弟目标 .gbsheet.xlsx。
office-save-next-step-copy-unavailable = 再次保存工作簿，并使用只读拒绝后提供的复制操作。
office-save-next-step-copy-invalid = 重试复制；如果仍失败，请简化工作簿或联系支持。
office-save-next-step-worksheet-protected = 在所有者账户中解除受保护工作表或范围的锁定，然后重试。
office-save-next-step-generic = 检查错误，必要时重新加载最新版本，然后重试；你的编辑仍保留在工作模型中。
# #4721 Q05 — localized release-gate refusal reasons and explicit next steps.
office-save-reason-release-rollback = 发布回滚开关已停止新的 Rust Office 写入器
office-save-reason-release-config-invalid = Office 发布配置无效，新的 Rust 写入会以关闭方式失败
office-save-reason-release-feature-disabled = 此操作的 Rust Office 功能开关未启用
office-save-reason-release-tenant-not-opted-in = 此工作区未选择启用新的 Rust Office 写入器
office-save-reason-release-shadow-read-only = 影子模式仅以只读方式比较输出，无法保存更改
office-save-reason-release-capability-unavailable = 所选格式或操作不支持此新的 Rust Office 写入
office-save-reason-mpp-native-write-disabled = 已禁用 Microsoft Project (.mpp) 原生写入
office-save-next-step-release-rollback = 你的编辑已保留。请使用现有保存路由，或请管理员重新启用新的写入器；不会自动重试。
office-save-next-step-release-config-invalid = 你的编辑已保留。请管理员修正发布配置；未使用新的写入器。
office-save-next-step-release-feature-disabled = 你的编辑已保留。请使用现有保存路由，或请管理员为测试工作区启用该功能。
office-save-next-step-release-tenant-not-opted-in = 你的编辑已保留。请使用现有保存路由，或请管理员选择启用此测试工作区。
office-save-next-step-release-shadow-read-only = 你的编辑已保留。请使用现有保存路由；影子模式从不写入。
office-save-next-step-release-capability-unavailable = 你的编辑已保留。请使用现有保存路由；被拒绝的新写入器不会自动重试。
office-save-next-step-mpp-native-write-disabled = 请改为导出 Microsoft Project XML；你的编辑已保留，且未写入 .mpp 文件。
office-save-reason-block-patch-invalid = 紧凑块编辑与已保存的文档修订不匹配
office-save-next-step-block-patch-invalid = 请重新加载最新修订后重试编辑；你的本地更改仍保留在编辑器中。
office-save-reason-timing-change = 动画和切换效果的计时已更改

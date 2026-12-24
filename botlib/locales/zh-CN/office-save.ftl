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
office-save-fidelity-html = 保真度：HTML 副本 — 无 Office 包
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
office-save-warning-html-only = 打开的 Office 文件未更新；仅更改了 General Bots 副本。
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

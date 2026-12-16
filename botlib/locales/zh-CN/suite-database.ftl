db-generated = 已生成
db-null = NULL
db-explain-type = 解释此字段类型
db-field = 字段
db-type = 类型
db-before = 之前
db-new-value = 新值
db-stale-row = 此行的内容在你打开后已更改。当前值显示在“之前”，你的编辑已保留以供审阅。
db-save-failed = 无法保存该行：
db-nullable = 可为 NULL
db-new-row-hint = 主键和生成列由数据库填充。
db-select-field = 请先选择一个字段。
db-explain-type-hint = 仅共享表、列和类型。查询、行内容和键永远不会被发送。

db-context-none = 未选择字段
db-context-line = 数据库字段 {table}.{column} · 类型 {type} · {nullability}
db-chat-field-q = 解释此字段类型及其接受的值。
db-discard-changes = 放弃此行的未保存更改？
db-discard-title = 未保存的更改

db-required-field = {column} 为必填项。
db-invalid-number = {column} 必须是数字。
db-invalid-integer = {column} 必须是整数。
db-invalid-json = {column} 必须是有效的 JSON。
db-row-missing = 此行已不存在。请刷新表格后重试。

# CI i18n remediation
database-import-preparing = Preparing {file} for {table}…
database-import-canceled = Import canceled: {accepted} accepted, {pending} pending in {table}.
database-import-retry = Retry remaining
database-import-validation-stopped = Import validation stopped before writing: {error}
database-import-csv-read-failed = Could not read the CSV file.
database-import-start = Import
database-import-done = Imported
database-import-summary = Import {file} into {table}: {accepted} accepted, {failed} failed, {pending} pending
database-import-failed = Import failed
database-import-done-rows = Imported {count} rows into {table}.

db-composite-key-unsupported = 此表具有复合主键。由于编辑器无法安全地识别单行，这些行是只读的。

db-generated = 生成済み
db-null = NULL
db-explain-type = このフィールド型を説明
db-field = フィールド
db-type = 型
db-before = 変更前
db-new-value = 新しい値
db-stale-row = この行は開いた後に変更されました。現在の値は「変更前」に表示され、編集内容は確認用に保持されています。
db-save-failed = 行を保存できませんでした:
db-nullable = NULL 可
db-new-row-hint = 主キーと生成列はデータベースが入力します。
db-select-field = 先にフィールドを選択してください。
db-explain-type-hint = 共有されるのはテーブル、列、型のみです。クエリ、行の内容、キーは送信されません。

db-context-none = フィールドが選択されていません
db-context-line = データベースフィールド {table}.{column} · 型 {type} · {nullability}
db-chat-field-q = このフィールド型と受け付ける値の種類を説明してください。
db-discard-changes = この行の未保存の変更を破棄しますか？
db-discard-title = 未保存の変更

db-required-field = {column} は必須です。
db-invalid-number = {column} は数値でなければなりません。
db-invalid-integer = {column} は整数でなければなりません。
db-invalid-json = {column} は有効な JSON でなければなりません。
db-row-missing = この行はもう存在しません。テーブルを更新して再試行してください。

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

db-composite-key-unsupported = このテーブルには複合主キーがあります。エディターで 1 行を安全に特定できないため、行は読み取り専用です。

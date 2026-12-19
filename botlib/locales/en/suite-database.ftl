db-generated = generated
db-null = NULL
db-explain-type = Explain this field type
db-field = Field
db-type = Type
db-before = Before
db-new-value = New value
db-stale-row = This row changed since you opened it. The current values are shown in Before; your edits were kept for review.
db-save-failed = Could not save the row:
db-nullable = nullable
db-new-row-hint = Primary keys and generated columns are filled by the database.
db-select-field = Select a field first.
db-explain-type-hint = Only the table, column and type are shared. Queries, row contents and keys are never sent.

db-context-none = No field selected
db-context-line = Database field {table}.{column} · type {type} · {nullability}
db-chat-field-q = Explain this field type and what values it accepts.
db-discard-changes = Discard the unsaved changes to this row?
db-discard-title = Unsaved changes

db-required-field = {column} is required.
db-invalid-number = {column} must be a number.
db-invalid-integer = {column} must be a whole number.
db-invalid-json = {column} must be valid JSON.
db-row-missing = This row no longer exists. Refresh the table and try again.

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

db-composite-key-unsupported = This table has a composite primary key. Rows are read-only because the editor cannot identify one row safely.

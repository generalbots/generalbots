db-generated = generado
db-null = NULL
db-explain-type = Explicar este tipo de campo
db-field = Campo
db-type = Tipo
db-before = Antes
db-new-value = Valor nuevo
db-stale-row = Esta fila cambió desde que la abriste. Los valores actuales se muestran en Antes; tus ediciones se conservaron para revisión.
db-save-failed = No se pudo guardar la fila:
db-nullable = admite nulo
db-new-row-hint = Las claves primarias y columnas generadas las llena la base de datos.
db-select-field = Selecciona un campo primero.
db-explain-type-hint = Solo se comparten tabla, columna y tipo. Nunca se envían consultas, contenido de filas ni claves.

db-context-none = Ningún campo seleccionado
db-context-line = Campo de base de datos {table}.{column} · tipo {type} · {nullability}
db-chat-field-q = Explica este tipo de campo y qué valores acepta.
db-discard-changes = ¿Descartar los cambios no guardados de esta fila?
db-discard-title = Cambios sin guardar

db-required-field = {column} es obligatorio.
db-invalid-number = {column} debe ser un número.
db-invalid-integer = {column} debe ser un número entero.
db-invalid-json = {column} debe ser un JSON válido.
db-row-missing = Esta fila ya no existe. Actualiza la tabla e inténtalo de nuevo.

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

db-composite-key-unsupported = Esta tabla tiene una clave primaria compuesta. Las filas son de solo lectura porque el editor no puede identificar una fila de forma segura.

db-generated = генерируется
db-null = NULL
db-explain-type = Объяснить этот тип поля
db-field = Поле
db-type = Тип
db-before = Было
db-new-value = Новое значение
db-stale-row = Строка изменилась с момента открытия. Текущие значения показаны в «Было»; ваши правки сохранены для проверки.
db-save-failed = Не удалось сохранить строку:
db-nullable = допускает NULL
db-new-row-hint = Первичные ключи и генерируемые столбцы заполняет база данных.
db-select-field = Сначала выберите поле.
db-explain-type-hint = Передаются только таблица, столбец и тип. Запросы, содержимое строк и ключи никогда не отправляются.

db-context-none = Поле не выбрано
db-context-line = Поле базы {table}.{column} · тип {type} · {nullability}
db-chat-field-q = Объясни этот тип поля и какие значения он принимает.
db-discard-changes = Отменить несохранённые изменения этой строки?
db-discard-title = Несохранённые изменения

db-required-field = {column} обязательно для заполнения.
db-invalid-number = {column} должно быть числом.
db-invalid-integer = {column} должно быть целым числом.
db-invalid-json = {column} должно быть допустимым JSON.
db-row-missing = Эта строка больше не существует. Обновите таблицу и повторите попытку.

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

db-composite-key-unsupported = У этой таблицы составной первичный ключ. Строки доступны только для чтения, потому что редактор не может надежно определить одну строку.

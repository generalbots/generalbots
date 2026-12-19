db-generated = generiert
db-null = NULL
db-explain-type = Diesen Feldtyp erklären
db-field = Feld
db-type = Typ
db-before = Vorher
db-new-value = Neuer Wert
db-stale-row = Diese Zeile hat sich seit dem Öffnen geändert. Die aktuellen Werte stehen unter Vorher; deine Änderungen wurden zur Prüfung behalten.
db-save-failed = Die Zeile konnte nicht gespeichert werden:
db-nullable = NULL erlaubt
db-new-row-hint = Primärschlüssel und generierte Spalten füllt die Datenbank.
db-select-field = Wähle zuerst ein Feld.
db-explain-type-hint = Nur Tabelle, Spalte und Typ werden geteilt. Abfragen, Zeileninhalte und Schlüssel werden nie gesendet.

db-context-none = Kein Feld ausgewählt
db-context-line = Datenbankfeld {table}.{column} · Typ {type} · {nullability}
db-chat-field-q = Erkläre diesen Feldtyp und welche Werte er akzeptiert.
db-discard-changes = Nicht gespeicherte Änderungen an dieser Zeile verwerfen?
db-discard-title = Nicht gespeicherte Änderungen

db-required-field = {column} ist erforderlich.
db-invalid-number = {column} muss eine Zahl sein.
db-invalid-integer = {column} muss eine ganze Zahl sein.
db-invalid-json = {column} muss gültiges JSON sein.
db-row-missing = Diese Zeile existiert nicht mehr. Tabelle aktualisieren und erneut versuchen.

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

db-composite-key-unsupported = Diese Tabelle hat einen zusammengesetzten Primärschlüssel. Zeilen sind schreibgeschützt, weil der Editor keine Zeile sicher identifizieren kann.

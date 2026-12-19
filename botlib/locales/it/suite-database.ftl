db-generated = generato
db-null = NULL
db-explain-type = Spiega questo tipo di campo
db-field = Campo
db-type = Tipo
db-before = Prima
db-new-value = Nuovo valore
db-stale-row = Questa riga è cambiata da quando l’hai aperta. I valori attuali sono in Prima; le tue modifiche sono state mantenute per la revisione.
db-save-failed = Impossibile salvare la riga:
db-nullable = ammette NULL
db-new-row-hint = Le chiavi primarie e le colonne generate sono compilate dal database.
db-select-field = Seleziona prima un campo.
db-explain-type-hint = Sono condivisi solo tabella, colonna e tipo. Query, contenuto delle righe e chiavi non vengono mai inviati.

db-context-none = Nessun campo selezionato
db-context-line = Campo database {table}.{column} · tipo {type} · {nullability}
db-chat-field-q = Spiega questo tipo di campo e quali valori accetta.
db-discard-changes = Ignorare le modifiche non salvate di questa riga?
db-discard-title = Modifiche non salvate

db-required-field = {column} è obbligatorio.
db-invalid-number = {column} deve essere un numero.
db-invalid-integer = {column} deve essere un numero intero.
db-invalid-json = {column} deve essere un JSON valido.
db-row-missing = Questa riga non esiste più. Aggiorna la tabella e riprova.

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

db-composite-key-unsupported = Questa tabella ha una chiave primaria composta. Le righe sono di sola lettura perché l’editor non può identificare una riga in modo sicuro.

# =============================================================================
# General Bots — it — Esito di salvataggio/esportazione della suite office (#3270)
# I segnaposto ({path}, {count}, {reason}, {code}, {fidelity}) sono conservati.
# =============================================================================

office-save-title-saved = Salvato
office-save-title-degraded = Salvato con un avviso
office-save-title-failed = Salvataggio non riuscito
office-save-title-exported = Esportato
office-save-title-export-degraded = Esportato con un avviso

office-save-target-in-place = Scritto nel file stesso: {path}
office-save-target-copy = Scritto come copia: {path} (il file aperto resta invariato)
office-save-target-model-only = Salvato solo in General Bots — questo elemento non ha un file Drive da aggiornare.
office-save-target-unknown = Il server non ha indicato quale file è stato scritto.
office-save-export-file = File: {path}

office-save-fidelity-preserved = Fedeltà: preservata — il pacchetto originale è stato mantenuto
office-save-fidelity-regenerated = Fedeltà: rigenerata — ricostruito dal modello dell'editor
office-save-fidelity-regenerated-theme = Fedeltà: rigenerata — ricostruito, tema originale mantenuto
office-save-fidelity-in-place = Fedeltà: nel file — il file aperto è stato modificato
office-save-fidelity-html = Fedeltà: copia HTML — nessun pacchetto Office
office-save-fidelity-model-only = Fedeltà: solo il modello dell'editor
office-save-fidelity-not-written = Fedeltà: non scritto su Drive
office-save-fidelity-unknown = Fedeltà: {fidelity}

office-save-reason = Motivo: {reason}
office-save-reason-structural-change = la struttura delle diapositive è cambiata
office-save-reason-text-patch-failed = non è stato possibile modificare il pacchetto originale
office-save-reason-source-unreadable = non è stato possibile leggere il pacchetto originale
office-save-reason-no-source-package = nessun pacchetto originale è stato conservato
office-save-reason-write-failed = non è stato possibile scrivere il file su Drive
office-save-reason-export-failed = non è stato possibile produrre l'esportazione
office-save-reason-bucket-not-writable = il bucket di origine non è scrivibile
office-save-reason-no-snapshot = nessuna cartella di lavoro di origine è stata conservata
office-save-reason-non-ooxml-source = il file di origine non è un pacchetto OOXML

office-save-cells-preserved = Celle mantenute identiche: {count}
office-save-cells-reemitted = Celle reemesse: {count}

office-save-warning-degraded = Parte della formattazione di origine potrebbe andare persa.
office-save-warning-not-written = Il contenuto dell'editor è stato salvato, ma il file Drive non è stato aggiornato.
office-save-warning-html-only = Il file Office aperto non è stato aggiornato; è cambiata solo la copia di General Bots.
office-save-warning-rich-text-flattened = Il testo formattato è stato ridotto a testo semplice.
office-save-warning-formula-structure-lost = La struttura condivisa/matriciale della formula è andata persa.
office-save-warning-worksheet-not-patched = Una parte del foglio non è stata modificata; le sue celle potrebbero non corrispondere all'editor.
# #3301 — a refused write-back: the untouched file, the reason and the
# change that could not be preserved.
office-save-target-untouched = Il file aperto non è stato modificato: {path}
office-save-reason-doc-save-fidelity-refused = non è stato possibile riscrivere il file senza perdere la formattazione
office-save-reason-package-not-refreshed = non è stato possibile aggiornare il pacchetto Word memorizzato
office-save-reason-not-representable = Docs può riscrivere solo file .docx e .html
office-save-reason-regenerate-failed = non è stato possibile ricostruire il documento dal testo
office-save-patch-not-preserved = Modifiche che non è stato possibile conservare:
office-save-patch-paragraph-count-drift = Il file ha {source} paragrafo/i e l'editor {model}: abbinarli per posizione danneggerebbe il file.
office-save-patch-unpatchable-paragraph = Il paragrafo {paragraph} non contiene testo riscrivibile senza distruggerne la formattazione.
office-save-patch-package-unreadable = Non è stato possibile leggere il pacchetto memorizzato ({detail}).
office-save-patch-table-style-change = La tabella {table} ha modificato lo stile o la formattazione, che non può essere riscritta in modo sicuro.
office-save-patch-table-structure-change = La tabella {table} ha modificato righe, colonne, unioni o celle (incluse le righe vuote), che non possono essere riscritte in modo sicuro.
office-save-patch-docx-source-read-failed = Non è stato possibile leggere il pacchetto Word memorizzato ({detail}).
office-save-patch-docx-source-missing = Il pacchetto Word memorizzato è mancante ({detail}).
office-save-patch-docx-preservation-conflict = La modifica scollegherebbe contenuti protetti, quindi il pacchetto Word memorizzato non è stato toccato ({detail}).
office-save-rebuild-copy-action = Salva una copia ricostruita
office-save-rebuild-copy-detail = Il file Drive aperto verrà ricostruito dal testo dell’editor; la formattazione di tabella non supportata non sarà conservata.
office-save-warning-unknown = Avviso: {code}
office-save-more-warnings = e altri {count} avvisi

office-save-dismiss = Chiudi l'avviso di salvataggio
office-save-no-report = Il server non ha indicato l'esito del salvataggio.

office-save-classification-export = Classificazione: {label}
office-save-classification-downgrade = Classificazione: {label} — la filigrana non è stata applicata a questa esportazione.
office-save-reason-source-conflict = il file aperto è cambiato su Drive dopo l’apertura

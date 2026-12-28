# =============================================================================
# General Bots — it — spazio di traduzione (#3096)
#
# English is the source of truth: botlib/locales/en/translation.ftl owns the
# keys; this file only translates them, never invents one.
# =============================================================================

# -----------------------------------------------------------------------------
# Struttura
# -----------------------------------------------------------------------------
translation-title = Traduzione
translation-subtitle = Traduci un documento, rivedi ogni segmento e approva una versione.
translation-refresh = Aggiorna
translation-new-draft = Nuova bozza
translation-review = Revisione
translation-drafts = Bozze
translation-drafts-empty = Nessuna bozza per ora.
translation-segments = Segmenti
translation-segments-empty = Questa bozza non ha segmenti.
translation-segments-count = Segmenti: { $count }
translation-review-empty = Avvia una bozza o scegline una dall'elenco.
translation-versions = Versioni
translation-versions-empty = Nessuna versione approvata per ora.
translation-export-empty = Niente da esportare per ora.

# -----------------------------------------------------------------------------
# Pannello di composizione
# -----------------------------------------------------------------------------
translation-field-title = Titolo
translation-field-title-placeholder = Bozza senza titolo
translation-field-source = Testo di partenza
translation-field-source-placeholder = Incolla il testo da tradurre
translation-field-source-language = Lingua di partenza
translation-field-target-language = Lingua di arrivo
translation-field-strategy = Strategia
translation-field-mode = Modalità
translation-field-glossaries = Glossari
translation-field-glossary-name = Nome del glossario
translation-field-glossary-terms = Termini
translation-field-glossary-terms-placeholder = Un termine per riga: partenza = arrivo
translation-mode-fast = Veloce
translation-mode-faithful = Fedele
translation-mode-hint = Veloce traduce in una passata. Fedele applica il glossario a ogni segmento.
translation-glossary-new = Aggiungi terminologia
translation-glossary-none = Nessun glossario per ora.
translation-glossary-required = La modalità fedele richiede un glossario o almeno un termine.
translation-glossary-skipped = Righe saltate: { $count }
translation-source-lang-auto = Rileva automaticamente

# -----------------------------------------------------------------------------
# Azioni
# -----------------------------------------------------------------------------
translation-action-detect = Rileva la lingua
translation-action-start = Crea bozza
translation-action-translate = Traduci
translation-action-cancel = Annulla l'esecuzione
translation-action-approve = Approva versione
translation-action-save = Salva
translation-action-restore = Ripristina
translation-action-create-glossary = Salva glossario
translation-action-export-csv = Esporta CSV
translation-action-export-text = Esporta testo

# -----------------------------------------------------------------------------
# Revisione
# -----------------------------------------------------------------------------
translation-col-position = Posizione
translation-col-source = Partenza
translation-col-target = Arrivo
translation-col-status = Stato
translation-detected = Rilevato: { $language } ({ $confidence }%)
translation-detected-none = Lingua non ancora rilevata.
translation-approve-note = Nota di approvazione
translation-approve-note-placeholder = Che cosa è cambiato, per lo storico
translation-meta-pair = Da { $source } a { $target }
translation-meta-version = Versione { $version }
translation-meta-cost = Costo: { $cost } { $unit }
translation-unit-usd = USD

# -----------------------------------------------------------------------------
# Budget
# -----------------------------------------------------------------------------
translation-budget-unlimited = Budget: illimitato
translation-budget-left = Budget residuo: { $amount }
translation-budget-reached = Budget esaurito

# -----------------------------------------------------------------------------
# Stati dei segmenti e delle esecuzioni
# -----------------------------------------------------------------------------
translation-status-pending = In attesa
translation-status-translated = Tradotto
translation-status-edited = Modificato
translation-status-draft = Bozza
translation-status-approved = Approvato
translation-run-queued = In coda
translation-run-running = In esecuzione
translation-run-done = Completato
translation-run-failed = Non riuscito
translation-run-cancelled = Annullato

# -----------------------------------------------------------------------------
# Avvisi e rifiuti
# -----------------------------------------------------------------------------
translation-notice-started = Bozza creata.
translation-notice-translating = Traduzione in corso. Ogni segmento appare appena è pronto.
translation-notice-translated = Traduzione completata.
translation-notice-approved = Versione approvata.
translation-notice-restored = Versione ripristinata.
translation-notice-saved = Segmento salvato.
translation-notice-glossary = Glossario salvato.
translation-empty-source = Incolla prima un testo da tradurre.
translation-empty-glossary = Non è stato possibile leggere nessuna coppia di termini da quel testo.
translation-error-generic = Lo spazio di lavoro non ha potuto completare quella richiesta.
translation-error-access-denied = Non hai accesso a questo spazio di lavoro di traduzione.
translation-error-no-provider = Per questo bot non è configurato nessun fornitore di traduzione.
translation-error-budget = Il budget di traduzione di questa esecuzione è esaurito.
translation-error-nothing-pending = Tutti i segmenti di questa bozza sono già tradotti.

# -----------------------------------------------------------------------------
# Revisione del glossario (#3544)
# -----------------------------------------------------------------------------
translation-glossary-differences = Differenze di glossario
translation-glossary-difference = { $source } deve essere { $target }
translation-action-resolve = Applica termine
translation-notice-resolved = Termine del glossario applicato.
translation-error-difference = Questa differenza di glossario non si applica più.

# ---------------------------------------------------------------------------
# #3533-#3547 utility app interaction improvements
# ---------------------------------------------------------------------------
translation-next-unreviewed = Prossimo da rivedere
translation-direction = { $source } → { $target }
translation-estimate-done = Nessuna operazione a pagamento in sospeso.
translation-estimate-usage = Utilizzo stimato: ~{ $tokens } token per { $count } segmento/i
translation-review-complete = Revisione completata. Non restano segmenti da rivedere.
translation-review-wrap = Fine della revisione. Torna al primo segmento da rivedere.

# #4001 — Vision: riaprire una scansione multipagina tramite ID job

vision-scan-heading = Scansiona documento
vision-scan-subtitle = Riapri una scansione di più pagine tramite ID job senza caricarla di nuovo.
vision-scan-choose = Scansiona documento
vision-scan-new = Nuova scansione…
vision-scan-new-hint = Carica di nuovo il file e avvia un nuovo job sul server.
vision-scan-hint = PDF, PNG, JPEG, GIF, WEBP o TIFF fino a 32 MB. Le scansioni multipagina vengono eseguite sul server; riapri una scansione tramite ID job senza caricarla di nuovo.
vision-scan-reopen-label = Riapri un job tramite ID
vision-scan-reopen-placeholder = Incolla un ID job
vision-scan-reopen = Riapri
vision-scan-retry-status = Riprova stato
vision-scan-recent-heading = Job di documenti recenti
vision-scan-status-queued = In coda
vision-scan-status-running = Scansione delle pagine
vision-scan-status-completed = Scansione completata
vision-scan-complete-with-failures = Completato con pagine non riuscite
vision-scan-status-failed = Scansione non riuscita
vision-scan-status-expired = Non più disponibile
vision-scan-status-read-failed = Stato non disponibile
vision-scan-status-unknown = Non registrato
vision-scan-status-waiting = In attesa del job
vision-scan-status-submitting = Invio…
vision-scan-status-submit-failed = Invio non riuscito
vision-scan-status-submit-unknown = Invio non confermato
vision-scan-status-invalid-id = ID job non valido
vision-scan-page-status-completed = Livello di testo
vision-scan-page-status-ocr-completed = OCR
vision-scan-page-status-failed = Non riuscita
vision-scan-output-text = Testo
vision-scan-output-markdown = Markdown
vision-scan-output-json = JSON
vision-scan-pages = {reported} di {total} pagine
vision-scan-pages-heading = Pagine
vision-scan-page = Pagina {page}
vision-scan-page-blocks = {count} blocco/i
vision-scan-failed-pages = Pagine non riuscite: {pages}
vision-scan-total-pages = {count} pagina/e
vision-scan-failed-count = {count} non riuscite
vision-scan-no-outputs = Per questo job non è ancora stato restituito testo, Markdown o JSON.
vision-scan-copy = Copia
vision-scan-copied = Copiato negli appunti
vision-scan-copy-failed = Impossibile copiare l'output
vision-scan-job-id = Job {id}
vision-scan-untitled = Documento
vision-scan-partial = Alcune pagine non sono riuscite. Gli output seguenti coprono solo le pagine riuscite; questo documento non è completo.
vision-scan-expired = Il job {id} non è più disponibile.
vision-scan-expired-hint = Il server conserva in memoria un numero limitato di job dei documenti e li elimina al riavvio o quando la coda è piena. Nulla è stato rielaborato automaticamente; scegli Nuova scansione per caricare di nuovo il documento.
vision-scan-read-failed = Non è stato possibile leggere lo stato del job. Non è stato effettuato un nuovo invio.
vision-scan-waiting-hint = L'invio è ancora in fase di conferma. Questa pagina continua a controllare l'elenco dei job senza caricare di nuovo il file.
vision-scan-submit-unknown-hint = La rete è caduta prima che il server confermasse il job. Potrebbe essere ancora in esecuzione; Riprova stato controlla i job recenti senza caricare di nuovo.
vision-scan-recent-failed = Impossibile caricare i job dei documenti recenti.
vision-scan-empty = Nessuna scansione di documenti registrata.
vision-scan-file-type = Scegli un PDF o un'immagine (PNG, JPEG, GIF, WEBP, TIFF).
vision-scan-file-size = File troppo grande (max. 32 MB).
vision-scan-file-read-failed = Impossibile leggere il file.
vision-scan-reading = Lettura del file…
vision-scan-invalid-id = ID job non valido

# CI i18n remediation
vision-tab-barcodes = Read codes

# #4788 — Vision MVP: explicit unsupported modes and honest permission/error states
vision-mode-notice-unsupported = Il riconoscimento per questa modalità non è ancora disponibile su questo server. Carica un'immagine per registrare prove verificabili e un esplicito risultato non supportato.
vision-analysis-sign-in = Accedi per analizzare le immagini.
vision-analysis-forbidden = Non hai l'autorizzazione per analizzare le immagini.
vision-analysis-invalid-image = Il server non ha potuto leggere questo file come immagine supportata.
vision-analysis-rate-limited = Troppe richieste. Attendi un momento e riprova.
vision-history-sign-in = Accedi per visualizzare la cronologia delle analisi.
vision-history-forbidden = Non hai l'autorizzazione per visualizzare questa cronologia delle analisi.
vision-review-sign-in = Accedi per riaprire questa analisi.
vision-review-forbidden = Non hai l'autorizzazione per riaprire questa analisi.
vision-review-not-found = Questa analisi non è più disponibile.
vision-review-load-failed = Impossibile riaprire questa analisi. Controlla la connessione e riprova.

# Barcode list labels (#4788)
vision-barcode-list-label = Codici rilevati
vision-barcode-empty = Nessun codice a barre trovato nell'immagine

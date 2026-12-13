# Assistant shell — chrome, chat, consent, Drive and Sources (#3293)
#
# Italian. The shell rewrites `.` to `-` before reading the catalogue
# (modules/01_state.js, A.t), so these ids are the dashed form of the
# `assistant.x` / `settings.x` keys the modules call. The wording is the one
# the bundled assistant/i18n/it.js already ships, with the entries that were
# untranslated or ungrammatical corrected.

# ─── Sidebar, chat header, composer

assistant-new-chat = Nuova chat
assistant-search = Cerca…
assistant-drive = Unità
assistant-settings = Impostazioni
assistant-placeholder = Come posso aiutarla?
assistant-good-morning = Buongiorno
assistant-good-afternoon = Buon pomeriggio
assistant-good-evening = Buonasera
assistant-today = Oggi
assistant-yesterday = Ieri
assistant-earlier = In precedenza
assistant-untitled = Senza titolo
assistant-user = Utente
assistant-copy = Copia
assistant-copied = Copiato
assistant-wrap = A capo
assistant-code-lang = Codice
assistant-text-lang = Testo
assistant-nowrap = Nessun a capo
assistant-rename = Rinomina
assistant-delete = Elimina
assistant-delete-confirm = Eliminare questa conversazione?
assistant-connected = Connesso
assistant-connecting = Connessione in corso…
assistant-disconnected = Disconnesso
assistant-on-this-computer = su questo computer
assistant-on-your-network = sulla sua rete
assistant-external = esterno
assistant-send = Invia
assistant-stop = Interrompi la generazione
assistant-attach = Allega file
assistant-sign-out = Esci
assistant-drive-error = Impossibile caricare Unità.
assistant-reasoning = Ragionamento
assistant-thinking = Sto pensando…
assistant-thought-for = Pensato per
assistant-reconnecting = Riconnessione in corso…
assistant-reconnected = Connessione ripristinata
assistant-scroll-bottom = Vai alla fine
assistant-sources = Fonti
assistant-details = Dettagli
assistant-tool-unavailable = Strumento non disponibile in questa edizione
assistant-save-send = Salva e invia
assistant-wait-response = Attendere la fine della risposta
assistant-cancel = Annulla
assistant-confirm-continue = Continua
assistant-export = Esporta
assistant-export-md = Esporta Markdown
assistant-export-error = Impossibile esportare la conversazione
assistant-print = Stampa / PDF

# ─── Errors

assistant-error-generic = Si è verificato un errore. Riprovi.
assistant-error-model-unreachable = Impossibile raggiungere il modello linguistico.
assistant-error-model-auth = Le credenziali del modello sono state respinte.
assistant-error-model-rate-limited = Il modello sta limitando le richieste. Attenda un momento.
assistant-error-model-error = Il modello ha restituito un errore.
assistant-error-timeout = La richiesta è scaduta.
assistant-error-context-exceeded = Questa conversazione è più lunga di quanto il modello possa leggere in una volta. Avvii una nuova conversazione o invii un file più piccolo.
assistant-open-model-settings = Apri le impostazioni del modello
assistant-retry = Riprova
assistant-load-error = Impossibile caricare questa conversazione.

# ─── Consent and the Virtual Machine permission cards

assistant-consent-title = Richiesta di autorizzazione
assistant-consent-allow = Consenti una volta
assistant-consent-deny = Nega
assistant-consent-granted = Consentito
assistant-consent-denied = Negato
assistant-consent-failed = Impossibile registrare la decisione
assistant-consent-expired = Questa richiesta è scaduta.
assistant-consent-forbidden = Questa decisione non può essere registrata qui.
assistant-consent-open-row = Richiesta aperta
assistant-vm-agent-chat = Assistente
assistant-vm-wants-file-read = { $agent } vuole leggere un file nella macchina virtuale
assistant-vm-wants-file-write = { $agent } vuole modificare un file nella macchina virtuale
assistant-vm-wants-file-delete = { $agent } vuole eliminare un file nella macchina virtuale
assistant-vm-wants-browser = { $agent } vuole accedere a internet dalla macchina virtuale
assistant-vm-wants-network = { $agent } vuole installare pacchetti da internet nella macchina virtuale
assistant-vm-wants-drive-save = { $agent } vuole salvare file dalla macchina virtuale nella sua Unità
assistant-vm-wants-external-save = { $agent } vuole inviare file dalla macchina virtuale a un'unità esterna ({ $provider })
assistant-vm-repair = Versione corretta del programma
assistant-vm-background = Viene eseguito in background
assistant-vm-language = Lingua:
assistant-vm-packages = Installazioni da internet:
assistant-vm-from = Da:
assistant-vm-protected = Questa richiesta riguarda le credenziali dell'agente: può essere consentita solo una volta.
assistant-vm-allow-once = Consenti una volta
assistant-vm-allow-conversation = Consenti in questa conversazione
assistant-vm-allow-all = Consenti tutto
assistant-vm-deny = Nega
assistant-vm-allowed-once = Consentito una volta
assistant-vm-allowed-conversation = Consentito in questa conversazione
assistant-vm-allowed-all = Autorizzazione completa in questa conversazione
assistant-vm-chip = Autorizzazione completa: { $agent }
assistant-vm-revoke = Revoca
assistant-vm-revoked = Autorizzazione completa revocata
assistant-vm-agent-chat-subject = L'assistente
assistant-vm-agent-subject = { $name }
assistant-vm-send-head = Conferma
assistant-vm-send-confirm = Inviare ora annulla la richiesta di autorizzazione aperta. Inviare comunque?
assistant-vm-send-go = Invia
assistant-vm-send-back = Torna alla richiesta
assistant-vm-kicker = Richiede il suo permesso
assistant-vm-where = Dove:
assistant-vm-where-vm = Macchina virtuale
assistant-vm-dest = Destinazione:
assistant-vm-where-drive = la sua Unità
assistant-vm-where-external = unità esterna ({ $provider })
assistant-vm-all-note = Consenti tutto: ogni azione di questo agente in questa conversazione, solo all'interno della macchina virtuale.
assistant-vm-outside-note = Esce dalla macchina virtuale: «Consenti tutto» non copre questa azione.
assistant-vm-denied = Negato da lei: nulla è stato eseguito
assistant-vm-shown-typing = { $title }. Premere Alt+P per rispondere.
assistant-vm-still-open = La richiesta di autorizzazione è ancora aperta.
assistant-vm-esc-open = C'è una richiesta di autorizzazione aperta. Scelga un'opzione; «Nega» non esegue nulla.
assistant-vm-waiting-row = In attesa del suo permesso
assistant-vm-all-scope = solo all'interno della macchina virtuale

# ─── Settings chrome

settings-back = Torna alla conversazione
settings-model = Modello
settings-agent-runtime = Modalità Agente
settings-current-model = Modello corrente
settings-bg-opacity = Opacità
settings-bg-scale = Scala
settings-frost = Strato di brina (sfocatura)
settings-slider-reset = Predefinito
settings-retry = Riprova
settings-text-small = Piccolo
settings-text-default = Predefinito
settings-text-large = Grande
settings-text-xlarge = Molto grande
settings-preview-windowed = Suite in finestra
settings-preview-windowed-title = Suite in finestra (anteprima)
settings-preview-windowed-desc = Apre il gestore di finestre classico della suite con la Chat in una finestra e tutte le app disponibili. L'assistente resta la vista predefinita.
settings-preview-windowed-open = Apri la suite in finestra
assistant-agent-label = Agente
assistant-agent-on-tip = Agente attivo: l'assistente può eseguire comandi su questo computer
assistant-agent-off-tip = Agente disattivato: l'assistente risponde solo con testo
assistant-agent-unavailable = La modalità Agente non è disponibile su questo computer. Veda cosa serve in Impostazioni › Modello › Agente in abbonamento.

# ─── Drive

drive-name = Nome
drive-size = Dimensione
drive-modified = Modificato
drive-root = Unità
drive-loading = Caricamento...
drive-empty-title = Nessun file per ora
drive-empty-desc = Carichi i file con il pulsante qui sopra o li trascini qui.
drive-empty-search-title = Nessun risultato
drive-empty-search-desc = Nessun file con «{ $query }» nel nome.
drive-empty-inbox-desc = I file che allega in una conversazione compaiono qui.
drive-empty-desc-long = Carichi i file con il pulsante qui sopra o li trascini qui. Poi li usi in una conversazione.
drive-empty-limit = PDF · WORD · EXCEL · IMMAGINI · FINO A
drive-error-title = Caricamento non riuscito
drive-error-desc = Controlli la connessione e riprovi.
drive-uploading = Caricamento...
drive-upload-done = Caricamento completato
drive-replaced = sostituito
drive-upload-failed = non riuscito
drive-upload-failed-title = Caricamento non completato
drive-search-empty = Nessun risultato trovato
drive-folder-prompt = Nome della nuova cartella:
drive-folder-error = Impossibile creare la cartella
drive-folder-exists = Esiste già un elemento con questo nome
drive-delete-confirm = Elimina
drive-rename-exists = Esiste già un elemento con questo nome
drive-rename-error = Rinomina non riuscita
drive-download-error = Download non riuscito
drive-preview-error = Anteprima non riuscita
drive-fetching = Caricamento del file...
drive-attached = File allegato alla conversazione
drive-chat-attachments = Allegati della chat
drive-conversation-files = File della conversazione
drive-storage-unavailable = Lo spazio di archiviazione non è disponibile al momento.
drive-version-history = Cronologia delle versioni
drive-share-link = Copia il link di condivisione
drive-copy-link = Copia link
drive-versions-loading = Caricamento delle versioni...
drive-versions-empty = Nessuna versione precedente registrata. Le versioni vengono salvate automaticamente quando si sovrascrive un file.
drive-versions-restore = Ripristina
drive-versions-restored = Versione ripristinata
drive-versions-denied = Non ha il permesso di vedere la cronologia di questo file.
drive-versions-restore-denied = Non ha il permesso di ripristinare questa versione.
drive-link-creating = Creazione del link...
drive-link-denied = Non ha il permesso di condividere questo file.
attach-pdf-no-preview = L'anteprima PDF non è disponibile in questo browser.
attach-pasted-text = testo-incollato
attach-unavailable = Contenuto non disponibile
panel-close = Chiudi il pannello
suggestion-remove = Rimuovi il suggerimento
key-models-empty = Il fornitore non ha restituito alcun modello.
key-models-no-match = Nessun modello con quel nome.

# ─── Sources (MCP servers and Agent Skills)

settings-sources = Fonti
settings-sources-heading = Server e competenze
settings-sources-desc = Cosa questo assistente può usare in ogni conversazione: server MCP che aggiungono strumenti e competenze dell'agente che aggiungono procedure.
settings-sources-mcp-title = Server MCP
settings-sources-mcp-hint = Server che l'agente può chiamare tramite il Model Context Protocol; ognuno aggiunge strumenti e risorse di interfaccia.
settings-sources-loading-mcp = Caricamento dei server MCP…
settings-sources-mcp-empty = Nessun server MCP registrato
settings-sources-mcp-empty-hint = Aggiunga un server MCP nell'app Fonti per dare più strumenti all'agente.
settings-sources-mcp-count = %n configurati
settings-sources-active = Attivo
settings-sources-inactive = Disattivato
settings-sources-enable = Attiva
settings-sources-disable = Disattiva
settings-sources-tool-single = %n strumento
settings-sources-tool-count = %n strumenti
settings-sources-skills-title = Competenze dell'agente
settings-sources-skills-hint = Incolli un pacchetto SKILL.md per insegnare a questo bot una procedura riutilizzabile.
settings-sources-skills-placeholder = Incolla un documento SKILL.md
settings-sources-skills-import = Importa competenza
settings-sources-loading-skills = Caricamento delle competenze…
settings-sources-skills-empty = Nessuna competenza installata
settings-sources-skills-empty-hint = Importi qui sopra il primo documento SKILL.md.
settings-sources-skills-count = %n installate
settings-sources-agent = Dall'agente
settings-sources-importing = Importazione…
settings-sources-imported = %n importati
settings-sources-import-failed = Importazione non riuscita: %n
settings-sources-paste-first = Incolli prima un documento SKILL.md
settings-sources-toggled = %n aggiornati
settings-sources-toggle-failed = Aggiornamento non riuscito: %n
settings-sources-remove = Rimuovi
settings-sources-removed = %n rimossi
settings-sources-remove-failed = Rimozione non riuscita: %n
settings-sources-remove-confirm = Eliminare la competenza %n? L'operazione non si può annullare.
settings-sources-unavailable = Fonti non disponibili
settings-sources-unavailable-hint = Il servizio delle fonti non ha risposto.
settings-sources-load-failed = Impossibile caricare: %n

# ─── Machine, patterns and file kinds

assistant-loading = Caricamento…
file-kind-archive = Archivio
file-kind-data-json = Dati (JSON)
file-kind-presentation-pptx = Presentazione (PPTX)
file-kind-spreadsheet-ods = Foglio di calcolo (ODS)
file-kind-spreadsheet-xlsx = Foglio di calcolo (XLSX)
file-kind-text = Testo
file-kind-text-document-odt = Documento di testo (ODT)
machine-configure = Configura gli agenti
machine-disk-used = Disco utilizzato
machine-image = Immagine
machine-no-accounts = Nessun agente in abbonamento connesso.
machine-no-activity = Nessuna operazione in questa sessione.
machine-no-snaps = Nessun punto di ripristino.
machine-snap-count = Punti di ripristino
machine-snaps-off = Punti di ripristino non disponibili.
memory-delete = Elimina
pattern-none = Nessuno
quota-no-usage-30-days = Nessun utilizzo negli ultimi 30 giorni.
shell-sidebar = Barra laterale
stay-on-local-model = Resta sul modello locale
vm-reason-file-not-found = File non trovato in Unità
vm-reason-too-large = File oltre il limite di 100 MB
vm-verb-drive-save = Salva in Unità
vm-verb-external-save = Invia a un'unità esterna
vm-verb-file = File

# ─── Login recovery and file naming (carried over from the original file)

login-recovery-save = Salva e firma
login-recovery-saving = Salvataggio...
login-recovery-back = Torni all'accesso
download-failed = Download non riuscito
no-file-named = Nessun file con{$q}

# ─── Shared keys with a shell-specific wording

assistant-shell-conversations = Conversazioni
assistant-shell-machine = Macchina virtuale
assistant-shell-close = Chiudi
assistant-drive-close = Chiudi
assistant-drive-folders = Cartelle

# Composer (#3293)
assistant-engine = Motore
assistant-enter-sends = Invio invia · Shift+Enter va a capo
assistant-use-drive-file = Usa un file di Drive

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-auth-retry = Riconnessione al tuo spazio di lavoro. Nuovo tentativo automatico — controlla la connessione.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-title = Assistente

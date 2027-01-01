# =============================================================================
# General Bots — en — Drive and files
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Drive / Files
# -----------------------------------------------------------------------------
drive-title = Unità
drive-upload = Carica
drive-new-folder = Nuova cartella
drive-empty = Ancora nessun file. Carica qualcosa!
drive-search = Cerca nei file...
drive-sort-name = Nome
drive-sort-date = Data
drive-sort-size = Dimensione
drive-sort-type = Tipo
drive-view-grid = Vista griglia
drive-view-list = Vista elenco
drive-selected = { $count ->
    [one] Elemento { $count } selezionato
    *[other] Elementi { $count } selezionati
    }
drive-file-size = { $size ->
    [bytes] { $value } B
    [kb] { $value } KB
    [mb] { $value } MB
    [gb] { $value } GB
    *[other] Byte { $value }
    }
drive-drop-files = Rilasci i file qui per caricare

# Drive translations
drive-my-drive = My Drive
drive-shared = Condiviso con me
drive-recent = Recenti
drive-starred = Stellato
drive-trash = Cestino
drive-loading-storage = Caricamento magazzino...
drive-storage-used = { $used } di { $total } utilizzato
drive-empty-folder = Questa cartella è vuota

# Drive → Use in chat (#2568)
drive-use-in-chat = Usa nella chat
drive-use-in-chat-preparing = Preparazione di %n...
drive-use-in-chat-attached = Allegato alla conversazione: %n
drive-use-in-chat-failed = Non è stato possibile allegare il file alla conversazione.
drive-use-in-chat-timeout = Aprire la chat per allegare il file.
# Share intake (PWA share target)
drive-share-intake-title = Salva i file condivisi su disco
drive-share-intake-intro = Rivedere gli elementi condivisi qui sotto, quindi salvarli sul disco. Potrebbe essere necessario accedere prima di salvare.
drive-share-intake-heading = Elementi condivisi
drive-share-intake-loading = Caricamento degli elementi condivisi...
drive-share-intake-auth-hint = Se il salvataggio fallisce, accedi a General Bots e riprova. I file condivisi vengono memorizzati temporaneamente in questo browser fino a quando non vengono salvati o cancellati.
drive-share-intake-save = Salva su disco
drive-share-intake-open-drive = Apri unità
drive-share-intake-no-shared = Non sono stati trovati file condivisi. Puoi ancora aprire Drive e caricare manualmente.
drive-share-intake-no-files = Non sono stati condivisi file.
drive-share-intake-text-shown = Testo/link condiviso mostrato sopra.
drive-share-intake-unavailable = non disponibile
drive-share-intake-read-error = Impossibile leggere gli elementi condivisi.
drive-share-intake-read-failed = Impossibile leggere i file condivisi. Aprire l'unità per caricare manualmente.
drive-share-intake-sign-in-required = Accedi per salvare i file su Drive.
drive-share-intake-uploading = Caricamento
drive-share-intake-saved = File salvati su Drive.
drive-share-intake-saved-partial = Alcuni file non possono essere salvati. È possibile riprovare.

# semantic i18n key (#2542)
drive-my-files = I miei file
drive-root-tab = Radice

# semantic i18n key (#2542)
drive-loading-files = Caricamento file...

# semantic i18n key (#2542)
drive-drop-hint = Rilasci file o cartelle qui per caricare

# semantic i18n key (#2542)
drive-search-all-placeholder = Cerca tutti i file...
drive-search-all-aria-label = Cerca tutti i file per nome e contenuto

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
drive-starred-empty-title = Nessun file stellato
drive-starred-empty-desc = Star qualsiasi file, o utilizzare il suo menu Hoppenstedt, per tenerlo a portata di click.
drive-shared-empty-title = Nessun file condiviso
drive-shared-empty-desc = I file condivisi con te appaiono qui. Condividi uno dei tuoi per iniziare una recensione.
drive-list-error-title = Impossibile caricare questo elenco
drive-list-error-desc = Drive non ha risposto in tempo. Controlli la connessione e riprovi.
drive-file-too-big = exceeds the 75 MB per-file Drive limit
drive-upload-summary-failed = {done} uploaded, {failed} failed
drive-upload-not-completed = Upload not completed
drive-upload-target-fixed = Il caricamento continua in { $path }. Cambiare cartella non cambia la destinazione.
drive-close = Close

# Shared folder grant (#3033, #3100)
drive-recipient-email = Email del destinatario
drive-permission = Autorizzazione
drive-shared-with = Condiviso con { $recipient } come { $role }.

# Shared folder grant roles (#3033, #3100)
drive-can-edit = Può modificare
drive-can-view = Può visualizzare

# Attach from Drive in the composer (#3290)
assistant-attach-from-drive = Allega da Drive
drive-picker-title = Allega da Drive
drive-picker-search = Cerca in questa cartella
drive-picker-loading = Caricamento…
drive-picker-empty = Questa cartella è vuota.
drive-picker-no-match = Nessun file corrisponde alla ricerca.
drive-picker-list-error = Impossibile elencare Drive
drive-picker-attaching = Allegamento
drive-picker-attach-error = Impossibile allegare
drive-picker-folder = cartella
drive-picker-too-big = File troppo grande (limite di 50 MB per file)
drive-picker-no-target = La casella del messaggio non è disponibile.

# #3291 — inline version history and share links in the Drive views
drive-versions-failed = Impossibile caricare la cronologia delle versioni.
drive-versions-restore-failed = Impossibile ripristinare questa versione.
drive-version-restored = Versione ripristinata
drive-link-copied = Link copiato negli appunti
drive-copy-failed = Impossibile copiare il link negli appunti.
drive-link-failed = Impossibile creare il link di condivisione.
drive-share-link-title = Link di condivisione

# #3730 — next bounded page of immediate children
drive-load-more = Carica altri

# #3718 — derived Office artifact classification
artifact-classification-downgrade = Etichetta visualizzata; la filigrana completa si applica all'anteprima e all'esportazione.
artifact-classification-missing = Il documento di origine non ha una classificazione; l'anteprima non è disponibile.
artifact-classification-expired = Questa anteprima ospitata è scaduta. Riapri il documento di origine per una nuova anteprima.
artifact-classification-level-public = Pubblico
artifact-classification-level-internal = Interno
artifact-classification-level-confidential = Riservato
artifact-classification-level-restricted = Limitato
artifact-classification-unknown = La classificazione di origine non è riconosciuta; l'artefatto non è stato prodotto.
artifact-classification-view-denied = Non hai il permesso di visualizzare questo documento.
artifact-classification-expiry-missing = Un'esportazione temporanea richiede un criterio di scadenza prima di poter essere prodotta.
artifact-classification-label-missing = Manca l'etichetta di classificazione di origine; l'artefatto non è stato prodotto.
artifact-classification-label-missing-alt = Chiedi al proprietario del documento di impostare l'etichetta di classificazione, quindi riprova.
artifact-classification-search-excerpt = Un estratto di ricerca rimuoverebbe l'etichetta e la filigrana richieste.
artifact-classification-search-excerpt-alt = Apri l'anteprima etichettata invece di indicizzare un estratto.
artifact-classification-reshare-policy = Il criterio di origine non consente di ricondividere questo derivato.
artifact-classification-reshare-audience = Il criterio di origine non registra un pubblico approvato per questo derivato.
artifact-classification-print-denied = La stampa è un permesso separato dalla visualizzazione o dall'esportazione.
artifact-classification-download-denied = Una copia durevole richiede un permesso di download esplicito.
artifact-classification-export-denied = L'esportazione è un permesso separato dalla visualizzazione, dalla stampa o dalla ricondivisione.
artifact-classification-export-policy = Il criterio di classificazione di origine non autorizza l'esportazione.
artifact-classification-export-policy-alt = Chiedi al proprietario del documento una copia approvata per l'esportazione.

# #4661 — Drive format registry and metadata/preview cards
drive-format-metadata = Metadati
drive-format-open = Apri
drive-format-open-new-tab = Apri in una nuova scheda
drive-format-retry = Riprova metadati
drive-format-unknown-format = Formato non catalogato
drive-format-spoofed = L’estensione non corrisponde al contenuto del file.
drive-format-encrypted-title = File cifrato
drive-format-encrypted-detail = Questo file è cifrato o protetto da password. L’anteprima del contenuto non è disponibile.
drive-format-truncated-title = Il file è troncato
drive-format-truncated = Il file è troncato o danneggiato; i metadati sono parziali.
drive-format-corrupt-title = Il file potrebbe essere danneggiato
drive-format-corrupt = Il file sembra danneggiato; i metadati potrebbero essere incompleti.
drive-format-empty-detail = Questo file non ha contenuto da visualizzare.
drive-format-no-preview-title = Anteprima non disponibile per questo formato
drive-format-no-preview-detail = Questo tipo di file è catalogato, ma il browser non può visualizzarne il contenuto. Scaricalo o aprilo con l’applicazione dedicata.
drive-format-uncatalogued-title = Formato non catalogato
drive-format-uncatalogued-detail = Questo formato non è nel registro dei formati di Drive. Vengono mostrate le informazioni generiche del file.
drive-format-partial-detail = Alcuni metadati non è stato possibile leggerli entro i limiti definiti.
drive-format-metadata-failed = Non è stato possibile leggere i metadati. Vengono mostrate informazioni generiche; riprova o scarica il file.
drive-format-archive-title = Metadati dell’archivio
drive-format-archive-no-listing = L’elenco non è disponibile per questo formato di archivio; vengono mostrati i metadati.
drive-format-archive-contents = Contenuto dell’archivio
drive-format-entries-label = voci
drive-format-archive-name = Nome
drive-format-archive-size = Dimensione
drive-format-archive-compressed = Compresso
drive-format-archive-modified = Modificato
drive-preview-reading = Lettura del file...
drive-preview-reading-metadata = Lettura dei metadati del file...
drive-format-status-ok = OK
drive-format-status-partial = Parziale
drive-format-status-encrypted = Cifrato
drive-format-status-truncated = Troncato
drive-format-status-corrupt = Danneggiato
drive-format-status-empty = Vuoto
drive-format-status-not-catalogued = Non catalogato
drive-format-status-failed = Errore metadati
drive-format-category-archive = Archivio
drive-format-category-document = Documento
drive-format-category-spreadsheet = Foglio di calcolo
drive-format-category-presentation = Presentazione
drive-format-category-image = Immagine
drive-format-category-audio = Audio
drive-format-category-video = Video
drive-format-category-code = Codice
drive-format-category-data = Dati
drive-format-category-config = Configurazione
drive-format-category-font = Carattere
drive-format-category-email = Email
drive-format-category-calendar = Calendario
drive-format-category-contact = Contatto
drive-format-category-disk-image = Immagine disco
drive-format-category-installer = Programma di installazione
drive-format-category-executable = Eseguibile
drive-format-category-database = Database
drive-format-category-3d = Modello 3D
drive-format-category-cad = CAD
drive-format-category-text = Testo
drive-format-category-unknown = Sconosciuto
drive-format-fact-format = Formato
drive-format-fact-category = Categoria
drive-format-fact-mime = Tipo MIME
drive-format-fact-extension = Estensione
drive-format-fact-size = Dimensione
drive-format-fact-sha256 = SHA-256
drive-format-fact-detection = Rilevamento
drive-format-fact-confidence = Affidabilità
drive-format-fact-spoofed = Estensione non corrispondente
drive-format-fact-entry-count = Voci
drive-format-fact-total-uncompressed = Dimensione non compressa
drive-format-fact-total-compressed = Dimensione compressa
drive-format-fact-ratio = Rapporto di compressione
drive-format-fact-encrypted = Cifrato
drive-format-fact-original-name = Nome originale
drive-format-fact-top-level-names = Voci di primo livello
drive-format-fact-dimensions = Dimensioni
drive-format-fact-color-space = Spazio colore
drive-format-fact-depth = Profondità di bit
drive-format-fact-animated = Animato
drive-format-fact-pages = Pagine
drive-format-fact-sheets = Fogli
drive-format-fact-slides = Diapositive
drive-format-fact-title = Titolo
drive-format-fact-author = Autore
drive-format-fact-duration = Durata
drive-format-fact-codec = Codec
drive-format-fact-sample-rate = Frequenza di campionamento
drive-format-fact-channels = Canali
drive-format-fact-encoding = Codifica
drive-format-fact-line-count = Righe
drive-format-fact-valid = Valido
drive-format-fact-format-version = Versione formato
drive-format-fact-tables = Tabelle
drive-format-fact-family = Famiglia
drive-format-fact-style = Stile
drive-format-fact-architecture = Architettura
drive-format-fact-bits = Bit
drive-format-fact-page-size = Dimensione pagina
drive-format-fact-triangles = Triangoli
drive-format-fact-vertices = Vertici
drive-format-fact-subject = Oggetto
drive-format-fact-from = Da
drive-format-fact-date = Data
drive-format-fact-modified = Modificato
drive-format-preview-of = Anteprima di { $name }
drive-format-fact-blocks = Blocchi
drive-format-fact-stream-check = Controllo di integrità
drive-format-fact-compression-level = Livello di compressione
drive-format-fact-container = Contenitore
drive-format-fact-volume-id = ID volume
drive-format-fact-system-id = ID sistema
drive-format-fact-volume-set-id = ID set di volumi
drive-format-fact-publisher = Editore
drive-format-fact-preparer = Preparatore dati
drive-format-fact-application = Applicazione
drive-format-fact-block-count = Conteggio blocchi
drive-format-fact-block-size = Dimensione blocco
drive-format-fact-volume-set-size = Dimensione set di volumi
drive-format-fact-volume-sequence = Sequenza volume
drive-format-method-magic = Byte magici
drive-format-method-text-extension = Testo + estensione
drive-format-method-sniff = Analisi del contenuto
drive-format-method-text = Contenuto testuale
drive-format-method-extension = Solo estensione
drive-format-method-none = Nessuno
drive-format-confidence-high = Alta
drive-format-confidence-medium = Media
drive-format-confidence-low = Bassa
drive-format-value-yes = Sì
drive-format-value-no = No

# #4740 — Drive MVP fixture, archive preview/compression and localized states
drive-add-starred = Aggiungi ai preferiti
drive-archive-compress-prompt = Nome dell'archivio:
drive-archive-compressed = Creato { $name }
drive-archive-compressed-col = Compresso
drive-archive-downloaded = Archivio scaricato
drive-archive-empty = L'archivio è vuoto.
drive-archive-loading = Caricamento archivio...
drive-archive-name-col = Nome
drive-archive-preview-unavailable = L'anteprima dell'archivio non è disponibile per questa posizione.
drive-archive-size-col = Dimensione
drive-archive-truncated = Visualizzazione delle prime { $count } voci.
drive-archive-unreadable = Impossibile leggere l'archivio.
drive-ask-ai-action = Chiedi all'IA
drive-back-to-files = Torna ai file
drive-building-archive = Creazione archivio...
drive-building-archive-for = Creazione archivio per { $name }...
drive-cached-offline = Visualizzazione dei file in cache (offline)
drive-clipboard-copied = { $count } elemento/i copiato/i
drive-clipboard-cut = { $count } elemento/i tagliato/i
drive-clipboard-moved = { $count } elemento/i spostato/i
drive-clipboard-paste-failed = { $count } elemento/i non riuscito/i, mantenuto/i per il nuovo tentativo
drive-comments-action = Commenti
drive-confirm-title = Conferma
drive-copied-to-clipboard = Copiato negli appunti
drive-copy-path = Copia percorso
drive-copy-path-failed = Copia percorso non riuscita: { $error }
drive-create-link = Crea link
drive-cut = Taglia
drive-cut-to-clipboard = Tagliato negli appunti
drive-delete-failed = Eliminazione non riuscita: { $error }
drive-downloaded-name = Scaricato { $name }
drive-duplicate-failed = Duplicazione non riuscita: { $error }
drive-duplicated-as = Duplicato come "{ $name }"
drive-empty-folder-desc = Carica file o crea una nuova cartella per iniziare.
drive-empty-trash = Svuota cestino
drive-empty-trash-failed = Svuotamento cestino non riuscito: { $error }
drive-export-failed = Esportazione non riuscita per { $errors }
drive-folder-created = Cartella "{ $name }" creata
drive-item-restored = Elemento ripristinato
drive-link-revoked = Link revocato
drive-moved-to-trash = Spostato nel cestino
drive-new-folder-prompt = Inserisci il nome della cartella:
drive-open = Apri
drive-open-failed = Impossibile aprire il file
drive-open-folder = Apri cartella
drive-paste-into-folder = Incolla nella cartella
drive-path-copied = Percorso copiato
drive-preview-action = Anteprima
drive-recent-empty-desc = I file aperti o caricati compaiono qui, da ogni posizione di Drive.
drive-remove-starred = Rimuovi dai preferiti
drive-rename-failed = Rinomina non riuscita: { $error }
drive-rename-prompt = Inserisci il nuovo nome:
drive-renamed-to = Rinominato in "{ $name }"
drive-restore-failed = Ripristino non riuscito: { $error }
drive-revoke = Revoca
drive-revoke-failed = Revoca non riuscita: { $error }
drive-root-requires-org = La scheda Radice richiede un bucket organizzazione (.gborg)
drive-search-found = Trovati { $count } risultato/i
drive-search-hint = La ricerca copre i nomi dei file e il testo dentro file di testo, PDF, DOCX e XLSX.
drive-search-no-matches = Nessuna corrispondenza per "{ $query }"
drive-select-download-first = Seleziona file o una cartella da scaricare
drive-share-email-to-placeholder = name@example.com, other@example.com
drive-share-expires = Scadenza link
drive-share-expiry-1 = Tra 1 giorno
drive-share-expiry-30 = Tra 30 giorni
drive-share-expiry-7 = Tra 7 giorni
drive-share-expiry-never = Mai (sconsigliato)
drive-share-failed-generic = Impossibile condividere la cartella.
drive-share-folder = Condividi cartella
drive-share-folder-title = Condividi cartella "{ $name }"
drive-share-link-action = Condividi link
drive-share-modal-title = Condividi "{ $name }"
drive-share-optional-message = Messaggio facoltativo
drive-share-reach-host = Chiunque possa raggiungere { $host } può aprire questo link.
drive-share-reach-local = Solo questa macchina può aprire questo link.
drive-share-recipient-placeholder = Email o nome utente
drive-share-send-email-heading = Invia il link via email
drive-share-send-link = Invia link
drive-share-with-person = Condividi con una persona
drive-shared-actions-heading = Azioni
drive-shared-owner-heading = Proprietario
drive-shared-path-heading = Percorso
drive-shared-permissions-heading = Autorizzazioni
drive-sharing = Condivisione…
drive-star-action = Aggiungi stella
drive-star-added = Aggiunto ai preferiti
drive-star-failed = Aggiunta stella non riuscita: { $error }
drive-star-removed = Rimosso dai preferiti
drive-storage-available = { $size } disponibili
drive-storage-of = { $used } di { $total }
drive-trash-confirm-file = Spostare "{ $name }" nel cestino? Può essere ripristinato per 30 giorni.
drive-trash-confirm-many = Spostare { $count } elemento/i nel cestino? Possono essere ripristinati per 30 giorni.
drive-trash-days-left = { $count } giorno/i rimanente/i
drive-trash-deleted = Eliminato { $date }
drive-trash-emptied = Cestino svuotato
drive-trash-folder-tag = (cartella)
drive-trash-moved-summary = Spostati { $moved } di { $total } elemento/i nel cestino
drive-trash-purge-due = eliminazione in scadenza
drive-unstar-action = Rimuovi stella
drive-upload-failed-for = Caricamento non riuscito per { $name }: { $error }
drive-uploaded-name = Caricato { $name }
drive-uploading-pasted = Caricamento di { $count } file incollato/i...

# #4740 — localized Drive error states
drive-error-generic = Qualcosa è andato storto. Riprova.
drive-error-network = Impossibile raggiungere il server. Controlla la connessione.
drive-error-unauthorized = Devi accedere per accedere a questo elemento.
drive-error-forbidden = Non hai l'autorizzazione per questa azione.
drive-error-not-found = Il file o la cartella non è stato trovato.
drive-error-unavailable = Il server è temporaneamente occupato. Riprova tra poco.
drive-error-server = Si è verificato un errore sul server.

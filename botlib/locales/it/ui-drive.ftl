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

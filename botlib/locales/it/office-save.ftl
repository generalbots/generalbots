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
# #4690/#4691/#4693 — Sheets typed refusal reasons, next steps and localized failure.
office-save-reason-write-denied = il file aperto è di sola lettura o non può essere sovrascritto da questo account
office-save-reason-derived-reference = la cartella di lavoro non può essere riscritta in modo sicuro perché una formula modificata raggiunge un riferimento derivato o non tracciabile (nome definito, tabella strutturata, intervallo di spill/matrice, ciclo, cartella esterna o foglio mancante)
office-save-reason-untraceable-reference = un nome definito o un riferimento di tabella strutturata non può essere tracciato offline
office-save-reason-link-revoke-failed = i link di condivisione del file non possono essere revocati prima dell’aggiornamento
office-save-reason-storage-unavailable = l’archiviazione della cartella di lavoro non è temporaneamente disponibile
office-save-reason-access-denied = questo account non ha il permesso per questa azione
office-save-reason-not-found = la cartella di lavoro non è stata trovata
office-save-reason-preview-incomplete = la cartella di lavoro è ancora un’anteprima della prima finestra e non è caricata completamente
office-save-reason-resource-limit = la richiesta supera un limite di memoria, dimensione o intervallo del foglio di calcolo
office-save-reason-server-busy = il server è occupato con un’altra esportazione Office
office-save-reason-destination-exists = la destinazione della copia esiste già
office-save-reason-destination-mismatch = la destinazione della copia non è il percorso gemello canonico
office-save-reason-destination-unsafe = la destinazione della copia non è un percorso gemello sicuro
office-save-reason-copy-unavailable = Salva una copia non è disponibile per questo stato della cartella di lavoro
office-save-reason-copy-invalid = la copia prodotta non era una cartella di lavoro OOXML valida
office-save-reason-worksheet-protected = il foglio o l’intervallo è protetto contro questa modifica
office-save-reason-calculation-not-checked = l’aggiornamento del calcolo non è stato verificato per la cartella di lavoro salvata
office-save-failure-keeps-edits = Il file Drive non è stato aggiornato; le modifiche restano nel modello di lavoro.
office-save-next-step = Passo successivo: {step}
office-save-next-step-write-denied = Usa Salva una copia per scrivere la cartella di lavoro gemella, oppure chiedi al proprietario l’autorizzazione di modifica.
office-save-next-step-derived-reference = Rimuovi o semplifica la formula o il riferimento interessato, poi riprova; le modifiche restano nel modello di lavoro.
office-save-next-step-link-revoke-failed = Riprova a salvare; se continua a fallire, chiedi a un amministratore di controllare i link di condivisione del file.
office-save-next-step-source-conflict = Ricarica l’ultimo file da Drive o usa Salva una copia prima di salvare di nuovo; le modifiche restano nel modello di lavoro.
office-save-next-step-write-failed = Aspetta il nuovo tentativo automatico o salva di nuovo quando la connessione è ripristinata; le modifiche restano nel modello di lavoro.
office-save-next-step-storage-unavailable = Riprova quando la connessione è ripristinata; le modifiche restano nel modello di lavoro.
office-save-next-step-access-denied = Chiedi l’autorizzazione di modifica al proprietario della cartella di lavoro o accedi con l’account corretto, poi riprova.
office-save-next-step-not-found = Ricarica l’elenco delle cartelle di lavoro o salva di nuovo la cartella prima di riprovare.
office-save-next-step-preview-incomplete = Aspetta il caricamento completo della cartella di lavoro, poi salva di nuovo.
office-save-next-step-resource-limit = Riduci le dimensioni della cartella di lavoro, il numero di celle o l’intervallo richiesto, poi riprova.
office-save-next-step-server-busy = Aspetta qualche secondo e riprova; le modifiche restano nel modello di lavoro.
office-save-next-step-destination-exists = Scegli un’altra destinazione o rimuovi il file esistente, poi riprova.
office-save-next-step-destination-mismatch = Usa la destinazione gemella canonica .gbsheet.xlsx offerta dallo stato di salvataggio.
office-save-next-step-destination-unsafe = Usa la destinazione gemella canonica .gbsheet.xlsx offerta dallo stato di salvataggio.
office-save-next-step-copy-unavailable = Salva di nuovo la cartella di lavoro e usa l’azione di copia offerta dopo un rifiuto in sola lettura.
office-save-next-step-copy-invalid = Riprova a copiare; se continua a fallire, semplifica la cartella di lavoro o contatta l’assistenza.
office-save-next-step-worksheet-protected = Sblocca il foglio o l’intervallo protetto nell’account del proprietario, poi riprova.
office-save-next-step-generic = Controlla l’errore, ricarica l’ultima versione se necessario e riprova; le modifiche restano nel modello di lavoro.
# #4721 Q05 — localized release-gate refusal reasons and explicit next steps.
office-save-reason-release-rollback = il nuovo scrittore Rust di Office è fermato dall’interruttore di rollback della versione
office-save-reason-release-config-invalid = la configurazione di rilascio di Office non è valida e le nuove scritture Rust falliscono in modo chiuso
office-save-reason-release-feature-disabled = l’interruttore della funzione Rust Office per questa operazione non è abilitato
office-save-reason-release-tenant-not-opted-in = questo spazio di lavoro non è iscritto al nuovo scrittore Rust di Office
office-save-reason-release-shadow-read-only = la modalità ombra confronta l’output in sola lettura e non può salvare modifiche
office-save-reason-release-capability-unavailable = questa nuova scrittura Rust di Office non è disponibile per il formato o l’operazione selezionati
office-save-reason-mpp-native-write-disabled = la scrittura nativa di Microsoft Project (.mpp) è disabilitata
office-save-next-step-release-rollback = La modifica è stata conservata. Usa il percorso di salvataggio esistente o chiedi a un amministratore di riabilitare il nuovo scrittore; non viene ritentata automaticamente.
office-save-next-step-release-config-invalid = La modifica è stata conservata. Chiedi a un amministratore di correggere la configurazione di rilascio; il nuovo scrittore non è stato usato.
office-save-next-step-release-feature-disabled = La modifica è stata conservata. Usa il percorso di salvataggio esistente o chiedi a un amministratore di abilitare la funzione per gli spazi di lavoro di test.
office-save-next-step-release-tenant-not-opted-in = La modifica è stata conservata. Usa il percorso di salvataggio esistente o chiedi a un amministratore di iscrivere questo spazio di test.
office-save-next-step-release-shadow-read-only = La modifica è stata conservata. Usa il percorso di salvataggio esistente; la modalità ombra non scrive mai.
office-save-next-step-release-capability-unavailable = La modifica è stata conservata. Usa il percorso di salvataggio esistente; il nuovo scrittore rifiutato non viene ritentato automaticamente.
office-save-next-step-mpp-native-write-disabled = Esporta invece Microsoft Project XML; la modifica è stata conservata e nessun file .mpp è stato scritto.
office-save-reason-block-patch-invalid = la modifica a blocchi compatta non corrisponde alla revisione salvata del documento
office-save-next-step-block-patch-invalid = Ricarica l'ultima revisione e riprova la modifica; le modifiche locali restano nell'editor.
office-save-reason-timing-change = la temporizzazione di animazioni e transizioni è cambiata

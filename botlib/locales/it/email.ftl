# Transactional email text (#2094). Subject and body only; MIME and envelope stay untouched.

email-greeting = Ciao { $name },
email-signoff = Cordiali saluti,
email-team = Squadra generale dei bot
email-welcome-subject = Benvenuti al General Bots Cloud{ $plan }Piano
email-welcome-body = Benvenuti su General Bots Cloud! Il vostro piano { $plan } è ora attivo. È possibile iniziare a creare bot e gestire il proprio spazio di lavoro a { $url }
email-invoice-subject = Fattura #{ $invoice }
email-invoice-body = È stata creata una nuova fattura. Fattura: { $invoice }. Importo: { $amount } { $currency }. Visualizzi i dettagli all'indirizzo { $url }
email-payment-success-subject = Pagamento confermato
email-payment-success-body = Il pagamento di { $amount } { $currency } è stato confermato. Piano: { $plan }. Grazie per il tuo abbonamento!
email-subscription-activated-subject = Abbonamento attivato
email-subscription-activated-body = Il tuo abbonamento { $plan } è ora attivo. Puoi gestirlo a { $url }
email-recurring-charge-subject = Fattura di ricarica ricorrente #{ $invoice }
email-recurring-charge-body = Il tuo abbonamento ricorrente è stato addebitato. Fattura: { $invoice }. Importo: { $amount } { $currency }. Vedi i dettagli a { $url }
email-payment-failed-subject = Pagamento non riuscito Azione richiesta
email-payment-failed-body = Il pagamento di { $amount } { $currency } non è riuscito. Fattura: { $invoice }. Aggiornare il metodo di pagamento a { $url }
email-subscription-cancelled-subject = Abbonamento annullato
email-subscription-cancelled-body = Il tuo abbonamento { $plan } è stato annullato. Se vuoi riattivarlo, visita { $url }
email-grace-warning-subject = Pagamento Sovraccambio
email-grace-warning-body = Il vostro pagamento è in ritardo. Il vostro servizio sarà sospeso in { $days } giorni. Si prega di aggiornare il metodo di pagamento immediatamente a { $url }
email-invitation-subject = Invito a partecipare { $org }
email-invitation-body = Sei stato invitato a partecipare a { $org }. Accetta il tuo invito a { $url }. Questo invito scade a { $expires }.
email-quota-limit-reached = Ha raggiunto il limite di quota { $metric }.
email-quota-threshold = Hai usato { $current }% della tua quota { $metric } (soglia: { $threshold }%).
email-metric-messages = messaggi
email-metric-storage = stoccaggio
email-metric-api-calls = chiamate API
email-metric-bots = bot
email-metric-users = utenti
email-metric-kb-documents = documenti di base sulla conoscenza
email-metric-apps = apps
email-metric-emails-per-day = email al giorno
email-metric-builds-per-day = costruisce al giorno
email-metric-uploads-per-hour = caricamenti all'ora

# Sharing and mention notifications (#2094)
email-share-subject = { $sender } condiviso "{ $file }" con te
email-share-download = Scarica { $file }
email-share-link-expires = Questo link scade su { $date }. Puoi revocarlo in qualsiasi momento.
email-share-link-no-expiry = Questo link non scade. Puoi revocarlo in qualsiasi momento.
email-mention-subject = { $author } ha menzionato in un commento
email-mention-body = { $author } ti ha menzionato in { $resource_type } ({ $resource_id }). "{ $preview }" Apri l'app per visualizzare e rispondere.

# semantic i18n key (#2542)
mail-new-message = Nuovo messaggio

# semantic i18n key (#2542)
mail-cc-bcc = CC/Bcc

# semantic i18n key (#2542)
mail-subject-label = Oggetto:

# semantic i18n key (#2542)
mail-track-opens = Traccia aperta

# semantic i18n key (#2542)
mail-request-read-receipt = Richiesta ricevuta di lettura

# semantic i18n key (#2542)
mail-priority-normal = Priorità normale

# semantic i18n key (#2542)
mail-priority-high = Alta priorità

# semantic i18n key (#2542)
mail-priority-low = Bassa priorità

# semantic i18n key (#2542)
mail-dialog-templates-title = Modelli email

# semantic i18n key (#2542)
mail-dialog-new-template = + Nuovo modello

# semantic i18n key (#2542)
mail-dialog-signatures-title = Firme email

# semantic i18n key (#2542)
mail-dialog-new-signature = + Nuova firma

# semantic i18n key (#2542)
mail-dialog-rules-title = Regole email

# semantic i18n key (#2542)
mail-dialog-new-rule = + Nuova regola

# semantic i18n key (#2542)
mail-dialog-automatic-replies-title = Risposte automatiche

# semantic i18n key (#2542)
mail-dialog-send-automatic-replies = Invia risposte automatiche

# semantic i18n key (#2542)
mail-dialog-start-date = Data di inizio

# semantic i18n key (#2542)
mail-dialog-end-date = Data di fine

# semantic i18n key (#2542)
mail-autoreply-error-date-invalid = Inserisci una data di inizio e di fine valide.

# semantic i18n key (#2542)
mail-autoreply-error-end-before-start = Scegli una data di fine successiva alla data di inizio.

# semantic i18n key (#2542)
mail-autoreply-error-body = Scrivi la risposta che le persone riceveranno.

# semantic i18n key (#2542)
mail-autoreply-saving = Salvataggio…

# semantic i18n key (#2542)
mail-autoreply-saved = Impostazioni di risposta automatica salvate.

# semantic i18n key (#2542)
mail-autoreply-save-failed = Impossibile salvare la risposta automatica. Riprova.

# semantic i18n key (#2542)
mail-dialog-reply-only-org = Manda solo a persone della mia organizzazione

# semantic i18n key (#2542)
mail-dialog-add-account-title = Aggiungi account email

# semantic i18n key (#2542)
mail-dialog-account-name = Nome account

# semantic i18n key (#2542)
mail-dialog-imap-server = Server IMAP

# semantic i18n key (#2542)
mail-dialog-imap-port = Porta IMAP

# semantic i18n key (#2542)
mail-dialog-smtp-server = Server SMTP

# semantic i18n key (#2542)
mail-dialog-smtp-port = Porta SMTP

# semantic i18n key (#2542)
mail-dialog-use-ssl-tls = Usa SSL/TLS

# semantic i18n key (#2542)
mail-dialog-add-account-action = Aggiungi account

# semantic i18n key (#2542)
mail-dialog-schedule-send-title = Invia programma

# semantic i18n key (#2542)
mail-dialog-schedule-action = Schema

# semantic i18n key (#2542)
mail-manage-labels-title = Gestisci etichette

# semantic i18n key (#2542)
mail-label-name = Nome etichetta

# semantic i18n key (#2542)
mail-label-color = Colore

# semantic i18n key (#2542)
mail-new-signature-title = Nuova firma di posta elettronica

# semantic i18n key (#2542)
mail-signature-name = Nome della firma

# semantic i18n key (#2542)
mail-html-content = Contenuto HTML

# semantic i18n key (#2542)
mail-new-rule-title = Nuova regola di posta elettronica

# semantic i18n key (#2542)
mail-rule-name = Nome regola

# semantic i18n key (#2542)
mail-condition-sender-contains = Condizione (Mittente contiene)

# semantic i18n key (#2542)
mail-action-star = Stella

# semantic i18n key (#2542)
mail-new-template-title = Nuovo modello di email

# semantic i18n key (#2542)
mail-template-name = Nome modello

# semantic i18n key (#2542)
mail-body-html = Corpo HTML

# semantic i18n key (#2542)
mail-placeholder-label-name = Per esempio, lavoro
mail-placeholder-signature-name = Ad esempio, firma professionale
mail-placeholder-signature-content = Cordiali saluti,<br><b>Il Suo Nome</b>

# semantic i18n key (#2542)
mail-placeholder-rule-name = Ad esempio, Archivio Newsletter
mail-placeholder-rule-condition = Ad esempio, newsletter
mail-placeholder-template-name = Ad esempio, email di benvenuto
mail-placeholder-template-subject = Oggetto standard di benvenuto
mail-placeholder-template-body = Ciao {{name}}, benvenuti sulla nostra piattaforma!
mail-placeholder-autoreply-subject = Oggetto della risposta
mail-placeholder-autoreply-message = Il tuo messaggio di risposta automatico...

# semantic i18n key (#2542)
mail-placeholder-search-emails = Cerca nelle email...
mail-placeholder-recipients = Destinatari
mail-placeholder-carbon-copy = Copia carbone
mail-placeholder-blind-carbon-copy = Copia nascosta
mail-placeholder-subject = Oggetto
mail-placeholder-compose-message = Scrivi il tuo messaggio...
mail-placeholder-account-name = Lavoro, personale, ecc.

# semantic i18n key (#2542)
mail-placeholder-imap-server = imap.example.com
mail-placeholder-smtp-server = smtp.example.com
mail-placeholder-username-or-email = nome utente o email
mail-placeholder-password = ••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
mail-state-empty-title = Questa cartella è vuota
mail-state-empty-desc = Nuovi messaggi arrivano qui. Scrivetene uno voi stessi se avete bisogno di iniziare la conversazione.
mail-state-empty-action = Scrivi un messaggio
mail-state-loading = Caricamento email...
mail-templates-empty-title = Nessun modello ancora
mail-templates-empty-desc = Un modello salva un oggetto e un corpo che invia spesso, così non deve mai riscriverlo.
mail-templates-empty-action = Crei un modello
mail-signatures-empty-title = Ancora nessuna firma
mail-signatures-empty-desc = Una firma viene aggiunta ai messaggi che invia. Aggiunga una volta il suo nome, ruolo e i recapiti.
mail-signatures-empty-action = Crei una firma
mail-rules-empty-title = Ancora nessuna regola
mail-rules-empty-desc = Una regola archivia, contrassegna con stella o elimina automaticamente la posta in arrivo, ad esempio tutto da un determinato mittente.
mail-rules-empty-action = Crei una regola
mail-rules-error-title = Impossibile caricare le tue regole
mail-rules-error-desc = Non è stato possibile caricare l'elenco delle regole. Controlla la connessione e riprova.
mail-rule-updating = Aggiornamento…
mail-rule-enabled = Regola attivata
mail-rule-disabled = Regola disattivata
mail-rule-update-failed = Impossibile aggiornare la regola. Riprova.

mail-rule-name-required = Dai un nome alla regola.
mail-rule-sender-required = Inserisci parte dell’indirizzo del mittente, ad esempio @azienda.com.
mail-rule-scope-hint = Vengono controllati solo i nuovi messaggi in arrivo. I messaggi già presenti nella casella non vengono modificati.
mail-rule-effect = I nuovi messaggi corrispondenti verranno impostati su: { $action }.
mail-rule-created = Regola «{ $name }» creata
mail-rule-create-failed = Impossibile creare la regola. Riprova.

mail-recipient-suggestions = Recipient suggestions

# Compose attachment action (#3100)
mail-remove-attachment = Rimuovi allegato

# Message list marker for a message that carries parts (#3075)
mail-has-attachment = Con allegati

# Chat SEND MAIL configuration and delivery notices (#3083)
mail-send-not-configured = L'invio di e-mail non è configurato: mancano { $keys }. Aggiungi le impostazioni della casella in Impostazioni › Mail.
mail-send-no-mailbox = Nessun account di posta è collegato: aggiungi il tuo account in Impostazioni › Mail, così i messaggi partono dal tuo indirizzo e non dal relay condiviso del bot.
mail-send-mailbox-credential = La casella { $account } non ha credenziali utilizzabili: ricollegala in Impostazioni › Mail.
mail-send-delivery-failed = Impossibile consegnare l'e-mail: il server di posta non l'ha accettata. Un amministratore può controllare il log del server.
mail-send-disabled = L'invio di e-mail non è disponibile in questa build (la funzione mail non è abilitata).

# Mailbox sync failure banner in the message list (#3206)
mail-sync-banner-title = Impossibile sincronizzare la casella
mail-sync-banner-last-sync = Ultima sincronizzazione riuscita:
mail-sync-banner-never = mai
mail-sync-banner-retry = Riprova
mail-sync-banner-stale = Sono mostrati gli ultimi messaggi scaricati.

# Plain reason shown instead of the server's raw error text (#3230)
# The raw text stays in user_email_accounts.last_error and the log.
mail-sync-reason-auth = Il server di posta ha rifiutato il nome utente o la password.
mail-sync-reason-connect = Impossibile raggiungere il server di posta.
mail-sync-reason-unknown = Impossibile sincronizzare la casella. Controlla le impostazioni dell'account.
mail-sync-badge-error = Errore di sincronizzazione

mail-send-sent = E-mail inviato: { $id }

# Conversation view (#3232): one row per thread.
mail-thread-message-count = { $count } messaggi
mail-thread-unread-count = { $count } non letti
mail-thread-senders-more = +{ $count } altri
mail-thread-show-quoted = Mostra testo citato
mail-thread-empty = Nessun messaggio in questa conversazione
mail-thread-mark-read = Segna come letto
mail-thread-mark-unread = Segna come non letto
mail-thread-star = Aggiungi stella
mail-thread-unstar = Rimuovi stella
mail-thread-starred = Con stella
mail-thread-archive = Archivia
mail-thread-actions = Azioni della conversazione
mail-thread-signin-required = Accedi per modificare questa conversazione
mail-thread-action-failed = Impossibile aggiornare la conversazione
mail-conversation-empty = Nessuna conversazione
mail-list-error-title = Impossibile caricare le e-mail
mail-list-error-desc = Si è verificato un errore. Riprova più tardi.
mail-thread-refresh = Aggiorna conversazione

# #3298 — un messaggio in coda dice da quanto attende e quando verrà ritentato.
mail-queue-title = Posta in uscita — in attesa di invio
mail-queue-to = a { $recipients }
mail-queue-waiting = in coda da { $age } · nuovo tentativo tra { $wait }
mail-queue-waiting-due = in coda da { $age } · nuovo tentativo ora
mail-queue-attempts-none = non ancora tentato
mail-queue-attempts-one = 1 tentativo non riuscito
mail-queue-attempts-many = { $count } tentativi non riusciti
mail-queue-dead = non inviato — vedi il log
mail-queue-dead-count = { $count } messaggi non sono stati inviati — vedi il log
mail-queue-duration-seconds = { $count } s
mail-queue-duration-minutes = { $count } min
mail-queue-duration-hours = { $count } h
mail-queue-duration-days = { $count } g

# #3370/#3371 share notifications
email-share-invite-subject = { $sender } ha condiviso un elemento con te
email-share-invite-body = { $sender } ti ha concesso l'accesso { $role } a un elemento condiviso in General Bots.
email-share-invite-open = Apri in General Bots

# #3487 — shared Send email action: Mail compose draft from an app record
mail-record-subject = Informazioni su { $label }
mail-record-context = In merito a { $label }
mail-record-draft-ready = Bozza pronta in Mail: controllala e inviala quando vuoi. Non è stato inviato nulla.
mail-record-draft-waiting = Un'altra bozza è aperta. Completa o scarta e scegli di nuovo Invia e-mail.
mail-record-draft-denied = Non hai il permesso di inviare e-mail.
mail-record-no-recipient = Questo record non ha un indirizzo e-mail.

# #3483 / #3484 — recipient chips, drafts and the signature designer
mail-recipient-source-xrm = Contatto
mail-recipient-source-recent = Recente
mail-recipient-source-directory = Rubrica
mail-recipient-scope = Suggerimenti per { $account }
mail-recipient-invalid = { $address } non è un indirizzo email valido.
mail-recipient-domain-unknown = { $address } non è un indirizzo email completo e non è configurato un dominio dell’organizzazione.
mail-recipient-duplicate = { $address } è già un destinatario.
mail-recipient-count = { $count } destinatari selezionati
mail-recipient-added = { $count } indirizzi aggiunti
mail-recipient-pasted = { $count } indirizzi incollati
mail-recipient-removed = { $address } rimosso
mail-recipient-moved = { $address } spostato in { $field }.
mail-recipient-move = Sposta destinatario
mail-recipient-move-to = Sposta in
mail-recipient-move-heading = Sposta { $address } in…
mail-recipient-remove = Rimuovi { $address }
mail-recipient-required = Aggiungi almeno un destinatario.
mail-recipient-fix-invalid = Correggi l'indirizzo evidenziato prima di inviare: { $address }
mail-compose-minimize = Riduci
mail-attachment-inline = In linea
mail-attachment-unreadable = Impossibile leggere { $name }. Il messaggio non è stato inviato: rimuovi questo allegato o seleziona di nuovo il file.
mail-attachment-unreadable-generic = Impossibile leggere un allegato. Il messaggio non è stato inviato: rimuovilo o seleziona di nuovo il file.
mail-schedule-date-required = Seleziona una data e un'ora
mail-schedule-datetime-invalid = Seleziona una data e un'ora valide
mail-schedule-future-required = Scegli una data e un'ora future
mail-schedule-unavailable = La programmazione non è disponibile. Il messaggio resta in Bozze.
mail-schedule-created = Programmato per { $when }
mail-draft-kept = Bozza conservata su questo dispositivo
mail-draft-restored = Bozza ripristinata

mail-compose-discard-title = Scartare questa bozza?
mail-compose-discard-message = La finestra si chiude e rimuove destinatari, oggetto, testo e allegati non inviati, compresa la copia conservata su questo dispositivo.
mail-compose-discard-confirm = Scarta bozza
mail-compose-discard-cancel = Continua a scrivere
mail-draft-unsent = È disponibile una bozza non inviata.
mail-draft-restore-action = Ripristina bozza
mail-draft-replace-title = Sostituire la risposta che stai scrivendo?
mail-draft-replace-message = Ripristinare “{ $subject }”? Sostituisce destinatario, oggetto e testo di questo compositore. La tua risposta resta se continui a scrivere.
mail-draft-replace-confirm = Sostituisci con la bozza
mail-draft-replace-cancel = Continua a scrivere la risposta
mail-draft-attachment-missing = Riallega { $name }: troppo grande per essere conservato.
mail-draft-local-failed = La bozza resta solo in questa finestra: spazio del browser esaurito.
mail-signature-editor-title = Editor firma
mail-signature-content = Contenuto
mail-signature-layout = Disposizione
mail-signature-layout-stacked = In colonna
mail-signature-layout-inline = Affiancati
mail-signature-display-name = Nome visualizzato
mail-signature-role = Ruolo
mail-signature-email = Email
mail-signature-phone = Telefono
mail-signature-links = Collegamenti
mail-signature-add-link = Aggiungi collegamento
mail-signature-link-label = Etichetta collegamento
mail-signature-link-url = Indirizzo collegamento
mail-signature-link-placeholder = https://
mail-signature-remove-link = Rimuovi collegamento
mail-signature-logo = Logo (SVG)
mail-signature-logo-alt = Descrizione logo
mail-signature-remove-logo = Rimuovi logo
mail-signature-scope = Uso e aspetto
mail-signature-accent = Colore principale
mail-signature-background = Colore di sfondo
mail-signature-accounts = Usa con gli account
mail-signature-use-new = Nuovi messaggi
mail-signature-use-replies = Risposte
mail-signature-preview-desktop = Desktop
mail-signature-preview-narrow = Stretto
mail-signature-preview-plain = Testo semplice
mail-signature-preview-dark = Modalità scura
mail-signature-preview-placeholder = L'anteprima usa valori di esempio; i segnaposto non vengono mai salvati.
mail-signature-saved = Firma salvata
mail-signature-name-required = Dai un nome alla firma.
mail-signature-load-failed = Impossibile caricare la firma.
mail-signature-none = Nessuna firma predefinita è impostata. Scegli una firma predefinita in Firme, quindi inseriscila di nuovo.
mail-signature-insert = Inserisci firma
mail-signature-default = Predefinita
mail-signature-preview = Anteprima firma
mail-signature-rendering = Rendering dell'immagine…
mail-signature-logo-ready = Logo verificato e pronto.
mail-signature-save-failed = La firma non è stata salvata.
signature-source-empty = Il logo è vuoto.
signature-source-too-large = Il logo è troppo grande.
signature-source-active-content = Il logo contiene contenuti attivi ed è stato rifiutato.
signature-source-external-resource = Il logo tenta di caricare risorse esterne ed è stato rifiutato.
signature-source-dimensions = Le dimensioni del logo sono troppo grandi.
signature-source-not-svg = Scegli un logo SVG.
signature-design-invalid = La firma non è valida.
signature-design-invalid-link = Un collegamento deve iniziare con https://, mailto: o tel:.
signature-design-too-long = Una riga della firma è troppo lunga.
signature-design-required = Aggiungi contenuto alla firma.
signature-image-invalid = L'immagine della firma non è valida.
signature-image-missing = Manca l'immagine della firma.
signature-image-too-large = L'immagine della firma è troppo grande.
signature-image-not-jpeg = L'immagine della firma deve essere JPEG.
signature-image-dimensions = Le dimensioni dell'immagine della firma non sono valide.
signature-image-encode-failed = Impossibile codificare l'immagine della firma.
signature-image-content-id = Il riferimento all'immagine della firma non è valido.

# #3485 tone review, #3486 thread context, #3468/#3469 tracking privacy

mail-tone-label = Tono
mail-tone-neutral = Neutro
mail-tone-warm = Caloroso
mail-tone-concise = Conciso
mail-tone-formal = Formale
mail-tone-firm = Fermo
mail-tone-review = Rivedi la riscrittura
mail-tone-hint = Nulla cambia finché non applichi.
mail-tone-review-title = Rivedi la riscrittura
mail-tone-review-note = Citazioni, link, indirizzi, valori e la tua firma restano identici.
mail-tone-before = Prima
mail-tone-after = Dopo
mail-tone-protected = Protetto e mantenuto invariato.
mail-tone-discard = Scarta
mail-tone-undo = Annulla l'ultima applicazione
mail-tone-apply = Applica
mail-tone-sensitive-confirm = Questa bozza potrebbe contenere materiale sensibile. Accetto di inviarla al provider AI per questa riscrittura.
mail-tone-continue = Continua
mail-tone-working = Preparazione del confronto…
mail-tone-sensitive = Questa bozza potrebbe contenere materiale sensibile. Conferma prima di inviarla al provider AI.
mail-tone-sensitive-required = Seleziona la conferma per continuare.
mail-tone-disabled = Le modifiche di tono sono disattivate per questa organizzazione.
mail-tone-offline = Non è stato possibile preparare la riscrittura. La bozza è invariata; riprova.
mail-tone-empty = Non c'era nulla da riscrivere.
mail-tone-protected-list = Mantenuto invariato: 
mail-tone-protected-none = Nessuna parte richiedeva protezione.
mail-tone-source-ai = Scritto dall'assistente AI — rivedi prima di applicare.
mail-tone-source-offline = Creato dal tuo testo senza un provider AI.
mail-tone-unchanged = La riscrittura è identica alla bozza.
mail-tone-changed = La bozza è cambiata durante la preparazione. Il testo più recente è conservato — ripeti il confronto.
mail-tone-compare-again = Confronta di nuovo
mail-tone-applied = Riscrittura applicata. Puoi ancora annullarla.
mail-tone-undone = Il testo precedente è stato ripristinato.
mail-tone-discarded = Riscrittura scartata. La bozza è invariata.
mail-track-opens-optional = Traccia possibili aperture (opzionale)
mail-tracking-disclosure = So che il caricamento di un'immagine è solo una stima e può essere bloccato.
mail-notify-opens = Avvisami di una possibile apertura
mail-possible-open-title = Possibile apertura
mail-possible-open-body = Un messaggio inviato potrebbe essere stato aperto. Apri Sent per verificare.
mail-tracking-empty-title = Nessun messaggio tracciato
mail-tracking-empty-desc = Il tracciamento è opzionale e disattivato. Attivalo per un singolo messaggio nel compositore.
mail-tracking-disclaimer = Il caricamento di un'immagine non prova che una persona abbia letto il messaggio. Sono stime.
mail-tracking-none = Nessuna attività
mail-tracking-one = Possibile apertura
mail-tracking-many = { $count } possibili aperture
mail-tracking-unknown = Attività — sconosciuta
mail-tracking-uncertain = incerto
mail-tracking-estimated = stimato
mail-tracking-revoked = revocato
mail-tracking-last = Ultima attività: { $date }
mail-tracking-estimated-opens = possibili aperture (stima)
mail-tracking-unknown-short = Sconosciuto
mail-tracking-no-eligible = Nessuna richiesta è attribuibile a una persona.
mail-tracking-revoke = Revoca tracciamento
mail-tracking-revoked-note = Il tracciamento è revocato. Le richieste successive sono ignorate.
mail-tracking-detail-meta = Attività di invio per questo messaggio
mail-tracking-sent = Inviato
mail-tracking-to = A
mail-tracking-expires = Il token scade
mail-tracking-breakdown = Caricamenti grezzi: { $raw } · non attribuiti: { $unknown }
mail-tracking-delete = Elimina dati di tracciamento
mail-tracking-back = Torna a Sent
mail-sent-summary-possible = { $count } possibili aperture (stima)
mail-sent-summary-unknown = { $count } con attività non attribuibile
mail-sent-summary-details = Vedi attività Sent
mail-tracking-deleted = Dati di tracciamento eliminati
mail-tracking-deleted-desc = Questo messaggio non segnala più aperture.
mail-tracking-revoke-failed = Impossibile revocare il tracciamento.
mail-tracking-delete-failed = Impossibile eliminare i dati di tracciamento.
mail-assist-title = Chiedi di questa conversazione
mail-assist-scope-note = Solo i messaggi selezionati vengono letti; Ccn e tracciamento restano esclusi.
mail-assist-intent = Intento
mail-assist-intent-placeholder = Cosa vuoi sapere o redigere?
mail-assist-reference = Riferimento
mail-assist-scope = Messaggi nell'ambito
mail-assist-mode-ask = Chiedi della conversazione
mail-assist-mode-summarize = Riassumi
mail-assist-mode-commitments = Trova impegni
mail-assist-mode-draft = Bozza risposta
mail-assist-ai = Scritto dall'assistente AI — rivedi prima di usarlo.
mail-assist-offline = Creato dal testo selezionato senza un provider AI.
mail-assist-use-draft = Usa come bozza di risposta
mail-assist-disclaimer = Il testo AI può essere errato. Verifica fatti, nomi, date e allegati prima di inviare.
mail-assist-failed = L'assistente non ha risposto. Riprova.
mail-smart-reply-title = Risposte intelligenti
mail-smart-reply-preparing = Preparazione dei suggerimenti…
mail-smart-reply-unavailable = Suggerimenti non disponibili. Scrivi una risposta o riprova.
mail-smart-reply-templates = Modelli di risposta
mail-smart-reply-question-1 = Sì — posso aiutare.
mail-smart-reply-question-2 = Mi serve un dettaglio in più per rispondere con precisione. Puoi chiarirlo?
mail-smart-reply-question-3 = Controllo i fatti e rispondo con l'informazione esatta.
mail-smart-reply-scheduling-1 = L'orario proposto va bene per me.
mail-smart-reply-scheduling-2 = Non posso in quell'orario. Possiamo sceglierne un altro?
mail-smart-reply-scheduling-3 = Conferma l'orario che va bene per te.
mail-smart-reply-thanks-1 = Prego.
mail-smart-reply-thanks-2 = Felice che sia stato utile.
mail-smart-reply-thanks-3 = Grazie per l'aggiornamento.
mail-smart-reply-data-1 = Posso inviare l'elemento richiesto.
mail-smart-reply-data-2 = Controllo ciò che ho e lo condivido.
mail-smart-reply-data-3 = Quale elemento ti serve? Voglio inviare quello giusto.
mail-smart-reply-stale = Il messaggio è cambiato. Scegli di nuovo una risposta.
mail-smart-reply-ready = Risposta per { $name } pronta per la revisione
mail-followup-title = Crea da questa conversazione
mail-followup-status = Preparato — non ancora creato
mail-followup-destination = Destinazione
mail-followup-permissions = Permessi
mail-followup-time = Orari
mail-followup-attachments = Contenuto allegato
mail-followup-open = Apri destinazione
mail-followup-no-attachments = Nessun allegato selezionato.
mail-followup-retry = L'azione esisteva già; viene mostrata la stessa, non un duplicato.
mail-followup-default-title = Follow-up da una conversazione
mail-followup-failed = Impossibile preparare il follow-up. Riprova.
mail-followup-task = Attività
mail-followup-calendar = Invito calendario
mail-followup-meet = Follow-up Meet
mail-followup-drive = Copia Drive
mail-related-title = Record correlati
mail-related-note = Solo ciò che la conversazione mostra già — Ccn e tracciamento restano privati.
mail-related-none = Nessun record collegato. Cerca sotto per collegare la conversazione.
mail-related-unlink = Scollega
mail-related-contact = Contatto
mail-related-account = Account
mail-related-opportunity = Opportunità
mail-related-ticket = Ticket
mail-related-search-placeholder = Cerca in questo workspace
mail-related-hint = Scegli un tipo e cerca nel workspace.
mail-related-no-match = Nessun record corrispondente in questo workspace.
mail-related-link = Collega
mail-related-audit = Cronologia collegamenti
mail-related-link-failed = Impossibile collegare il record.
mail-related-unlink-failed = Impossibile scollegare il record.
mail-related-search-failed = Ricerca non disponibile.

# Mail inbox, folders, triage and reading pane (#3466 / #3481 / #3482 / #3502)
mail-account-all = Tutte le caselle
mail-account-label = Casella di posta
mail-account-setup-hint = Usa l'indirizzo della casella e i nomi dei server in ingresso e in uscita del tuo provider. Nulla viene salvato finché la connessione non è verificata.
mail-accounts = Account
mail-add-account = Aggiungi account

# First-run sender/setup failures (#3831) — no server field names here.
mail-setup-missing-sender = Aggiungi un account e-mail per inviare questo messaggio. Non è stato inviato nulla.
mail-setup-missing-sender-detail = Il messaggio resta aperto. Dopo aver configurato l'account, controllalo e premi Invia.
mail-setup-auth-expired = L'accesso e-mail è scaduto o è stato rifiutato. Non è stato inviato nulla.
mail-setup-auth-expired-detail = Accedi di nuovo all'account, poi riprova a inviare. Il messaggio resta aperto.
mail-setup-permission = Questo account non è autorizzato a inviare posta. Non è stato inviato nulla.
mail-setup-permission-detail = Usa un altro mittente o chiedi il permesso a un amministratore, poi riprova.
mail-setup-load-failed = Impossibile caricare gli account e-mail. Non è stato inviato nulla.
mail-setup-load-failed-detail = Controlla la connessione e riprova.
mail-setup-unreachable = Impossibile raggiungere il server di posta. Non è stato inviato nulla.
mail-setup-unreachable-detail = Controlla la connessione e le impostazioni del server dell'account, poi riprova.
mail-setup-choose-account = Scegli un account per inviare questo messaggio. Non è stato inviato nulla.
mail-setup-choose-account-detail = Seleziona uno dei tuoi account e-mail e premi di nuovo Invia.
mail-setup-choose-account-action = Scegli account
mail-setup-loading = Caricamento degli account e-mail…
mail-setup-unknown = Il servizio di posta non è riuscito a inviare questo messaggio. Non è stato inviato nulla.
mail-setup-unknown-detail = Riprova. Se il problema continua, controlla la configurazione dell'account.
mail-apply = Applica
mail-archive-denied = La sessione è scaduta. Accedi di nuovo per archiviare la posta.
mail-archive-done = Archiviata. { $count } conversazioni spostate.
mail-archive-error = Non è stato possibile completare l'archiviazione. I messaggi non sono cambiati.
mail-archive-none-selected = Seleziona prima una conversazione.
mail-archive-nothing = Niente è stato archiviato: la selezione non è più in questa casella.
mail-archive-offline = Sei offline. Niente è stato archiviato.
mail-archive-partial = Archiviate { $done } di { $total }; { $failed } non erano più disponibili.
mail-archive-selection = Archivia selezione
mail-archive-single = Archivia messaggio
mail-archive-thread = Archivia conversazione
mail-archive-undo = Annulla
mail-archive-undo-progress = Ripristino…
mail-archive-undone = Ripristinati { $count } messaggi nelle loro cartelle.
mail-categories = Categorie
mail-categories-empty = Nessuna categoria. Creane una per raggruppare la posta senza spostarla.
mail-categorize = Categorizza…
mail-categorize-apply = Applica
mail-categorize-done = Categorie aggiornate.
mail-categorize-none = Niente è cambiato.
mail-categorize-remove = Rimuovi
mail-categorize-title = Applica o rimuovi categorie
mail-category-active = Filtro categoria: { $names }
mail-category-clear = Rimuovi filtro
mail-category-create = Nuova categoria
mail-category-empty-title = Nessun messaggio ha questa categoria
mail-category-empty-desc = Applica la categoria a un messaggio o scegline un'altra nella navigazione.
mail-chat-access-denied = Non hai più accesso a questa conversazione.
mail-chat-ask = Chiedi alla chat
mail-chat-checking = Verifica dell'accesso…
mail-chat-context-prefix = Contesto: posta { $label }
mail-chat-default-question = Prepara una risposta cortese a questo messaggio.
mail-chat-folder = Cartella
mail-chat-from-line = Da { $sender } · { $count } messaggi in questa conversazione
mail-chat-includes = Cosa verrà aggiunto
mail-chat-insert = Aggiungi alla bozza di risposta
mail-chat-inserted = Aggiunto alla bozza di risposta. Rileggi e invia quando vuoi.
mail-chat-messages = Messaggi nella conversazione: { $count }
mail-chat-opening = Apertura della conversazione…
mail-chat-question = La tua domanda
mail-chat-question-prefix = Domanda: { $question }
mail-chat-question-required = Scrivi prima una domanda.
mail-chat-reference = Messaggio: { $subject }
mail-chat-remove-context = Rimuovi contesto
mail-chat-review = Controlla il contesto, poi aggiungilo alla bozza della chat.
mail-chat-review-empty = Prepara prima una risposta in Chat, poi controllala qui.
mail-chat-review-ready = Una risposta è pronta. Controllala prima di aggiungerla alla bozza.
mail-chat-review-stale = La bozza è cambiata mentre la risposta veniva preparata. Controlla di nuovo il suggerimento.
mail-chat-sender = Da: { $sender }
mail-chat-type-mail = posta
mail-chat-unavailable = La chat non è disponibile ora. Apri Chat e riprova.
mail-clear-selection = Deselziona
mail-collapse-all = Comprimi tutto
mail-conversation-timeline = Cronologia della conversazione
mail-count-messages = { $count } conversazioni
mail-count-one = 1 conversazione
mail-density-comfortable = Comoda
mail-density-compact = Compatta
mail-density-toggle = Vista compatta
mail-draft-reply-chat = Prepara una risposta a questo messaggio
mail-reply-target-required = Scegli un messaggio a cui rispondere.
mail-empty-setup-action = Aggiungi una casella
mail-empty-setup-desc = La posta richiede una casella da cui leggere. Aggiungi il tuo indirizzo e i nomi dei server del provider; la connessione viene verificata prima di salvarla.
mail-empty-setup-title = Collega la tua prima casella
mail-expand-all = Espandi tutto
mail-filter-attachment = Con allegato
mail-filter-date = Dal
mail-filter-from = Da
mail-filter-unread = Non letti
mail-folder-actions = Azioni cartella
mail-folder-created = Cartella creata in questa casella.
mail-folder-local-only = Le cartelle sono locali a questa casella; il provider non viene modificato.
mail-folder-name = Nome cartella
mail-folder-name-required = Inserisci un nome di cartella.
mail-folder-new = Nuova cartella
mail-folder-pin = Fissa cartella
mail-folder-remove = Rimuovi cartella
mail-folder-remove-confirm = Rimuovere “{ $name }”? I suoi messaggi vanno nel Cestino.
mail-folder-removed = Cartella rimossa; i suoi messaggi sono nel Cestino.
mail-folder-rename = Rinomina cartella
mail-folder-renamed = Cartella rinominata in questa casella.
mail-folder-unpin = Non fissare più
mail-folder-unread-count = { $count } non letti
mail-folders-aria = Caselle di posta
mail-folders-title = Le tue cartelle
mail-list-empty-search-desc = Rimuovi un filtro o prova un altro mittente, data o allegato.
mail-list-empty-search-title = Nessun messaggio corrisponde
mail-move-done = Spostate { $count } conversazioni in { $folder }.
mail-move-no-match = Nessuna cartella corrisponde.
mail-move-none = Niente è stato spostato.
mail-move-one-account = Seleziona messaggi di una casella alla volta.
mail-move-search = Cerca cartelle
mail-move-title = Sposta nella cartella
mail-move-to = Sposta in…
mail-offline-desc = Mostro i messaggi già scaricati. Invio e archiviazione richiedono una connessione.
mail-online-resumed = Di nuovo online.
mail-rail-collapse = Comprimi caselle
mail-rail-expand = Espandi caselle
mail-rail-toggle = Mostra o nascondi le caselle
mail-reading-pane-hide = Nascondi riquadro di lettura
mail-reading-pane-show = Mostra riquadro di lettura
mail-refresh = Aggiorna
mail-shortcut-archive = Archivia conversazione
mail-forwarded-message = Messaggio inoltrato
mail-forward-from = Da: { $value }
mail-forward-date = Data: { $value }
mail-forward-subject = Oggetto: { $value }
mail-forward-empty = Il messaggio originale non ha un corpo di testo.
mail-forward-attachments = Allegati: { $value }
mail-forward-load-failed = Impossibile caricare il messaggio originale, quindi non è stato inoltrato.
mail-forward-attachments-unnamed = Allegati: inclusi (nomi dei file non disponibili)
mail-shortcut-compose = Nuovo messaggio
mail-shortcut-disabled-hint = Le scorciatoie si mettono in pausa mentre scrivi in un campo.
mail-shortcut-forward = Inoltra
mail-shortcut-help = Mostra questa guida
mail-shortcut-next = Conversazione successiva
mail-shortcut-open-conv = Apri conversazione
mail-shortcut-previous = Conversazione precedente
mail-shortcut-reply = Rispondi
mail-shortcut-reply-all = Rispondi a tutti
mail-shortcut-search = Cerca
mail-shortcut-undo = Annulla archiviazione
mail-shortcuts-title = Scorciatoie da tastiera
mail-thread-forward = Inoltra
mail-thread-more = Altro
mail-thread-select = Seleziona { $subject }
mail-undo-expired = Il tempo per annullare è scaduto.
mail-tracking-prefs = Impostazioni notifiche
mail-tracking-mute = Silenzia le notifiche di possibile apertura per 24 ore
mail-tracking-quiet = Ore di silenzio
mail-tracking-quiet-from = dalle
mail-tracking-quiet-to = alle
mail-tracking-prefs-save = Salva impostazioni notifiche
mail-tracking-prefs-saved = Impostazioni notifiche salvate.
mail-tracking-prefs-failed = Impostazioni notifiche non salvate.
mail-count-selected = { $count } selezionati
mail-search-results = { $count } risultati per “{ $query }”
mail-search-load-more = Carica altro
mail-search-loaded = { $count } caricati per “{ $query }”
mail-search-loaded-count = { $count } caricati

# #3675 — Mail compose toolbar commands (mail keeps its own namespace).
mail-command-attach = Allega file
mail-command-bold = Grassetto
mail-command-italic = Corsivo
mail-command-underline = Sottolineato
mail-command-bulleted-list = Elenco puntato
mail-command-numbered-list = Elenco numerato
mail-command-insert-link = Inserisci collegamento
mail-command-insert-image = Inserisci immagine
mail-command-insert-template = Inserisci modello
mail-command-insert-signature = Inserisci firma
mail-placeholder-email = tu@esempio.com
mail-refresh-unavailable = Impossibile aggiornare le email. Riprova.

mail-followup-review = Rivedi prima di creare
mail-followup-review-hint = Preparato dalla conversazione e-mail “{title}”. Nulla viene creato finché non confermi.
mail-followup-prefill = Precompilato per la revisione
mail-followup-thread = Conversazione e-mail
mail-followup-opened = Aperto in {app} per la revisione — non ancora creato.
mail-followup-confirm-copy = Conferma copia
mail-followup-drive-saving = Salvataggio copia su Drive...
mail-followup-drive-created = Copia salvata su Drive.
mail-followup-destination-task = Attività — nuova attività
mail-followup-destination-calendar = Calendario — nuovo evento
mail-followup-destination-meet = Meet — nuova sala riunioni
mail-followup-destination-drive = Drive — copia da e-mail
mail-followup-permission-task = Crea un’attività visibile all’area di lavoro e ai responsabili.
mail-followup-permission-calendar = Crea un evento sul tuo calendario; gli ospiti necessitano di invito.
mail-followup-permission-meet = Crea una sala riunioni in questa area di lavoro; gli accessi usano il tuo account.
mail-followup-permission-drive = Copia il contenuto selezionato nella tua area Drive.
mail-followup-prefill-task = Titolo e scadenza (se indicati) con il riferimento della conversazione; nulla viene salvato fino a Crea attività.
mail-followup-prefill-calendar = Titolo e orario di inizio/fine con il riferimento della conversazione; nulla viene salvato fino a Salva.
mail-followup-prefill-meet = Titolo e descrizione con il riferimento della conversazione; nulla viene creato fino a Crea e partecipa.
mail-followup-prefill-drive = Copia Drive con il riferimento della conversazione e gli allegati selezionati; nulla viene salvato fino a Conferma copia.
mail-download-attachment = Scarica allegato
mail-sent-success = Email inviata
mail-sent-local-demo = Salvato in Inviate nella casella demo locale. Nessun messaggio esterno è stato inviato.
mail-label-created = Etichetta creata
mail-template-saved = Modello salvato
mail-rule-delete-confirm = Eliminare questa regola?
mail-rule-deleted = Regola eliminata
mail-rule-delete-failed = Impossibile eliminare la regola. Riprova.

# #3680 work item / narrow / review strings
mail-followup-from-email = Follow-up dall’email
mail-followup-participants = Partecipanti
mail-followup-participants-empty = Nessun partecipante selezionato.
mail-rail-resize-label = Ridimensiona la barra delle caselle
mail-rail-resize-hint = Trascina o usa i tasti freccia per ridimensionare la barra delle caselle
mail-draft-minimized-label = Bozza ridotta: {subject}

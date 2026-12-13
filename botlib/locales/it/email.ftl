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

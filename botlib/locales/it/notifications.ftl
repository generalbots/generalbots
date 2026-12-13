notification-title-new-message = Nuovo messaggio
notification-title-task-due = Esecuzione attività
notification-title-task-assigned = Attività assegnata
notification-title-task-completed = Completato
notification-title-meeting-reminder = Meeting promemoria
notification-title-meeting-started = Iniziato incontro
notification-title-file-shared = File condiviso
notification-title-file-uploaded = File caricato
notification-title-comment-added = Nuovo commento
notification-title-mention = Sei stato nominato.
notification-title-system = Notifica di sistema
notification-title-security = Allarme sicurezza
notification-title-update = Aggiorna disponibile
notification-title-error = Si è verificato un errore
notification-title-success = Successo
notification-title-warning = Attenzione
notification-title-info = Informazioni

notification-message-new = Hai un nuovo messaggio da { $sender }
notification-message-unread = Hai { $count ->
    [one] { $count } messaggio non letto
    *[other] { $count } messaggi non letti
    }
notification-task-due-soon = L'attività "{ $task }" è dovuta in { $time }
notification-task-due-today = L'attività "{ $task }" è prevista oggi
notification-task-due-overdue = L'attività "{ $task }" è in ritardo di { $time }
notification-task-assigned-to-you = Sei stato assegnato all'attività "{ $task }"
notification-task-assigned-by = { $assigner } ti ha assegnato a "{ $task }"
notification-task-completed-by = { $user } Completato l'attività "{ $task }"
notification-task-status-changed = L'attività "{ $task }" è cambiata in { $status }

notification-meeting-in-minutes = La riunione "{ $meeting }" inizia in minuti { $minutes }
notification-meeting-starting-now = L'incontro "{ $meeting }" inizia ora
notification-meeting-cancelled = La riunione "{ $meeting }" è stata annullata
notification-meeting-rescheduled = L'incontro "{ $meeting }" è stato riprogrammato a { $datetime }
notification-meeting-invite = { $inviter } ti ha invitato a "{ $meeting }"
notification-meeting-response = { $user } { $response } il tuo invito alla riunione

notification-file-shared-with-you = { $sharer } condiviso "{ $filename }" con te
notification-file-uploaded-by = { $uploader } caricato "{ $filename }"
notification-file-modified = "{ $filename }" è stato modificato da { $user }
notification-file-deleted = "{ $filename }" è stato eliminato da { $user }
notification-file-download-ready = Il tuo file "{ $filename }" è pronto per il download
notification-file-upload-complete = Caricamento di "{ $filename }" completato con successo
notification-file-upload-failed = Caricamento di "{ $filename }" non riuscito

notification-comment-on-task = { $user } commentato l'attività "{ $task }"
notification-comment-on-file = { $user } commentato su "{ $filename }"
notification-comment-reply = { $user } ha risposto al tuo commento
notification-mention-in-comment = { $user } ha menzionato in un commento
notification-mention-in-chat = { $user } ti ha menzionato in { $channel }

notification-login-new-device = Nuovo login rilevato da { $device } in { $location }
notification-login-failed = Tentativo di accesso non riuscito sul Suo account
notification-password-changed = La password è stata cambiata con successo
notification-password-expiring = La tua password scade in { $days } giorni
notification-session-expired = La tua sessione è scaduta
notification-account-locked = Il tuo account è stato bloccato
notification-two-factor-enabled = L'autenticazione a due fattori è stata abilitata
notification-two-factor-disabled = L'autenticazione a due fattori è stata disabilitata

notification-subscription-expiring = Il tuo abbonamento scade in { $days } giorni
notification-subscription-expired = Il tuo abbonamento è scaduto
notification-subscription-renewed = Il tuo abbonamento è stato rinnovato fino a { $date }
notification-payment-successful = Il pagamento di { $amount } è stato un successo
notification-payment-failed = Pagamento di { $amount } non riuscito
notification-invoice-ready = La tua fattura per { $period } è pronta

notification-bot-response = { $bot } ha risposto alla tua interrogazione
notification-bot-error = { $bot } ha riscontrato un errore
notification-bot-offline = { $bot } è attualmente offline
notification-bot-online = { $bot } è ora online
notification-bot-updated = { $bot } è stato aggiornato

notification-system-maintenance = Manutenzione del sistema prevista per { $datetime }
notification-system-update = Aggiornamento del sistema disponibile: { $version }
notification-system-restored = Il sistema è stato ripristinato
notification-system-degraded = Il sistema sta sperimentando prestazioni degradate

notification-action-view = Vista
notification-action-dismiss = Ignora
notification-action-mark-read = Contrassegna come letto
notification-action-mark-all-read = Contrassegna tutto come letto
notification-action-settings = Impostazioni di notifica
notification-action-reply = Rispondi
notification-action-open = Apri
notification-action-join = Entra
notification-action-accept = Accetta
notification-action-decline = Rifiuti

notification-time-just-now = Proprio ora
notification-time-minutes = { $count ->
    [one] { $count } minuto fa
    *[other] { $count } minuti fa
    }
notification-time-hours = { $count ->
    [one] { $count } ora fa
    *[other] { $count } ore fa
    }
notification-time-days = { $count ->
    [one] { $count } giorno fa
    *[other] { $count } giorni fa
    }
notification-time-weeks = { $count ->
    [one] { $count } settimana fa
    *[other] { $count } settimane fa
    }

notification-preference-all = Tutte le notifiche
notification-preference-important = Solo importante
notification-preference-none = Nessuno
notification-preference-email = Notifiche email
notification-preference-push = Notifica di push
notification-preference-in-app = Notificazioni in-app
notification-preference-sound = Suono abilitato
notification-preference-vibration = Vibrazioni attivate

notification-empty = Nessuna notifica
notification-empty-description = Siete tutti in trappola!
notification-load-more = Carica di più
notification-clear-all = Cancellare tutte le notifiche
notification-filter-all = Tutto
notification-filter-unread = Non letto
notification-filter-mentions = Menzioni
notification-filter-tasks = Compiti
notification-filter-messages = Messaggi
notification-filter-system = Sistema

notification-digest-subject = Il vostro generale Bots settimanalmente digeribile

# #3370/#3371 share notifications
notification-title-shared = Condiviso con te
notification-share-body = { $sharer } ha condiviso un elemento con te (accesso { $role })

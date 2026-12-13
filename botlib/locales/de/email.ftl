# Transactional email text (#2094). Subject and body only; MIME and envelope stay untouched.

email-greeting = Hallo { $name },
email-signoff = Mit freundlichen Grüßen,
email-team = Ihr General Bots Team
email-welcome-subject = Willkommen bei General Bots Cloud — Tarif { $plan }
email-welcome-body = Willkommen bei General Bots Cloud! Ihr Tarif { $plan } ist jetzt aktiv. Sie können jetzt Bots erstellen und Ihren Arbeitsbereich unter { $url } verwalten.
email-invoice-subject = Rechnung #{ $invoice } — General Bots Cloud
email-invoice-body = Eine neue Rechnung wurde erstellt. Rechnung: { $invoice }. Betrag: { $amount } { $currency }. Details finden Sie unter { $url }
email-payment-success-subject = Zahlung bestätigt — General Bots Cloud
email-payment-success-body = Ihre Zahlung über { $amount } { $currency } wurde bestätigt. Tarif: { $plan }. Vielen Dank für Ihr Abonnement!
email-subscription-activated-subject = Abonnement aktiviert — General Bots Cloud
email-subscription-activated-body = Ihr Abonnement { $plan } ist jetzt aktiv. Sie können es unter { $url } verwalten.
email-recurring-charge-subject = Wiederkehrende Abbuchung — Rechnung #{ $invoice }
email-recurring-charge-body = Ihr wiederkehrendes Abonnement wurde belastet. Rechnung: { $invoice }. Betrag: { $amount } { $currency }. Details finden Sie unter { $url }
email-payment-failed-subject = Zahlung fehlgeschlagen — Handlungsbedarf
email-payment-failed-body = Ihre Zahlung über { $amount } { $currency } ist fehlgeschlagen. Rechnung: { $invoice }. Bitte aktualisieren Sie Ihre Zahlungsmethode unter { $url }
email-subscription-cancelled-subject = Abonnement gekündigt — General Bots Cloud
email-subscription-cancelled-body = Ihr Abonnement { $plan } wurde gekündigt. Wenn Sie es reaktivieren möchten, besuchen Sie { $url }
email-grace-warning-subject = Zahlung überfällig — Warnung vor Dienstsperrung
email-grace-warning-body = Ihre Zahlung ist überfällig. Ihr Dienst wird in { $days } Tagen gesperrt. Bitte aktualisieren Sie Ihre Zahlungsmethode umgehend unter { $url }
email-invitation-subject = Einladung zu { $org }
email-invitation-body = Sie wurden eingeladen, { $org } beizutreten. Nehmen Sie Ihre Einladung unter { $url } an. Diese Einladung läuft am { $expires } ab.
email-quota-limit-reached = Sie haben Ihr Kontingent für { $metric } erreicht.
email-quota-threshold = Sie haben { $current }% Ihres Kontingents für { $metric } verbraucht (Schwelle: { $threshold }%).
email-metric-messages = Nachrichten
email-metric-storage = Speicher
email-metric-api-calls = API-Aufrufe
email-metric-bots = Bots
email-metric-users = Benutzer
email-metric-kb-documents = Wissensdatenbank-Dokumente
email-metric-apps = Apps
email-metric-emails-per-day = E-Mails pro Tag
email-metric-builds-per-day = Builds pro Tag
email-metric-uploads-per-hour = Uploads pro Stunde

# Sharing and mention notifications (#2094)
email-share-subject = { $sender } hat "{ $file }" mit Ihnen geteilt
email-share-download = { $file } herunterladen
email-share-link-expires = Dieser Link läuft am { $date } ab. Sie können ihn jederzeit widerrufen.
email-share-link-no-expiry = Dieser Link läuft nicht ab. Sie können ihn jederzeit widerrufen.
email-mention-subject = { $author } hat Sie in einem Kommentar erwähnt
email-mention-body = { $author } hat Sie in { $resource_type } ({ $resource_id }) erwähnt. "{ $preview }" Öffnen Sie die App, um den Beitrag zu sehen und zu antworten.

# semantic i18n key (#2542)
mail-new-message = Neue Nachricht

# semantic i18n key (#2542)
mail-cc-bcc = Cc/Bcc

# semantic i18n key (#2542)
mail-subject-label = Betreff:

# semantic i18n key (#2542)
mail-track-opens = Öffnungen verfolgen

# semantic i18n key (#2542)
mail-request-read-receipt = Lesebestätigung anfordern

# semantic i18n key (#2542)
mail-priority-normal = Normale Priorität

# semantic i18n key (#2542)
mail-priority-high = Hohe Priorität

# semantic i18n key (#2542)
mail-priority-low = Niedrige Priorität

# semantic i18n key (#2542)
mail-dialog-templates-title = E-Mail-Vorlagen

# semantic i18n key (#2542)
mail-dialog-new-template = + Neue Vorlage

# semantic i18n key (#2542)
mail-dialog-signatures-title = E-Mail-Signaturen

# semantic i18n key (#2542)
mail-dialog-new-signature = + Neue Signatur

# semantic i18n key (#2542)
mail-dialog-rules-title = E-Mail-Regeln

# semantic i18n key (#2542)
mail-dialog-new-rule = + Neue Regel

# semantic i18n key (#2542)
mail-dialog-automatic-replies-title = Automatische Antworten

# semantic i18n key (#2542)
mail-dialog-send-automatic-replies = Automatische Antworten senden

# semantic i18n key (#2542)
mail-dialog-start-date = Startdatum

# semantic i18n key (#2542)
mail-dialog-end-date = Enddatum

# semantic i18n key (#2542)
mail-dialog-reply-only-org = Nur an Personen in meiner Organisation senden

# semantic i18n key (#2542)
mail-dialog-add-account-title = E-Mail-Konto hinzufügen

# semantic i18n key (#2542)
mail-dialog-account-name = Kontoname

# semantic i18n key (#2542)
mail-dialog-imap-server = IMAP-Server

# semantic i18n key (#2542)
mail-dialog-imap-port = IMAP-Port

# semantic i18n key (#2542)
mail-dialog-smtp-server = SMTP-Server

# semantic i18n key (#2542)
mail-dialog-smtp-port = SMTP-Port

# semantic i18n key (#2542)
mail-dialog-use-ssl-tls = SSL/TLS verwenden

# semantic i18n key (#2542)
mail-dialog-add-account-action = Konto hinzufügen

# semantic i18n key (#2542)
mail-dialog-schedule-send-title = Senden planen

# semantic i18n key (#2542)
mail-dialog-schedule-action = Planen

# semantic i18n key (#2542)
mail-manage-labels-title = Labels verwalten

# semantic i18n key (#2542)
mail-label-name = Labelname

# semantic i18n key (#2542)
mail-label-color = Farbe

# semantic i18n key (#2542)
mail-new-signature-title = Neue E-Mail-Signatur

# semantic i18n key (#2542)
mail-signature-name = Signaturname

# semantic i18n key (#2542)
mail-html-content = HTML-Inhalt

# semantic i18n key (#2542)
mail-new-rule-title = Neue E-Mail-Regel

# semantic i18n key (#2542)
mail-rule-name = Regelname

# semantic i18n key (#2542)
mail-condition-sender-contains = Bedingung (Absender enthält)

# semantic i18n key (#2542)
mail-action-star = Markieren

# semantic i18n key (#2542)
mail-new-template-title = Neue E-Mail-Vorlage

# semantic i18n key (#2542)
mail-template-name = Vorlagenname

# semantic i18n key (#2542)
mail-body-html = HTML-Textkörper

# semantic i18n key (#2542)
mail-placeholder-label-name = z. B. Arbeit
mail-placeholder-signature-name = z. B. Professionelle Signatur
mail-placeholder-signature-content = Mit freundlichen Grüßen,<br><b>Ihr Name</b>

# semantic i18n key (#2542)
mail-placeholder-rule-name = z. B. Newsletter archivieren
mail-placeholder-rule-condition = z. B. Newsletter
mail-placeholder-template-name = z. B. Willkommens-E-Mail
mail-placeholder-template-subject = Standard-Willkommensbetreff
mail-placeholder-template-body = Hallo {{name}}, willkommen auf unserer Plattform!
mail-placeholder-autoreply-subject = Betreff der Antwort
mail-placeholder-autoreply-message = Ihre automatische Antwortnachricht...

# semantic i18n key (#2542)
mail-placeholder-search-emails = E-Mails suchen...
mail-placeholder-recipients = Empfänger
mail-placeholder-carbon-copy = Kopie
mail-placeholder-blind-carbon-copy = Blindkopie
mail-placeholder-subject = Betreff
mail-placeholder-compose-message = Nachricht schreiben...
mail-placeholder-account-name = Arbeit, Privat usw.

# semantic i18n key (#2542)
mail-placeholder-imap-server = imap.beispiel.de
mail-placeholder-smtp-server = smtp.beispiel.de
mail-placeholder-username-or-email = Benutzername oder E-Mail
mail-placeholder-password = ••••••••

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
mail-state-empty-title = Dieser Ordner ist leer
mail-state-empty-desc = Neue Nachrichten kommen hier an. Schreiben Sie selbst eine, wenn Sie das Gespräch beginnen möchten.
mail-state-empty-action = Nachricht schreiben
mail-state-loading = E-Mails werden geladen…
mail-templates-empty-title = Noch keine Vorlagen
mail-templates-empty-desc = Eine Vorlage speichert Betreff und Text, die Sie oft senden, damit Sie sie nie neu tippen.
mail-templates-empty-action = Vorlage erstellen
mail-signatures-empty-title = Noch keine Signaturen
mail-signatures-empty-desc = Eine Signatur wird an Ihre Nachrichten angehängt. Name, Funktion und Kontaktdaten einmal eintragen.
mail-signatures-empty-action = Signatur erstellen
mail-rules-empty-title = Noch keine Regeln
mail-rules-empty-desc = Eine Regel sortiert, markiert oder löscht eingehende Mail automatisch, etwa alles von einem Absender.
mail-rules-empty-action = Regel erstellen

mail-recipient-suggestions = Recipient suggestions

# Compose attachment action (#3100)
mail-remove-attachment = Anhang entfernen

# Message list marker for a message that carries parts (#3075)
mail-has-attachment = Enthält Anhänge

# Chat SEND MAIL configuration and delivery notices (#3083)
mail-send-not-configured = Der E-Mail-Versand ist nicht konfiguriert: fehlend { $keys }. Hinterlegen Sie die Postfach-Einstellungen unter Einstellungen › Mail.
mail-send-no-mailbox = Es ist kein Postfach verbunden: Fügen Sie Ihr E-Mail-Konto unter Einstellungen › Mail hinzu, damit Nachrichten von Ihrer eigenen Adresse und nicht vom gemeinsamen Bot-Relay gesendet werden.
mail-send-mailbox-credential = Das Postfach { $account } hat keine nutzbaren Zugangsdaten: Verbinden Sie es unter Einstellungen › Mail erneut.
mail-send-delivery-failed = Die E-Mail konnte nicht zugestellt werden: Der Mailserver hat sie nicht angenommen. Ein Administrator kann das Serverprotokoll prüfen.
mail-send-disabled = Der E-Mail-Versand ist in diesem Build nicht verfügbar (das Mail-Feature ist nicht aktiviert).

# Mailbox sync failure banner in the message list (#3206)
mail-sync-banner-title = Postfach konnte nicht synchronisiert werden
mail-sync-banner-last-sync = Letzte erfolgreiche Synchronisierung:
mail-sync-banner-never = nie
mail-sync-banner-retry = Erneut versuchen
mail-sync-banner-stale = Es werden die zuletzt geladenen Nachrichten angezeigt.

# Plain reason shown instead of the server's raw error text (#3230)
# The raw text stays in user_email_accounts.last_error and the log.
mail-sync-reason-auth = Der Mailserver hat Benutzername oder Passwort abgelehnt.
mail-sync-reason-connect = Der Mailserver war nicht erreichbar.
mail-sync-reason-unknown = Das Postfach konnte nicht synchronisiert werden. Prüfen Sie die Kontoeinstellungen.
mail-sync-badge-error = Synchronisierungsfehler

mail-send-sent = E-Mail gesendet: { $id }

# Conversation view (#3232): one row per thread.
mail-thread-message-count = { $count } Nachrichten
mail-thread-unread-count = { $count } ungelesen
mail-thread-senders-more = +{ $count } weitere
mail-thread-show-quoted = Zitierten Text anzeigen
mail-thread-empty = Keine Nachrichten in dieser Unterhaltung
mail-thread-mark-read = Als gelesen markieren
mail-thread-mark-unread = Als ungelesen markieren
mail-thread-star = Markieren
mail-thread-unstar = Markierung entfernen
mail-thread-starred = Markiert
mail-thread-archive = Archivieren
mail-thread-actions = Unterhaltungsaktionen
mail-thread-signin-required = Melde dich an, um diese Unterhaltung zu ändern
mail-thread-action-failed = Die Unterhaltung konnte nicht aktualisiert werden
mail-conversation-empty = Noch keine Unterhaltungen
mail-list-error-title = E-Mails konnten nicht geladen werden
mail-list-error-desc = Es ist ein Fehler aufgetreten. Bitte später erneut versuchen.
mail-thread-refresh = Unterhaltung aktualisieren

# #3298 — eine wartende Nachricht nennt die Wartezeit und den nächsten Versuch.
mail-queue-title = Postausgang — wartet auf Versand
mail-queue-to = an { $recipients }
mail-queue-waiting = seit { $age } in der Warteschlange · neuer Versuch in { $wait }
mail-queue-waiting-due = seit { $age } in der Warteschlange · neuer Versuch jetzt
mail-queue-attempts-none = noch nicht versucht
mail-queue-attempts-one = 1 Versuch fehlgeschlagen
mail-queue-attempts-many = { $count } Versuche fehlgeschlagen
mail-queue-dead = nicht gesendet — siehe Protokoll
mail-queue-dead-count = { $count } Nachrichten wurden nicht gesendet — siehe Protokoll
mail-queue-duration-seconds = { $count } s
mail-queue-duration-minutes = { $count } min
mail-queue-duration-hours = { $count } h
mail-queue-duration-days = { $count } T

# #3370/#3371 share notifications
email-share-invite-subject = { $sender } hat ein Element mit Ihnen geteilt
email-share-invite-body = { $sender } hat Ihnen { $role }-Zugriff auf ein geteiltes Element in General Bots gegeben.
email-share-invite-open = In General Bots öffnen

# #3487 — shared Send email action: Mail compose draft from an app record
mail-record-subject = Über { $label }
mail-record-context = Bezug: { $label }
mail-record-draft-ready = Entwurf in Mail bereit – prüfen und bei Bedarf senden. Es wurde nichts gesendet.
mail-record-draft-waiting = Ein anderer Entwurf ist offen. Schließen oder verwerfen Sie ihn und wählen Sie erneut E-Mail senden.
mail-record-draft-denied = Sie haben keine Berechtigung, E-Mails zu senden.
mail-record-no-recipient = Dieser Datensatz hat keine E-Mail-Adresse.

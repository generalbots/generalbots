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
mail-autoreply-error-date-invalid = Geben Sie ein gültiges Start- und Enddatum ein.

# semantic i18n key (#2542)
mail-autoreply-error-end-before-start = Wählen Sie ein Enddatum nach dem Startdatum.

# semantic i18n key (#2542)
mail-autoreply-error-body = Schreiben Sie die Antwort, die die Empfänger erhalten.

# semantic i18n key (#2542)
mail-autoreply-saving = Wird gespeichert…

# semantic i18n key (#2542)
mail-autoreply-saved = Einstellungen für automatische Antworten gespeichert.

# semantic i18n key (#2542)
mail-autoreply-save-failed = Die automatische Antwort konnte nicht gespeichert werden. Versuchen Sie es erneut.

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
mail-rules-error-title = Ihre Regeln konnten nicht geladen werden
mail-rules-error-desc = Die Regelliste konnte nicht geladen werden. Prüfen Sie Ihre Verbindung und versuchen Sie es erneut.
mail-rule-updating = Wird aktualisiert…
mail-rule-enabled = Regel aktiviert
mail-rule-disabled = Regel deaktiviert
mail-rule-update-failed = Die Regel konnte nicht aktualisiert werden. Versuchen Sie es erneut.

mail-rule-name-required = Geben Sie der Regel einen Namen.
mail-rule-sender-required = Geben Sie einen Teil der Absenderadresse ein, z. B. @firma.de.
mail-rule-scope-hint = Nur neu eingehende E-Mails werden geprüft. Nachrichten, die bereits im Postfach liegen, bleiben unverändert.
mail-rule-effect = Passende neue E-Mails werden so behandelt: { $action }.
mail-rule-created = Regel „{ $name }“ erstellt
mail-rule-create-failed = Die Regel konnte nicht erstellt werden. Versuchen Sie es erneut.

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

# #3483 / #3484 — recipient chips, drafts and the signature designer
mail-recipient-source-xrm = Kontakt
mail-recipient-source-recent = Zuletzt
mail-recipient-source-directory = Verzeichnis
mail-recipient-scope = Vorschläge für { $account }
mail-recipient-invalid = { $address } ist keine gültige E-Mail-Adresse.
mail-recipient-domain-unknown = { $address } ist keine vollständige E-Mail-Adresse, und es ist keine Organisationsdomain konfiguriert.
mail-recipient-duplicate = { $address } ist bereits ein Empfänger.
mail-recipient-count = { $count } Empfänger ausgewählt
mail-recipient-added = { $count } Adressen hinzugefügt
mail-recipient-pasted = { $count } Adressen eingefügt
mail-recipient-removed = { $address } entfernt
mail-recipient-moved = { $address } nach { $field } verschoben.
mail-recipient-move = Empfänger verschieben
mail-recipient-move-to = Verschieben nach
mail-recipient-move-heading = { $address } verschieben nach…
mail-recipient-remove = { $address } entfernen
mail-recipient-required = Fügen Sie mindestens einen Empfänger hinzu.
mail-recipient-fix-invalid = Korrigieren Sie die markierte Adresse vor dem Senden: { $address }
mail-compose-minimize = Minimieren
mail-attachment-inline = Inline
mail-attachment-unreadable = { $name } konnte nicht gelesen werden. Die Nachricht wurde nicht gesendet: Entfernen Sie diesen Anhang oder wählen Sie die Datei erneut aus.
mail-attachment-unreadable-generic = Ein Anhang konnte nicht gelesen werden. Die Nachricht wurde nicht gesendet: Entfernen Sie ihn oder wählen Sie die Datei erneut aus.
mail-schedule-date-required = Wählen Sie Datum und Uhrzeit
mail-schedule-datetime-invalid = Wählen Sie ein gültiges Datum und eine gültige Uhrzeit
mail-schedule-future-required = Wählen Sie ein zukünftiges Datum und eine Uhrzeit
mail-schedule-unavailable = Planung ist nicht verfügbar. Die Nachricht bleibt in Entwürfen.
mail-schedule-created = Geplant für { $when }
mail-draft-kept = Entwurf auf diesem Gerät gespeichert
mail-draft-restored = Entwurf wiederhergestellt

mail-compose-discard-title = Diesen Entwurf verwerfen?
mail-compose-discard-message = Das Fenster wird geschlossen und entfernt Empfänger, Betreff, Text und nicht gesendete Anhänge, einschließlich der auf diesem Gerät gespeicherten Kopie.
mail-compose-discard-confirm = Entwurf verwerfen
mail-compose-discard-cancel = Weiter schreiben
mail-draft-unsent = Ein nicht gesendeter Entwurf ist verfügbar.
mail-draft-restore-action = Entwurf wiederherstellen
mail-draft-replace-title = Die Antwort, die Sie schreiben, ersetzen?
mail-draft-replace-message = „{ $subject }“ wiederherstellen? Das ersetzt Empfänger, Betreff und Text in diesem Fenster. Ihre Antwort bleibt erhalten, wenn Sie weiterschreiben.
mail-draft-replace-confirm = Durch Entwurf ersetzen
mail-draft-replace-cancel = Antwort weiterschreiben
mail-draft-attachment-missing = Bitte { $name } erneut anhängen: zu groß zum Speichern.
mail-draft-local-failed = Der Entwurf bleibt nur in diesem Fenster: Browserspeicher ist voll.
mail-signature-editor-title = Signatur-Designer
mail-signature-content = Inhalt
mail-signature-layout = Layout
mail-signature-layout-stacked = Untereinander
mail-signature-layout-inline = Nebeneinander
mail-signature-display-name = Anzeigename
mail-signature-role = Rolle
mail-signature-email = E-Mail
mail-signature-phone = Telefon
mail-signature-links = Links
mail-signature-add-link = Link hinzufügen
mail-signature-link-label = Linktext
mail-signature-link-url = Linkadresse
mail-signature-link-placeholder = https://
mail-signature-remove-link = Link entfernen
mail-signature-logo = Logo (SVG)
mail-signature-logo-alt = Logo-Beschreibung
mail-signature-remove-logo = Logo entfernen
mail-signature-scope = Verwendung und Aussehen
mail-signature-accent = Akzentfarbe
mail-signature-background = Hintergrundfarbe
mail-signature-accounts = Mit Konten verwenden
mail-signature-use-new = Neue Nachrichten
mail-signature-use-replies = Antworten
mail-signature-preview-desktop = Desktop
mail-signature-preview-narrow = Schmal
mail-signature-preview-plain = Nur Text
mail-signature-preview-dark = Dunkelmodus
mail-signature-preview-placeholder = Die Vorschau nutzt Beispielwerte; Platzhalter werden nie gespeichert.
mail-signature-saved = Signatur gespeichert
mail-signature-name-required = Geben Sie der Signatur einen Namen.
mail-signature-load-failed = Die Signatur konnte nicht geladen werden.
mail-signature-none = Es ist keine Standardsignatur festgelegt. Wählen Sie eine Standardsignatur unter Signaturen aus und fügen Sie sie erneut ein.
mail-signature-insert = Signatur einfügen
mail-signature-default = Standard
mail-signature-preview = Signaturvorschau
mail-signature-rendering = Bild wird gerendert…
mail-signature-logo-ready = Logo geprüft und bereit.
mail-signature-save-failed = Die Signatur wurde nicht gespeichert.
signature-source-empty = Das Logo ist leer.
signature-source-too-large = Das Logo ist zu groß.
signature-source-active-content = Das Logo enthält aktive Inhalte und wurde abgelehnt.
signature-source-external-resource = Das Logo versucht, eine externe Ressource zu laden, und wurde abgelehnt.
signature-source-dimensions = Die Logo-Abmessungen sind zu groß.
signature-source-not-svg = Wählen Sie ein SVG-Logo.
signature-design-invalid = Das Signatur-Design ist ungültig.
signature-design-invalid-link = Ein Link muss mit https://, mailto: oder tel: beginnen.
signature-design-too-long = Eine Signaturzeile ist zu lang.
signature-design-required = Fügen Sie Signaturinhalt hinzu.
signature-image-invalid = Das Signaturbild ist ungültig.
signature-image-missing = Das Signaturbild fehlt.
signature-image-too-large = Das Signaturbild ist zu groß.
signature-image-not-jpeg = Das Signaturbild muss ein JPEG sein.
signature-image-dimensions = Die Abmessungen des Signaturbilds liegen außerhalb des zulässigen Bereichs.
signature-image-encode-failed = Das Signaturbild konnte nicht kodiert werden.
signature-image-content-id = Der Verweis auf das Signaturbild ist ungültig.

# #3485 tone review, #3486 thread context, #3468/#3469 tracking privacy

mail-tone-label = Ton
mail-tone-neutral = Neutral
mail-tone-warm = Warm
mail-tone-concise = Knapp
mail-tone-formal = Formell
mail-tone-firm = Bestimmt
mail-tone-review = Neufassung prüfen
mail-tone-hint = Nichts ändert sich, bis Sie übernehmen.
mail-tone-review-title = Neufassung prüfen
mail-tone-review-note = Zitate, Links, Adressen, Werte und Ihre Signatur bleiben unverändert.
mail-tone-before = Vorher
mail-tone-after = Nachher
mail-tone-protected = Geschützt und unverändert.
mail-tone-discard = Verwerfen
mail-tone-undo = Letzte Übernahme rückgängig machen
mail-tone-apply = Übernehmen
mail-tone-sensitive-confirm = Dieser Entwurf kann sensible Daten enthalten. Ich stimme zu, ihn für diese Neufassung an den KI-Anbieter zu senden.
mail-tone-continue = Weiter
mail-tone-working = Vergleich wird vorbereitet…
mail-tone-sensitive = Dieser Entwurf kann sensible Daten enthalten. Bestätigen Sie vor dem Senden an den KI-Anbieter.
mail-tone-sensitive-required = Aktivieren Sie die Bestätigung, um fortzufahren.
mail-tone-disabled = Tonänderungen sind für diese Organisation deaktiviert.
mail-tone-offline = Die Neufassung konnte nicht vorbereitet werden. Der Entwurf ist unverändert; versuchen Sie es erneut.
mail-tone-empty = Es gab nichts umzuschreiben.
mail-tone-protected-list = Unverändert: 
mail-tone-protected-none = In diesem Entwurf musste nichts geschützt werden.
mail-tone-source-ai = Vom KI-Assistenten geschrieben — vor dem Übernehmen prüfen.
mail-tone-source-offline = Aus Ihrem Text ohne KI-Anbieter erstellt.
mail-tone-unchanged = Die Neufassung ist mit dem Entwurf identisch.
mail-tone-changed = Der Entwurf hat sich während der Vorbereitung geändert. Der neuere Text bleibt erhalten — vergleichen Sie erneut.
mail-tone-compare-again = Erneut vergleichen
mail-tone-applied = Neufassung übernommen. Sie können sie noch rückgängig machen.
mail-tone-undone = Der vorherige Text wurde wiederhergestellt.
mail-tone-discarded = Neufassung verworfen. Der Entwurf ist unverändert.
mail-track-opens-optional = Mögliche Öffnungen verfolgen (optional)
mail-tracking-disclosure = Mir ist klar, dass ein Bildabruf nur eine Schätzung ist und blockiert werden kann.
mail-notify-opens = Bei einer möglichen Öffnung benachrichtigen
mail-possible-open-title = Mögliche Öffnung
mail-possible-open-body = Eine gesendete Nachricht wurde möglicherweise geöffnet. Öffnen Sie Sent zur Prüfung.
mail-tracking-empty-title = Keine verfolgten Nachrichten
mail-tracking-empty-desc = Die Öffnungsverfolgung ist optional und ausgeschaltet. Aktivieren Sie sie im Verfassen-Fenster für eine Nachricht.
mail-tracking-disclaimer = Ein Bildabruf beweist nicht, dass eine Person die Nachricht gelesen hat. Es sind Schätzungen.
mail-tracking-none = Keine Aktivität
mail-tracking-one = Mögliche Öffnung
mail-tracking-many = { $count } mögliche Öffnungen
mail-tracking-unknown = Aktivität — unbekannt
mail-tracking-uncertain = unsicher
mail-tracking-estimated = geschätzt
mail-tracking-revoked = widerrufen
mail-tracking-last = Letzte Aktivität: { $date }
mail-tracking-estimated-opens = mögliche Öffnungen (Schätzung)
mail-tracking-unknown-short = Unbekannt
mail-tracking-no-eligible = Keine Anfrage konnte einer Person zugeordnet werden.
mail-tracking-revoke = Verfolgung widerrufen
mail-tracking-revoked-note = Die Verfolgung wurde widerrufen. Spätere Anfragen werden ignoriert.
mail-tracking-detail-meta = Sendeaktivität für diese Nachricht
mail-tracking-sent = Gesendet
mail-tracking-to = An
mail-tracking-expires = Token läuft ab
mail-tracking-breakdown = Rohe Bildabrufe: { $raw } · nicht zugeordnet: { $unknown }
mail-tracking-delete = Verfolgungsdaten löschen
mail-tracking-back = Zurück zu Sent
mail-sent-summary-possible = { $count } mögliche Öffnungen (Schätzung)
mail-sent-summary-unknown = { $count } mit nicht zuordenbarer Aktivität
mail-sent-summary-details = Sent-Aktivität ansehen
mail-tracking-deleted = Verfolgungsdaten gelöscht
mail-tracking-deleted-desc = Diese Nachricht meldet keine Öffnungen mehr.
mail-tracking-revoke-failed = Die Verfolgung konnte nicht widerrufen werden.
mail-tracking-delete-failed = Die Verfolgungsdaten konnten nicht gelöscht werden.
mail-assist-title = Zu diesem Thread fragen
mail-assist-scope-note = Nur markierte Nachrichten werden gelesen; Bcc und Verfolgung bleiben außen vor.
mail-assist-intent = Absicht
mail-assist-intent-placeholder = Was möchten Sie wissen oder entwerfen?
mail-assist-reference = Referenz
mail-assist-scope = Nachrichten im Umfang
mail-assist-mode-ask = Zum Thread fragen
mail-assist-mode-summarize = Zusammenfassen
mail-assist-mode-commitments = Zusagen finden
mail-assist-mode-draft = Antwort entwerfen
mail-assist-ai = Vom KI-Assistenten geschrieben — vor der Nutzung prüfen.
mail-assist-offline = Aus dem ausgewählten Text ohne KI-Anbieter erstellt.
mail-assist-use-draft = Als Antwortentwurf verwenden
mail-assist-disclaimer = KI-Text kann falsch sein. Prüfen Sie Fakten, Namen, Daten und Anhänge vor dem Senden.
mail-assist-failed = Der Assistent konnte nicht antworten. Versuchen Sie es erneut.
mail-smart-reply-title = Intelligente Antworten
mail-smart-reply-preparing = Vorschläge werden vorbereitet…
mail-smart-reply-unavailable = Intelligente Antwort nicht verfügbar. Schreiben Sie eine Antwort oder versuchen Sie es erneut.
mail-smart-reply-templates = Antwortvorlagen
mail-smart-reply-question-1 = Ja — ich kann dabei helfen.
mail-smart-reply-question-2 = Mir fehlt ein Detail für eine genaue Antwort. Können Sie es präzisieren?
mail-smart-reply-question-3 = Ich prüfe die Fakten und antworte mit der genauen Information.
mail-smart-reply-scheduling-1 = Der vorgeschlagene Termin passt mir.
mail-smart-reply-scheduling-2 = Zu dieser Zeit kann ich nicht. Können wir eine andere wählen?
mail-smart-reply-scheduling-3 = Bitte bestätigen Sie die Zeit, die Ihnen passt.
mail-smart-reply-thanks-1 = Gern geschehen.
mail-smart-reply-thanks-2 = Freut mich, dass es geholfen hat.
mail-smart-reply-thanks-3 = Danke für die Aktualisierung.
mail-smart-reply-data-1 = Ich kann das angeforderte Element senden.
mail-smart-reply-data-2 = Ich prüfe, was ich habe, und teile es.
mail-smart-reply-data-3 = Welches Element brauchen Sie? Ich möchte das richtige senden.
mail-smart-reply-stale = Die Nachricht hat sich geändert. Wählen Sie erneut eine Antwort.
mail-smart-reply-ready = Antwort an { $name } zur Prüfung bereit
mail-followup-title = Aus diesem Thread erstellen
mail-followup-status = Vorbereitet — noch nicht erstellt
mail-followup-destination = Ziel
mail-followup-permissions = Berechtigungen
mail-followup-time = Zeiten
mail-followup-attachments = Angehängter Inhalt
mail-followup-open = Ziel öffnen
mail-followup-no-attachments = Keine Anhänge ausgewählt.
mail-followup-retry = Diese Aktion existierte bereits; dieselbe Aktion wird angezeigt, kein Duplikat.
mail-followup-default-title = Nachverfolgung aus einem Thread
mail-followup-failed = Die Nachverfolgung konnte nicht vorbereitet werden. Versuchen Sie es erneut.
mail-followup-task = Aufgabe
mail-followup-calendar = Kalendereinladung
mail-followup-meet = Meet-Nachverfolgung
mail-followup-drive = Drive-Kopie
mail-related-title = Verknüpfte Datensätze
mail-related-note = Nur was dieser Thread bereits zeigt — Bcc und Verfolgung bleiben privat.
mail-related-none = Noch kein Datensatz verknüpft. Suchen Sie unten, um den Thread zu verbinden.
mail-related-unlink = Verknüpfung lösen
mail-related-contact = Kontakt
mail-related-account = Konto
mail-related-opportunity = Verkaufschance
mail-related-ticket = Ticket
mail-related-search-placeholder = Diesen Workspace durchsuchen
mail-related-hint = Typ wählen und den Workspace durchsuchen.
mail-related-no-match = Kein passender Datensatz in diesem Workspace.
mail-related-link = Verknüpfen
mail-related-audit = Verknüpfungsverlauf
mail-related-link-failed = Der Datensatz konnte nicht verknüpft werden.
mail-related-unlink-failed = Die Verknüpfung konnte nicht gelöst werden.
mail-related-search-failed = Suche nicht verfügbar.

# Mail inbox, folders, triage and reading pane (#3466 / #3481 / #3482 / #3502)
mail-account-all = Alle Postfächer
mail-account-label = Postfach
mail-account-setup-hint = Verwende die Postfachadresse und die Namen der eingehenden und ausgehenden Server deines Anbieters. Nichts wird gespeichert, bevor die Verbindung geprüft ist.
mail-accounts = Konten
mail-add-account = Konto hinzufügen

# First-run sender/setup failures (#3831) — no server field names here.
mail-setup-missing-sender = Fügen Sie ein E-Mail-Konto hinzu, um diese Nachricht zu senden. Es wurde nichts gesendet.
mail-setup-missing-sender-detail = Ihre Nachricht bleibt geöffnet. Prüfen Sie sie nach der Einrichtung des Kontos und tippen Sie auf Senden.
mail-setup-auth-expired = Ihre E-Mail-Anmeldung ist abgelaufen oder wurde abgelehnt. Es wurde nichts gesendet.
mail-setup-auth-expired-detail = Melden Sie sich erneut beim Konto an und versuchen Sie dann erneut zu senden. Ihre Nachricht bleibt geöffnet.
mail-setup-permission = Dieses Konto darf keine E-Mails senden. Es wurde nichts gesendet.
mail-setup-permission-detail = Verwenden Sie einen anderen Absender oder bitten Sie einen Administrator um Erlaubnis, und versuchen Sie es erneut.
mail-setup-load-failed = Ihre E-Mail-Konten konnten nicht geladen werden. Es wurde nichts gesendet.
mail-setup-load-failed-detail = Prüfen Sie Ihre Verbindung und versuchen Sie es erneut.
mail-setup-unreachable = Der E-Mail-Server konnte nicht erreicht werden. Es wurde nichts gesendet.
mail-setup-unreachable-detail = Prüfen Sie Ihre Verbindung und die Servereinstellungen des Kontos, und versuchen Sie es erneut.
mail-setup-choose-account = Wählen Sie ein Konto, um diese Nachricht zu senden. Es wurde nichts gesendet.
mail-setup-choose-account-detail = Wählen Sie eines Ihrer E-Mail-Konten und tippen Sie erneut auf Senden.
mail-setup-choose-account-action = Konto wählen
mail-setup-loading = Ihre E-Mail-Konten werden geladen…
mail-setup-unknown = Der E-Mail-Dienst konnte diese Nachricht nicht senden. Es wurde nichts gesendet.
mail-setup-unknown-detail = Versuchen Sie es erneut. Wenn das Problem bleibt, prüfen Sie die Kontoeinrichtung.
mail-apply = Anwenden
mail-archive-denied = Deine Sitzung ist abgelaufen. Melde dich erneut an, um Mail zu archivieren.
mail-archive-done = Archiviert. { $count } Unterhaltungen verschoben.
mail-archive-error = Das Archivieren konnte nicht abgeschlossen werden. Deine Nachrichten sind unverändert.
mail-archive-none-selected = Wähle zuerst eine Unterhaltung.
mail-archive-nothing = Nichts archiviert: die Auswahl ist nicht mehr in diesem Postfach.
mail-archive-offline = Du bist offline. Nichts wurde archiviert.
mail-archive-partial = { $done } von { $total } archiviert; { $failed } waren nicht mehr verfügbar.
mail-archive-selection = Auswahl archivieren
mail-archive-single = Nachricht archivieren
mail-archive-thread = Unterhaltung archivieren
mail-archive-undo = Rückgängig
mail-archive-undo-progress = Wird wiederhergestellt…
mail-archive-undone = { $count } Nachrichten in ihre Ordner zurückgelegt.
mail-categories = Kategorien
mail-categories-empty = Noch keine Kategorien. Erstelle eine, um Mail zu gruppieren, ohne sie zu verschieben.
mail-categorize = Kategorisieren…
mail-categorize-apply = Anwenden
mail-categorize-done = Kategorien aktualisiert.
mail-categorize-none = Nichts geändert.
mail-categorize-remove = Entfernen
mail-categorize-title = Kategorien anwenden oder entfernen
mail-category-active = Kategoriefilter: { $names }
mail-category-clear = Filter löschen
mail-category-create = Neue Kategorie
mail-category-empty-title = Keine Nachricht trägt diese Kategorie
mail-category-empty-desc = Wende die Kategorie auf eine Nachricht an oder wähle eine andere in der Navigation.
mail-chat-access-denied = Du hast keinen Zugriff mehr auf diese Unterhaltung.
mail-chat-ask = Chat fragen
mail-chat-checking = Zugriff wird geprüft…
mail-chat-context-prefix = Kontext: Mail { $label }
mail-chat-default-question = Formuliere eine höfliche Antwort auf diese Nachricht.
mail-chat-folder = Ordner
mail-chat-from-line = Von { $sender } · { $count } Nachrichten in dieser Unterhaltung
mail-chat-includes = Was hinzugefügt wird
mail-chat-insert = Zum Antwortentwurf hinzufügen
mail-chat-inserted = Zum Antwortentwurf hinzugefügt. Prüfe und sende, wenn du bereit bist.
mail-chat-messages = Nachrichten in der Unterhaltung: { $count }
mail-chat-opening = Unterhaltung wird geöffnet…
mail-chat-question = Deine Frage
mail-chat-question-prefix = Frage: { $question }
mail-chat-question-required = Schreibe zuerst eine Frage.
mail-chat-reference = Nachricht: { $subject }
mail-chat-remove-context = Kontext entfernen
mail-chat-review = Prüfe den Kontext und füge ihn dann dem Chat-Entwurf hinzu.
mail-chat-review-empty = Erstelle zuerst eine Antwort in Chat und prüfe sie dann hier.
mail-chat-review-ready = Eine Antwort ist bereit. Prüfe sie, bevor du sie dem Entwurf hinzufügst.
mail-chat-review-stale = Der Entwurf hat sich während der Vorbereitung geändert. Prüfe den Vorschlag erneut.
mail-chat-sender = Von: { $sender }
mail-chat-type-mail = Mail
mail-chat-unavailable = Der Chat ist gerade nicht verfügbar. Öffne Chat und versuche es erneut.
mail-clear-selection = Auswahl aufheben
mail-collapse-all = Alle einklappen
mail-conversation-timeline = Verlauf der Unterhaltung
mail-count-messages = { $count } Unterhaltungen
mail-count-one = 1 Unterhaltung
mail-density-comfortable = Komfortabel
mail-density-compact = Kompakt
mail-density-toggle = Kompakte Ansicht
mail-draft-reply-chat = Antwort auf diese Nachricht entwerfen
mail-reply-target-required = Wählen Sie eine Nachricht zum Antworten.
mail-empty-setup-action = Postfach hinzufügen
mail-empty-setup-desc = Mail braucht ein Postfach zum Lesen. Füge deine Adresse und die Servernamen des Anbieters hinzu; die Verbindung wird vor dem Speichern geprüft.
mail-empty-setup-title = Verbinde dein erstes Postfach
mail-expand-all = Alle ausklappen
mail-filter-attachment = Mit Anhang
mail-filter-date = Seit
mail-filter-from = Von
mail-filter-unread = Ungelesen
mail-folder-actions = Ordneraktionen
mail-folder-created = Ordner in diesem Postfach erstellt.
mail-folder-local-only = Ordner sind lokal zu diesem Postfach; der Anbieter wird nicht geändert.
mail-folder-name = Ordnername
mail-folder-name-required = Gib einen Ordnernamen ein.
mail-folder-new = Neuer Ordner
mail-folder-pin = Ordner anheften
mail-folder-remove = Ordner entfernen
mail-folder-remove-confirm = „{ $name }“ entfernen? Die Nachrichten kommen in den Papierkorb.
mail-folder-removed = Ordner entfernt; die Nachrichten liegen im Papierkorb.
mail-folder-rename = Ordner umbenennen
mail-folder-renamed = Ordner in diesem Postfach umbenannt.
mail-folder-unpin = Ordner lösen
mail-folder-unread-count = { $count } ungelesen
mail-folders-aria = Postfächer
mail-folders-title = Deine Ordner
mail-list-empty-search-desc = Lösche einen Filter oder versuche einen anderen Absender, ein anderes Datum oder einen Anhang.
mail-list-empty-search-title = Keine Nachricht passt
mail-move-done = { $count } Unterhaltungen nach { $folder } verschoben.
mail-move-no-match = Kein Ordner passt.
mail-move-none = Nichts wurde verschoben.
mail-move-one-account = Wähle Nachrichten aus jeweils einem Postfach.
mail-move-search = Ordner suchen
mail-move-title = In Ordner verschieben
mail-move-to = Verschieben nach…
mail-offline-desc = Zeigt die bereits geladenen Nachrichten. Senden und Ablegen brauchen eine Verbindung.
mail-online-resumed = Wieder online.
mail-rail-collapse = Postfächer einklappen
mail-rail-expand = Postfächer ausklappen
mail-rail-toggle = Postfächer ein- oder ausblenden
mail-reading-pane-hide = Lesebereich ausblenden
mail-reading-pane-show = Lesebereich anzeigen
mail-refresh = Aktualisieren
mail-shortcut-archive = Unterhaltung archivieren
mail-forwarded-message = Weitergeleitete Nachricht
mail-forward-from = Von: { $value }
mail-forward-date = Datum: { $value }
mail-forward-subject = Betreff: { $value }
mail-forward-empty = Die ursprüngliche Nachricht hat keinen Textkörper.
mail-forward-attachments = Anhänge: { $value }
mail-forward-load-failed = Die ursprüngliche Nachricht konnte nicht geladen werden und wurde nicht weitergeleitet.
mail-forward-attachments-unnamed = Anhänge: enthalten (Dateinamen nicht verfügbar)
mail-shortcut-compose = Neue Nachricht
mail-shortcut-disabled-hint = Tastenkürzel pausieren, während du in ein Feld tippst.
mail-shortcut-forward = Weiterleiten
mail-shortcut-help = Diese Übersicht zeigen
mail-shortcut-next = Nächste Unterhaltung
mail-shortcut-open-conv = Unterhaltung öffnen
mail-shortcut-previous = Vorherige Unterhaltung
mail-shortcut-reply = Antworten
mail-shortcut-reply-all = Allen antworten
mail-shortcut-search = Suchen
mail-shortcut-undo = Archivierung rückgängig
mail-shortcuts-title = Tastenkürzel
mail-thread-forward = Weiterleiten
mail-thread-more = Mehr
mail-thread-select = { $subject } auswählen
mail-undo-expired = Die Rückgängig-Zeit ist abgelaufen.
mail-tracking-prefs = Benachrichtigungseinstellungen
mail-tracking-mute = Benachrichtigungen über mögliche Öffnungen 24 Stunden stumm schalten
mail-tracking-quiet = Ruhezeiten
mail-tracking-quiet-from = von
mail-tracking-quiet-to = bis
mail-tracking-prefs-save = Benachrichtigungseinstellungen speichern
mail-tracking-prefs-saved = Benachrichtigungseinstellungen gespeichert.
mail-tracking-prefs-failed = Benachrichtigungseinstellungen wurden nicht gespeichert.
mail-count-selected = { $count } ausgewählt
mail-search-results = { $count } Ergebnisse für „{ $query }“
mail-search-load-more = Mehr laden
mail-search-loaded = { $count } geladen für „{ $query }“
mail-search-loaded-count = { $count } geladen

# #3675 — Mail compose toolbar commands (mail keeps its own namespace).
mail-command-attach = Datei anhängen
mail-command-bold = Fett
mail-command-italic = Kursiv
mail-command-underline = Unterstrichen
mail-command-bulleted-list = Aufzählungsliste
mail-command-numbered-list = Nummerierte Liste
mail-command-insert-link = Link einfügen
mail-command-insert-image = Bild einfügen
mail-command-insert-template = Vorlage einfügen
mail-command-insert-signature = Signatur einfügen
mail-placeholder-email = sie@beispiel.de
mail-refresh-unavailable = E-Mails konnten nicht aktualisiert werden. Bitte erneut versuchen.

mail-followup-review = Vor dem Erstellen prüfen
mail-followup-review-hint = Vorbereitet aus der E-Mail-Konversation „{title}“. Nichts wird erstellt, bis Sie bestätigen.
mail-followup-prefill = Zur Prüfung vorausgefüllt
mail-followup-thread = E-Mail-Konversation
mail-followup-opened = In {app} zur Prüfung geöffnet — noch nicht erstellt.
mail-followup-confirm-copy = Kopie bestätigen
mail-followup-drive-saving = Kopie wird in Drive gespeichert...
mail-followup-drive-created = Kopie in Drive gespeichert.
mail-followup-destination-task = Aufgaben — neue Aufgabe
mail-followup-destination-calendar = Kalender — neuer Termin
mail-followup-destination-meet = Meet — neuer Besprechungsraum
mail-followup-destination-drive = Drive — Kopie aus E-Mail
mail-followup-permission-task = Erstellt eine für den Arbeitsbereich und Zuständige sichtbare Aufgabe.
mail-followup-permission-calendar = Erstellt einen Termin in Ihrem Kalender; Gäste benötigen eine Einladung.
mail-followup-permission-meet = Erstellt einen Besprechungsraum in diesem Arbeitsbereich; Beitritte nutzen Ihr Konto.
mail-followup-permission-drive = Kopiert den ausgewählten Inhalt in Ihren Drive-Arbeitsbereich.
mail-followup-prefill-task = Aufgabentitel und Fälligkeitsdatum (falls angegeben) mit Gesprächsreferenz; nichts wird gespeichert bis Aufgabe erstellen.
mail-followup-prefill-calendar = Termintitel und Start-/Endzeit mit Gesprächsreferenz; nichts wird gespeichert bis Speichern.
mail-followup-prefill-meet = Besprechungstitel und Beschreibung mit Gesprächsreferenz; nichts wird erstellt bis Erstellen & Beitreten.
mail-followup-prefill-drive = Drive-Kopie mit Gesprächsreferenz und ausgewählten Anhängen; nichts wird gespeichert bis Kopie bestätigen.
mail-download-attachment = Anhang herunterladen
mail-sent-success = E-Mail gesendet
mail-sent-local-demo = Im lokalen Demo-Postfach unter Gesendet gespeichert. Es wurde keine externe Nachricht versandt.
mail-label-created = Label erstellt
mail-template-saved = Vorlage gespeichert
mail-rule-delete-confirm = Diese Regel löschen?
mail-rule-deleted = Regel gelöscht
mail-rule-delete-failed = Die Regel konnte nicht gelöscht werden. Versuchen Sie es erneut.

# #3680 work item / narrow / review strings
mail-followup-from-email = Follow-up per E-Mail
mail-followup-participants = Teilnehmende
mail-followup-participants-empty = Keine Teilnehmenden ausgewählt.
mail-rail-resize-label = Postfachleiste anpassen
mail-rail-resize-hint = Ziehen oder Pfeiltasten verwenden, um die Postfachleiste anzupassen
mail-draft-minimized-label = Entwurf minimiert: {subject}

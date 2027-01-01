# =============================================================================
# General Bots — de — Chat
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Chat
# -----------------------------------------------------------------------------
chat-title = Chatten
chat-placeholder = Geben Sie Ihre Nachricht ein...
chat-send = Senden
chat-new-conversation = Neues Gespräch
chat-history = Chat-Verlauf
chat-clear = Chat löschen
chat-export = Chat exportieren
chat-typing = { $name } tippt...
chat-online = Online
chat-offline = Offline
chat-last-seen = Zuletzt gesehen { $time }
chat-mention-title = Referenzunternehmen
chat-mention-placeholder = Nachricht... (Geben Sie zur Erwähnung @ ein)
chat-mention-search = Entitäten suchen...
chat-mention-no-results = Keine Ergebnisse gefunden
chat-mention-type-hint = Geben Sie Folgendes ein, um zu suchen

# Additional Chat translations
chat-camera = Kamera
chat-camera-title = Foto aufnehmen
chat-camera-capture = Foto aufnehmen
chat-camera-cancel = Abbrechen
chat-camera-sent = Foto gesendet.
chat-camera-denied = Die Kameraberechtigung wurde verweigert. Erlauben Sie der Desktop-App den Kamerazugriff in den Systemeinstellungen, um Fotos aufzunehmen.
chat-camera-missing = Auf diesem Gerät wurde keine Kamera gefunden.
chat-camera-error = Die Kamera konnte nicht gestartet werden.
chat-camera-unsupported = Diese Desktop-App bietet keinen Kamerazugriff.
voice-mode-title = Sprachgespräch
voice-mode-listening = Zuhören… sprechen Sie natürlich
voice-mode-thinking = Denke nach…
voice-mode-speaking = Spricht…
voice-mode-idle = Sprachgespräch
voice-mode-end = Sprachgespräch beenden
chat-message-placeholder = Nachricht...

# Chat message controls and notices
chat-copy-message = Nachricht kopieren
chat-copied = Kopiert
chat-message-copied = Nachricht kopiert
chat-copy-failed = Kopieren fehlgeschlagen
chat-listen-tts = Anhören (TTS)
chat-listen-message = Diese Nachricht anhören
chat-image-unavailable = Bild nicht verfügbar
chat-open = Öffnen
chat-expand = Erweitern
chat-collapse = Einklappen
chat-preview = Vorschau
chat-consent-affected-count = Betroffene Datensätze
chat-consent-project = Projekt
chat-consent-scope = Umfang
chat-consent-operation = Vorgang
chat-consent-intent = Absicht
chat-consent-vibe-declined = Abgelehnt — für dieses Projekt wurde kein Lauf gestartet.
chat-consent-vibe-expired = Diese Einwilligungsanfrage ist abgelaufen, daher wurde kein Lauf gestartet. Bitte erneut anfragen.
chat-consent-vibe-not-approved = Diese Anfrage konnte nicht genehmigt werden (sie ist möglicherweise abgelaufen). Kein Lauf wurde gestartet.
chat-consent-vibe-project-changed = Das ausgewählte Projekt hat sich nach der Prüfung geändert, daher wurde kein Lauf gestartet.
chat-consent-vibe-missing-intent = Der geprüften Anfrage fehlt die Absicht, daher wurde kein Lauf gestartet.
chat-consent-vibe-chat-unavailable = Chat ist nicht verfügbar, um den Lauf zu bestätigen, daher wurde kein Lauf gestartet.
chat-consent-vibe-run-checking = Lauf #{ $id } — Status wird geprüft…
chat-consent-vibe-run-queued = Lauf #{ $id } — in der Warteschlange
chat-consent-vibe-run-waiting = Lauf #{ $id } — wartet auf Einwilligung
chat-consent-vibe-run-running = Lauf #{ $id } — läuft
chat-consent-vibe-run-completed = Lauf #{ $id } — abgeschlossen
chat-consent-vibe-run-failed = Lauf #{ $id } — fehlgeschlagen
chat-consent-vibe-run-cancelled = Lauf #{ $id } — abgebrochen
chat-consent-vibe-run-unknown = Lauf #{ $id } — Status nicht verfügbar, Run Logger öffnen
chat-consent-vibe-run-stale = Lauf #{ $id } — Status nicht verfügbar, Run Logger öffnen
chat-consent-open-run-logger = Run Logger öffnen
chat-close-preview = Vorschau schließen
chat-preview-load-failed = Vorschau konnte nicht geladen werden.
chat-attachment-owner-unrecorded = Diese Datei wurde hochgeladen, bevor der Besitzer des Anhangs erfasst wurde. Sie kann daher weder angezeigt noch heruntergeladen werden. Laden Sie sie erneut hoch, um sie zu öffnen.
chat-show-more = Mehr anzeigen
chat-show-less = Weniger anzeigen
chat-tool = Werkzeug
chat-param = Parameter
chat-params = Parameter
chat-tool-result = Werkzeugergebnis
chat-retry = Erneut versuchen
chat-open-as-document = Als Dokument öffnen
chat-show-more-history = mehr anzeigen…
chat-disconnected-reconnecting = Chat getrennt. Verbindung wird wiederhergestellt...
chat-connect-retrying = Chat-Server nicht erreichbar. Erneuter Versuch...
chat-connection-lost = Verbindung verloren. Neuverbindung wird versucht...
chat-attachment-sent = Anhang gesendet: 
chat-attachments-sent = Anhänge gesendet: 
chat-message-not-delivered = Nachricht nicht zugestellt — Verbindung wird wiederhergestellt
chat-attachment-read-failed = Ein Anhang konnte nicht gelesen werden. Bitte erneut anhängen.
chat-attachment-queued = Verbindung gleich wieder da — Anhang in Warteschlange
chat-reconnecting-queued = Verbindung wird wiederhergestellt — Ihre Nachricht wird gesendet, sobald die Verbindung zurück ist.
chat-bot-private-signin = Dieser Bot ist privat — melden Sie sich an, um fortzufahren
chat-approved-plan = Genehmigter Plan: 
chat-retrying-attachment = Anhang wird erneut gesendet
chat-expanded-preview = Erweiterte Vorschau

# #2362 — chat code/artifact control labels
chat-code-show-all = Show all
chat-code-lines = lines
chat-artifact-save-drive = Save to Drive
chat-artifact-download-svg = Download SVG
chat-artifact-download-png = Download PNG
chat-artifact-open-canvas = Open in Canvas
chat-artifact-folder = Folder (optional)
chat-artifact-kind-markdown = Markdown document
chat-artifact-kind-html = HTML page
chat-artifact-kind-code = Code
chat-artifact-words = words

# #2362 — attachment action label
chat-open-in-app = Open in app
# Assistant-look chat: transcript export and answer feedback
chat-export-actions = Aktionen der Unterhaltung
chat-export-md = Unterhaltung als Markdown exportieren
chat-export-print = Drucken oder als PDF speichern
chat-export-done = Unterhaltung exportiert
chat-export-empty = Noch nichts zu exportieren
chat-export-untitled = Unterhaltung
chat-export-user = Sie
chat-export-assistant = Assistent
chat-feedback-label = Antwortbewertung
chat-feedback-good = Gute Antwort
chat-feedback-bad = Schlechte Antwort
chat-feedback-comment = Was könnte besser sein?
chat-feedback-send = Senden
chat-staged-files = Angehängte Dateien
chat-staged-close = Vorschau schließen
chat-camera-waiting = Waiting for the camera to start…
chat-camera-waiting-frames = Permission granted; waiting for video frames
chat-camera-ready = Camera ready. Take the photo or cancel.
chat-camera-started = Camera started — tap Take photo.
chat-camera-no-device = no video device
chat-camera-device = video device
chat-camera-no-frames = The camera preview did not start. Choose a photo from the system picker instead.
chat-camera-timeout = The camera did not answer. Choose a photo from the system picker instead.

# Chat engineer status strip (#2342)
chat-status-bot = Bot
chat-status-session = Sitzung
chat-status-model = Modell
chat-status-state = Status
chat-status-no-session = —
chat-status-copy-session = Sitzungs-ID kopieren
chat-status-copied = Kopiert
chat-status-idle = Leerlauf
chat-status-streaming = Streaming
chat-status-thinking = Denkt
chat-status-error = Fehler
chat-status-stopped = Gestoppt

chat-response-ready = Antwort bereit
chat-response-started = Assistent antwortet
chat-tool-result-ready = Toolergebnis verfügbar

# semantic i18n key (#2542)
chat-no-suggestions-available = Keine Vorschläge verfügbar

# #4734 — deterministic sample chat fixture suggestions (no external model)
chat-fixture-suggestion-notes = Fasse die Beispielnotizen zusammen
chat-fixture-suggestion-tool = Führe das Beispiel-Arbeitsbereichswerkzeug aus
chat-fixture-tool-description = Prüfe, ob das deterministische Beispielwerkzeug lokal ohne externes Modell antwortet.

# semantic i18n key (#2542)
chat-start-conversation = Gespräch starten

# semantic i18n key (#2542)
chat-empty-hint = Geben Sie unten eine Nachricht ein oder verwenden Sie die Spracheingabe

# semantic i18n key (#2542)
chat-no-conversations-yet = Noch keine Gespräche

# semantic i18n key (#2542)
chat-context-label = Kontext:

# semantic i18n key (#2542)
chat-select-context = Kontext auswählen...

# semantic i18n key (#2542)
chat-no-contexts-configured = Keine Kontexte konfiguriert

# semantic i18n key (#2542)
projector-title = Inhaltsanzeige

# semantic i18n key (#2542)
projector-loading-content = Inhalt wird geladen...

# semantic i18n key (#2542)
projector-slide-info = Folie 1 von 1

# semantic i18n key (#2542)
projector-code-info = code.rs

# Projector viewer control (#2542)
chat-projector-rotate = Drehen
projector-input-destination = die Inhaltsanzeige

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
chat-empty-title = Beginnen Sie das Gespräch
chat-empty-desc = Schreiben Sie unten eine Nachricht oder wählen Sie einen Vorschlag des Bots.
chat-empty-action = Erste Nachricht schreiben

chat-empty-plan = Ziel planen
chat-plan-goal-title = Ziel planen
chat-plan-goal-context = Zielplanung
chat-plan-goal-prompt = Hilf mir, ein Ziel aufzuteilen
chat-plan-goal-question = Welches Ziel sollen wir aufteilen?
chat-plan-goal-open = Im Chat planen
chat-plan-goal-unavailable = Die Zielplanung ist im Chat derzeit nicht verfügbar. Dein Entwurf wurde beibehalten.

# -----------------------------------------------------------------------------
# #2342 — chat engineer UX: slash commands, help, inspect/copy-markdown
# -----------------------------------------------------------------------------
chat-cmd-menu-title = Commands
chat-cmd-help = Show keyboard shortcuts
chat-cmd-new = Start a new conversation
chat-cmd-clear = Clear this conversation
chat-cmd-stop = Stop generating
chat-stop = Stopp
chat-cmd-failed = Command failed
chat-help = Keyboard shortcuts
chat-inspect = Inspect
chat-inspect-title = Message details
chat-inspect-sender = Sender
chat-inspect-id = Message id
chat-inspect-no-id = none
chat-inspect-length = Characters
chat-copy-markdown = Copy as Markdown
chat-copied-markdown = Copied as Markdown

# Model attribution on each bot answer
chat-model-written-by = Antwort geschrieben von

# Assistant parity in chat
assistant-parity-block-allow = Erlauben
assistant-parity-block-allowed = Erlaubt
assistant-parity-block-api-command = API-Befehl
assistant-parity-block-attachment-read = Anhang gelesen
assistant-parity-block-chars = Zeichen
assistant-parity-block-command = Befehl
assistant-parity-block-decision-failed = Entscheidung konnte nicht gespeichert werden
assistant-parity-block-denied = Abgelehnt
assistant-parity-block-deny = Ablehnen
assistant-parity-block-detail = Detail
assistant-parity-block-drive-list = Drive-Auflistung
assistant-parity-block-drive-read = Drive-Datei gelesen
assistant-parity-block-drive-search = Drive-Suche
assistant-parity-block-elapsed = Verstrichen
assistant-parity-block-error = Fehler
assistant-parity-block-file = Datei
assistant-parity-block-kb-search = Wissenssuche
assistant-parity-block-notice = Hinweis
assistant-parity-block-path = Pfad
assistant-parity-block-permission = Berechtigung angefordert
assistant-parity-block-query = Abfrage
assistant-parity-block-read = Lesen
assistant-parity-block-reason = Grund
assistant-parity-block-result = Ergebnis
assistant-parity-block-retry = Erneut versuchen
assistant-parity-block-seconds = s
assistant-parity-block-size = Größe
assistant-parity-block-status-done = Fertig
assistant-parity-block-status-failed = Fehlgeschlagen
assistant-parity-block-status-needs-you = Benötigt Ihre Eingabe
assistant-parity-block-status-running = Läuft
assistant-parity-block-step = Schritt
assistant-parity-block-thinking = Denken
assistant-parity-block-tool = Werkzeug
assistant-parity-block-tool-run = Werkzeuglauf
assistant-parity-block-total = Gesamt
assistant-parity-block-truncated = gekürzt
assistant-parity-block-type = Typ
assistant-parity-block-yes = Ja
chat-parity-attach-title = Anhangsvorschau
chat-parity-attach-unavailable = Inhalt nicht verfügbar – zum Öffnen Herunterladen verwenden.
chat-parity-attach-download-failed = Anhang konnte nicht heruntergeladen werden.
chat-parity-model-tiers = Automatisch & Stufen
chat-parity-model-accounts = Anbieterkonten
chat-parity-model-local = Lokal & kostenlos
chat-drive-parity-attaching = Anhängen...
chat-drive-parity-cancel = Abbrechen
chat-drive-parity-close = Schließen
chat-drive-parity-copy-failed = Der Link konnte nicht in die Zwischenablage kopiert werden.
chat-drive-parity-delete = Löschen
chat-drive-parity-deleted = Gelöscht
chat-drive-parity-delete-failed = Datei konnte nicht gelöscht werden.
chat-drive-parity-delete-question = Diese Datei löschen?
chat-drive-parity-delete-title = Datei löschen
chat-drive-parity-deleting = Löschen...
chat-drive-parity-download = Herunterladen
chat-drive-parity-download-failed = Datei konnte nicht heruntergeladen werden.
chat-drive-parity-downloading = Herunterladen...
chat-drive-parity-link-copied = Link in die Zwischenablage kopiert
chat-drive-parity-link-creating = Link wird erstellt...
chat-drive-parity-link-denied = Du hast keine Berechtigung, diese Datei zu teilen.
chat-drive-parity-link-failed = Der Freigabelink konnte nicht erstellt werden.
chat-drive-parity-more = Weitere Aktionen
chat-drive-parity-new-name = Neuer Name
chat-drive-parity-preview = Vorschau
chat-drive-parity-preview-failed = Vorschau konnte nicht angezeigt werden.
chat-drive-parity-previewing = Vorschau wird geöffnet...
chat-drive-parity-rename = Umbenennen
chat-drive-parity-renamed = Umbenannt
chat-drive-parity-rename-failed = Datei konnte nicht umbenannt werden.
chat-drive-parity-rename-title = Datei umbenennen
chat-drive-parity-renaming = Umbenennen...
chat-drive-parity-share-link = Freigabelink kopieren
chat-drive-parity-unavailable = Diese Aktion ist in dieser Installation nicht verfügbar.
chat-drive-parity-use-in-chat = In der Unterhaltung verwenden
chat-drive-parity-versions = Versionsverlauf
chat-drive-parity-versions-denied = Du hast keine Berechtigung, den Verlauf dieser Datei zu sehen.
chat-drive-parity-versions-empty = Keine früheren Versionen aufgezeichnet. Versionen werden gespeichert, wenn du eine Datei überschreibst.
chat-drive-parity-versions-failed = Der Versionsverlauf konnte nicht geladen werden.
chat-drive-parity-versions-loading = Versionen werden geladen...
chat-drive-parity-versions-restore = Wiederherstellen
chat-drive-parity-versions-restore-denied = Du hast keine Berechtigung, diese Version wiederherzustellen.
chat-drive-parity-versions-restore-failed = Diese Version konnte nicht wiederhergestellt werden.
chat-drive-parity-versions-restored = Version wiederhergestellt
chat-drive-upload = Hochladen
chat-drive-upload-done = { $count } Datei(en) in Drive hochgeladen.
chat-drive-upload-error-forbidden = Sie dürfen in diesen Ordner nicht schreiben. Bitten Sie den Eigentümer um Bearbeitungszugriff.
chat-drive-upload-error-network = Der Server war nicht erreichbar. Prüfen Sie die Verbindung und versuchen Sie es erneut.
chat-drive-upload-error-read = Dieser Computer konnte die Datei nicht lesen.
chat-drive-upload-error-rejected = Der Server hat die Datei abgelehnt: { $detail }
chat-drive-upload-error-server = Der Server konnte die Datei nicht speichern. Versuchen Sie es gleich noch einmal.
chat-drive-upload-error-too-large = Der Server hat die Datei abgelehnt: Sie ist größer als die Upload-Grenze von Drive.
chat-drive-upload-error-unauthorized = Ihre Sitzung ist abgelaufen. Melden Sie sich erneut an, um Dateien hochzuladen.
chat-drive-upload-failed = { $count } Datei(en) konnten nicht hochgeladen werden:
chat-drive-upload-partial = { $done } von { $total } hochgeladen. Nicht hochgeladen:
chat-drive-upload-progress = Hochladen von { $done } von { $total }: { $name }
chat-drive-upload-rejected = { $name } ist { $size } groß; das Limit von Drive ist { $max } MB pro Datei.
chat-parity-agent-does = Der Agent erledigt es
chat-parity-back = Zurück
chat-parity-checked-now = Gerade geprüft
chat-parity-close = Schließen
chat-parity-coming-soon = Demnächst verfügbar
chat-parity-cost-contract = Gemäß Ihrem Vertrag
chat-parity-cost-free = Kostenlos
chat-parity-cost-free-limit = Kostenlos, mit Nutzungsgrenzen
chat-parity-cost-sub = Ihr Abonnement
chat-parity-cuda-no = Keine geeignete GPU erkannt
chat-parity-cuda-yes = Grafikkarte erkannt
chat-parity-depends-agent = Hängt vom Agenten ab
chat-parity-driver = Treiber
chat-parity-engine = Verwendetes Modell
chat-parity-feature-docs = Dokumente
chat-parity-feature-ocr = Text in Bildern
chat-parity-feature-photos = Fotos und Diagramme
chat-parity-feature-web = Websuche
chat-parity-features = Aktive Funktionen
chat-parity-gains = Ihre Vorteile
chat-parity-go-agent = Zum Anbieter des Agenten
chat-parity-go-ext = Zu einem externen Anbieter
chat-parity-go-net = Bleibt im Netzwerk Ihrer Organisation
chat-parity-go-server = Zum von Ihnen eingestellten Server
chat-parity-guide = Sie wissen nicht, welches Sie wählen sollen?
chat-parity-guide-sub = Beantworten Sie zwei Fragen.
chat-parity-in-use = In Verwendung
chat-parity-load-failed = Diese Informationen konnten nicht geladen werden.
chat-parity-loading = Lädt...
chat-parity-machine = Dieser Computer
chat-parity-machine-ok = Dieser Computer hat: %d, %v GB
chat-parity-machine-slow = Dieser Computer hat keine geeignete Grafikkarte: es wäre langsam
chat-parity-need-acp = Installieren Sie den Agenten und melden Sie sich an
chat-parity-need-free = Nichts
chat-parity-need-local = Eine Grafikkarte mit 6 GB oder mehr und ein 4–6 GB Download
chat-parity-need-own = Die Serveradresse und ein Schlüssel
chat-parity-no-read = Liest nicht
chat-parity-no-work = Funktioniert nicht
chat-parity-none-found = Keine gefunden
chat-parity-not-yet = Noch nicht
chat-parity-only-net = Nur mit einem Server in Ihrem Netzwerk
chat-parity-optional = Optional, Sie aktivieren es
chat-parity-pick = Wählen Sie eine Option
chat-parity-priv-ext = Ihre Gespräche werden an einen externen Host gesendet (%h).
chat-parity-priv-local = Ihre Gespräche bleiben auf diesem Computer.
chat-parity-priv-net = Ihre Gespräche werden an den Server Ihrer Organisation gesendet (%h).
chat-parity-privacy = Datenschutz
chat-parity-q1 = Darf das, was Sie schreiben, diesen Computer verlassen?
chat-parity-q1-help = Denken Sie an vertrauliche oder persönliche Informationen.
chat-parity-q1-no = Nein, muss hier bleiben
chat-parity-q1-no-desc = Nur lokale Verarbeitung ist akzeptabel.
chat-parity-q1-yes = Ja, darf verlassen
chat-parity-q1-yes-desc = Ein externer Dienst darf es verarbeiten.
chat-parity-q2-no = Nein, oder ich weiß es nicht
chat-parity-q2-no-desc = Kein Firmenserver oder Schlüssel vorhanden.
chat-parity-q2-open = Bietet Ihre Organisation einen KI-Server oder Schlüssel an?
chat-parity-q2-open-help = Im Zweifel fragen Sie die IT.
chat-parity-q2-secret = Erlaubt Ihre Organisation externe KI?
chat-parity-q2-secret-help = Manche Richtlinien verbieten externe Dienste.
chat-parity-q2-secret-no-desc = Externe KI ist nicht erlaubt.
chat-parity-q2-secret-yes-desc = Externe KI ist erlaubt.
chat-parity-q2-yes = Ja
chat-parity-q2-yes-desc = Ein Firmenserver oder Schlüssel ist vorhanden.
chat-parity-reads = Liest
chat-parity-ready = Bereit
chat-parity-rec-free = Beginnen Sie mit dem kostenlosen Modell: keine Einrichtung. Für Vertrauliches bevorzugen Sie diesen Computer.
chat-parity-rec-local = Verwenden Sie diesen Computer: nichts verlässt ihn und die Grafikkarte ist geeignet.
chat-parity-rec-local-slow = Dieser Computer hat keine geeignete Grafikkarte für ein lokales Modell. Nutzen Sie den Firmenserver im internen Netzwerk.
chat-parity-rec-local-tight = Ein lokales Modell funktioniert, kann mit dieser Grafikkarte aber langsam sein.
chat-parity-rec-own = Verwenden Sie den Server oder Schlüssel Ihrer Organisation: Vertrag bestimmt Kosten und Grenzen.
chat-parity-rec-own-net = Nutzen Sie den Server Ihrer Organisation im Netzwerk, um Daten privat zu halten.
chat-parity-restart = Neu beginnen
chat-parity-retry = Erneut versuchen
chat-parity-row-cost = Kosten
chat-parity-row-docs = Dokumente
chat-parity-row-needs = Sie benötigen
chat-parity-row-ocr = Text in Bildern
chat-parity-row-offline = Ohne Internet
chat-parity-row-photos = Fotos und Diagramme
chat-parity-row-privacy = Ihre Texte
chat-parity-row-web = Websuche
chat-parity-rule = Regel
chat-parity-show-me = Sehen, wie man es aktiviert
chat-parity-stay-here = Bleibt auf diesem Computer
chat-parity-step = Frage %n von 2
chat-parity-sub-acp = Ihr Agenten-Abonnement
chat-parity-sub-free = Einsatzbereit
chat-parity-sub-local = Privat und offline
chat-parity-sub-own = Ihrer Organisation
chat-parity-suggested = Empfohlen
chat-parity-system-memory = Arbeitsspeicher
chat-parity-verdict-bad-gpu = Keine geeignete Grafikkarte
chat-parity-verdict-bad-gpu-long = Es wurde keine NVIDIA-Grafikkarte mit CUDA gefunden. Lokale Modelle würden auf dem Prozessor laufen, viel langsamer: eine Antwort kann Minuten dauern. Um Ihre Texte im Netzwerk zu behalten, bevorzugen Sie den Server Ihrer Organisation.
chat-parity-verdict-capacity = Diese Karte führt Modelle aus, die bis zu %v Videospeicher benötigen.
chat-parity-verdict-good = Komfortabel
chat-parity-verdict-low-vram = Karte mit zu wenig Speicher (%v)
chat-parity-verdict-low-vram-long = Die Karte hat %v Videospeicher; das kleinste lokale Modell benötigt %m.
chat-parity-verdict-mid = Knapp, aber nutzbar
chat-parity-verdict-none = Dieser Computer konnte nicht geprüft werden
chat-parity-video-memory = Videospeicher
chat-parity-where = Wählen Sie das Modell
chat-parity-where-acp = Agent (ACP)
chat-parity-where-free = Kostenloses Modell
chat-parity-where-local = Auf diesem Computer
chat-parity-where-own = Eigener Server oder Schlüssel
chat-parity-where-sub = Vergleichen Sie die vier Möglichkeiten, den Assistenten zu nutzen. Klicken Sie auf eine, um Details zu sehen und sie zu aktivieren.
chat-parity-works = Funktioniert
chat-parity-workshop = Assistenten-Werkstatt
chat-parity-workshop-lead = Stellen Sie ein, wo und wie Ihr Assistent denkt.
chat-parity-workshop-title = Assistenten-Werkstatt
chat-parity-graphics-card = Grafikkarte

# --- #2921 missing keys added to every locale catalogue ---
chat-confirm-title = Aktion bestätigen
chat-confirm-unavailable = Bestätigung nicht verfügbar
chat-copy = Kopieren
chat-delete = Löschen
chat-delete-message-confirm = Diese Nachricht aus dem Gespräch löschen?
chat-delete-title = Nachricht löschen
chat-edit = Bearbeiten
chat-edit-answer = Nachricht bearbeiten
chat-edit-cancel = Abbrechen
chat-edit-save = Speichern
chat-edit-saved = Antwort aktualisiert
chat-edit-undo = Rückgängig
chat-edit-unavailable = Bearbeiten ist hier nicht verfügbar
chat-message-actions = Nachrichtenaktionen
chat-regenerate = Neu generieren
chat-regenerate-no-source = Keine vorherige Benutzernachricht zum Neugenerieren
chat-regenerate-unavailable = Diese Runde kann nicht neu generiert werden
chat-voice-capture-silent = Kein Audio erfasst
chat-voice-duplex-audio = Audio
chat-voice-duplex-closed = Sprachsitzung beendet
chat-voice-duplex-connect = Sprachverbindung herstellen
chat-voice-duplex-connected = Sprache verbunden
chat-voice-duplex-disabled = Sprache deaktiviert
chat-voice-duplex-error = Sprachfehler
chat-voice-duplex-fallback = Rückfall auf Text
chat-voice-duplex-live = Live-Sprache
chat-voice-duplex-lost = Verbindung verloren
chat-voice-duplex-timeout = Zeitüberschreitung der Sprachsitzung
chat-voice-duplex-unavailable = Sprache nicht verfügbar
chat-voice-mic-failed = Mikrofon nicht verfügbar
chat-web-title = Websuche
voice-mode-connecting = Verbindung...
voice-mode-fallback-idle = Leerlauf
voice-mode-fallback-listening = Hören
voice-mode-fallback-speaking = Sprechen
voice-mode-fallback-thinking = Denken
voice-mode-live-listening = Hören
voice-mode-live-ready = Bereit
voice-mode-live-speaking = Sprechen

# gbgov assistant parity: busy-send and actionable engine refusals (#2563)
chat-busy-send-head = Die Antwort wird noch geschrieben
chat-busy-send-text = Warte, bis die Antwort fertig ist, oder stoppe sie und sende deine Nachricht jetzt.
chat-busy-send-wait = Weiter warten
chat-busy-send-stop = Stoppen und senden
chat-engine-error-not-linked = Dein %label-Konto ist nicht verbunden. Wähle ein anderes Modell oder verbinde das Konto in den Einstellungen.
chat-engine-error-switch-off = Für %label muss der Agent-Schalter in diesem Gespräch aktiviert sein.
chat-engine-error-unavailable = Abonnement-Agenten sind auf diesem Computer nicht verfügbar. Wähle ein anderes Modell.
chat-engine-error-model-unavailable = Das Modell %model ist auf %label nicht verfügbar. Wähle ein anderes Modell.
chat-engine-error-workspace-failed = Die virtuelle Maschine des Agenten konnte nicht gestartet werden. Prüfe ihren Status und versuche es erneut.
chat-engine-error-account-model-off = Das Modell %model ist für %label nicht aktiviert. Wähle ein anderes Modell.
chat-engine-error-free-unavailable = Das kostenlose Modell ist derzeit nicht verfügbar. Versuche es später erneut oder wähle ein anderes Modell.
chat-engine-error-limit-reached = Du hast das Nutzungslimit deines Tarifs bei %label erreicht. %when Wähle ein anderes Modell.
chat-engine-error-unsafe-version = Diese Version von %label (%version) wurde blockiert, weil sie vor dem Handeln nicht um Erlaubnis gefragt hat. Wähle ein anderes Modell.
chat-engine-error-choose-model = Anderes Modell wählen
chat-engine-error-back-at = Kommt %when zurück.

# #3007 — region name for the chat composer
chat-message-composer = Nachrichtenfeld

# -----------------------------------------------------------------------------
# Connect a provider from the conversation (#3289)
# -----------------------------------------------------------------------------
chat-connect-title = Eine Integration verbinden
chat-connect-title-name = { $name } verbinden
chat-connect-loading = Felder des Anbieters werden geladen…
chat-connect-unsupported = Dieser Anbieter kann noch nicht im Chat verbunden werden. Öffnen Sie die App Integrationen für die Einrichtung.
chat-connect-no-workspace = Es gibt noch keinen Arbeitsbereich mit einem aktiven Bot, daher kann die Anmeldeinformation nirgendwo gespeichert werden.
chat-connect-unavailable = Der Integrationskatalog hat nicht geantwortet. Öffnen Sie die App Integrationen, um fortzufahren.
chat-connect-invalid = Die Werte wurden abgelehnt. Prüfen Sie die Felder und versuchen Sie es erneut.
chat-connect-expired = Ihre Sitzung ist abgelaufen. Melden Sie sich erneut an und versuchen Sie es noch einmal.
chat-connect-forbidden = Dieser Arbeitsbereich erlaubt es Ihnen nicht, diesen Anbieter zu verbinden.
chat-connect-exists = Dieser Anbieter ist bereits verbunden.
chat-connect-vault = Der Zugangsdaten-Tresor ist nicht verfügbar. Es wurde nichts gespeichert; versuchen Sie es gleich noch einmal.
chat-connect-missing = Bitte ausfüllen: { $list }
chat-connect-storing = Anmeldeinformation wird gespeichert…
chat-connect-display-name = Verbindung { $name }
chat-connect-failed = Die Verbindung konnte nicht hergestellt werden. Versuchen Sie es erneut.
chat-connect-submit = Sicher verbinden
chat-connect-submit-done = Verbunden
chat-connect-done = Verbunden. Verbindung { $id } ist bereit.
chat-connect-done-plain = Verbunden und bereit.
chat-connect-oauth = Dieser Anbieter verbindet sich über seinen eigenen Zustimmungsbildschirm; hier wird kein Schlüssel eingegeben.
chat-connect-authorize = { $name } autorisieren
chat-connect-cancel = Abbrechen
chat-connect-cancelled = Einrichtung der Verbindung abgebrochen. Es wurde nichts gespeichert.
chat-connect-forbidden-role = Ihre Rolle ({ $role }) darf in diesem Arbeitsbereich keine Integrationen verbinden. Bitten Sie einen Administrator.
chat-connect-verifying = Verbindung wird überprüft…
chat-connect-verified = Verbindung erstellt. Letzter Teststatus: { $status }.
chat-connect-verify-failed = Überprüfung fehlgeschlagen ({ $status }). Es wurde nichts behalten; versuchen Sie es erneut.
chat-connect-verify-unavailable = Verbindung erstellt, aber die Überprüfung konnte nicht ausgeführt werden. Fahren Sie im Chat fort.
chat-connect-unverified = nicht überprüft
chat-connect-continue = Die Verbindung { $name } ist bereit (Überprüfung: { $status }). Setzen Sie meine ursprüngliche Anfrage fort: { $request }
chat-connect-continue-plain = Die Verbindung { $name } ist bereit (Überprüfung: { $status }). Fahren Sie mit dem nächsten Schritt fort.
chat-connected-status = verbunden

# #3228 — conversational AutoTask draft consent card (chat-goals.js).
chat-autotask-draft-title = AutoTask-Entwurf
chat-autotask-draft-goal = Gebunden an
chat-autotask-draft-program = Programmquelle
chat-autotask-draft-actions = Entwurfsaktionen
chat-autotask-draft-approve = Genehmigen
chat-autotask-draft-edit = Bearbeiten
chat-autotask-draft-discard = Verwerfen
chat-autotask-draft-save = Entwurf aktualisieren
chat-autotask-draft-cancel-edit = Bearbeitung abbrechen
chat-autotask-draft-editor-hint = Bearbeiten Sie das Programm; Speichern erstellt einen neuen Entwurf.
chat-autotask-draft-edit-hint = Neuer Entwurf. Erneut genehmigen, um ihn zu binden.
chat-autotask-draft-approved = Programm genehmigt und gebunden. Der erste Checkpoint ist geplant.
chat-autotask-draft-saved = Programm genehmigt und gespeichert.
chat-autotask-draft-discarded = Entwurf verworfen. Es wurde nichts gespeichert.
chat-autotask-draft-expired = Dieser Entwurf ist abgelaufen. Fordern Sie vor der Genehmigung einen neuen Entwurf an.
chat-autotask-draft-bound = Dieses Schlüsselergebnis hat bereits einen laufenden AutoTask.
chat-autotask-draft-refused = Das Programm wurde abgelehnt: es lässt sich nicht interpretieren.
chat-autotask-draft-forbidden = Sie dürfen kein Programm an dieses Schlüsselergebnis binden.
chat-autotask-draft-repo-required = Dieser Bot hat kein Repository, daher kann das Programm nicht gespeichert werden.
chat-autotask-draft-failed = Die Genehmigung konnte nicht gesendet werden. Versuchen Sie es erneut.
chat-autotask-draft-open-runs = Register „Ausführungen“ öffnen
chat-drive-parity-share-link-title = Freigabelink
chat-drive-parity-copy-link = Link kopieren

# -----------------------------------------------------------------------------
# OAuth return banner (#3289): provider connection outcome
# -----------------------------------------------------------------------------
chat-oauth-connected = Anbieter erfolgreich verbunden.
chat-oauth-not-completed = Die Verbindung zum Anbieter wurde nicht abgeschlossen.
chat-oauth-retry = Erneut versuchen

# #3465 — aktive Auswahl an den Chat übergeben, ohne zu senden oder den Entwurf zu verlieren
selection-context-label = { $app } · { $type } · { $title }
selection-context-remove = Kontext entfernen
selection-context-announce = Kontext hinzugefügt: { $title }. Dein Entwurf bleibt erhalten.
selection-context-cleared = Kontext entfernt.
selection-prefill-line = [Kontext: { $app } · { $type } · { $title } · #{ $id }]
selection-type-text = Text
selection-type-item = Element

# #3490 — ask about a message without losing the draft
chat-ask-about = Dazu fragen
chat-ask-about-context = Über {author}: „{excerpt}“
chat-ask-about-unavailable = Diese Nachricht ist nicht mehr verfügbar.
chat-ask-about-audience = Zielgruppe: {audience}
chat-ask-about-jump = Zur Nachricht springen
chat-ask-about-remove = Zitat entfernen
chat-ask-about-insert = Frage einfügen
chat-ask-about-removed = Zitat entfernt.
chat-ask-about-added = Zitat hinzugefügt. Ihr Entwurf bleibt erhalten.
chat-ask-about-reply = Antwortzitat hinzugefügt. Ihr Entwurf bleibt erhalten.
chat-ask-about-question = Was bedeutet diese Nachricht?

chat-ask-about-notes-included = Speaker notes included
chat-ask-about-notes-remove = Remove speaker notes
chat-ask-about-notes-remove-short = Remove
chat-ask-about-notes-removed = Speaker notes removed.
chat-ask-about-notes-added = Speaker notes added to the draft. Nothing is sent.
chat-reply = Antworten
chat-you = Sie
chat-assistant = Assistent
chat-this-conversation = Diese Unterhaltung
chat-message = Nachricht
chat-ask-about-notes-label = Speaker notes (private draft):
chat-controls-web-hint = Web/Suche für aktuelle Informationen verwenden

# #3707 — Chat-Antwortoptionen
chat-controls-options = Optionen
chat-controls-summary-web = Web
chat-controls-summary-agent = Agent
chat-controls-summary-live = Live
chat-controls-summary-fast = Schnell
chat-controls-model-section = Modell und Ziel
chat-controls-model-change = Modell wechseln
chat-controls-model-unknown = Modell nicht geladen
chat-controls-response-section = Antwortoptionen
chat-controls-web-label = Websuche
chat-controls-agent-label = Agent (VM)
chat-controls-agent-hint = Ausführung im Workspace/VM erlauben
chat-controls-live-label = Live-Erzeugung
chat-controls-live-hint = In Apps (Dokumente/Canvas) über UI-Hinweise erzeugen
chat-controls-media-label = Medientyp
chat-controls-media-hint = Gewünschte Ausgabe/Artefakt
chat-controls-usage-section = Nutzung und Tempo
chat-controls-tools-section = Weitere Werkzeuge

# Chat header / app chrome (#3987)
chat-conversation-untitled = Unterhaltung ohne Titel
chat-conversation-active = Aktives Gespräch: { $title }
chat-conversation-clear = Kontext löschen
chat-conversation-cleared = Gesprächskontext gelöscht
chat-conversation-copy-link = Link kopieren
chat-conversation-delete = Löschen
chat-conversation-delete-confirm = Dieses Gespräch löschen?
chat-conversation-delete-failed = Gespräch konnte nicht gelöscht werden
chat-conversation-delete-title = Gespräch löschen
chat-conversation-delete-unavailable = Bestätigungsdialog nicht verfügbar
chat-conversation-deleted = Gespräch gelöscht
chat-conversation-export-json = Transkript exportieren (.json)
chat-conversation-export-md = Transkript exportieren (.md)
chat-conversation-exported = Gespräch exportiert
chat-conversation-link-copied = Gesprächslink kopiert
chat-conversation-link-copy-failed = Link konnte nicht kopiert werden
chat-conversation-menu = Gesprächsmenü
chat-conversation-rename = Umbenennen
chat-conversation-rename-failed = Gespräch konnte nicht umbenannt werden
chat-conversation-renamed = Gespräch umbenannt
chat-conversation-title = Gesprächstitel
chat-parity-where-browser = Browser-Erweiterung · Kostenlose KI
chat-parity-sub-browser = Verknüpfte Browser-Erweiterung
chat-parity-browser-title = Browser-Erweiterung · Kostenlose KI
chat-parity-browser-desc = Die Browser-Erweiterung verbindet Ihre kostenlosen Anbieter; Zugangsdaten bleiben im Browser und Eingaben gehen nur an den gewählten Anbieter.
chat-parity-browser-connected = Browser-Erweiterung verbunden.
chat-parity-browser-unpaired = Die Browser-Erweiterung ist für dieses Konto nicht verbunden.
chat-parity-browser-connect = Einstellungen → KI-Konten öffnen
chat-parity-browser-no-models = Die Browser-Erweiterung hat keinen aktivierten Anbieter oder kein Modell gemeldet.
chat-parity-browser-use = Im Chat verwenden
chat-parity-browser-used = Der Chat verwendet jetzt das Erweiterungsmodell {model}.
chat-parity-browser-error = Browser-Erweiterung konnte nicht geprüft werden: {error}
chat-parity-browser-auto = Automatisch (Erweiterung wählt)
chat-parity-need-browser = Die verknüpfte General-Bots-Browser-Erweiterung mit einem aktivierten Anbieter
chat-parity-go-browser = Geht an den in der Browser-Erweiterung aktivierten Anbieter

# #4302 — deterministic Tasks deadline chat turns.
tasks-chat-no-date = No deadline
tasks-chat-read-only = Read-only: 0 sends, 0 writes, 0 AutoTask executions.
tasks-chat-status-title = Overdue tasks ({count}) — {scope}
tasks-chat-status-empty = No matching tasks.
tasks-chat-open-task = Open task
tasks-chat-has-more = More tasks exist; narrow the scope to see the rest.
tasks-chat-ambiguous-project = More than one project matches ({names}). Which project should I use? No change was made.
tasks-chat-scope-required = Select a task, project or owner before listing deadlines. I will not default to the whole branch. No change was made.
tasks-chat-scope-mine = my tasks
tasks-chat-scope-project = project tasks
tasks-chat-ambiguous-task = Several tasks match that title ({count}). Select or name the task by ID; nothing was changed.
tasks-chat-select-task = Select a task first (or include its task ID). No follow-up policy or transfer was created.
tasks-chat-preview-title = Follow-up preview — no message sent yet
tasks-chat-preview-owner = Affected owner: {owner}
tasks-chat-unassigned = unassigned
tasks-chat-preview-mode = Mode: {mode} (no transfer)
tasks-chat-preview-timezone = Time zone: {timezone}
tasks-chat-preview-grace = Grace period: {minutes} minutes
tasks-chat-preview-escalation = Escalation path: {path}
tasks-chat-preview-no-escalation = owner, then lead review
tasks-chat-preview-stop = Stop date: {stop}
tasks-chat-preview-no-expiry = until paused or cancelled
tasks-chat-preview-stats = Preview writes: {writes}; sends: {sends}
tasks-chat-preview-actions = Reply "aprovar" to approve this preview, "cancelar" to discard it, or "pausar" to pause later. Approval schedules at most one follow-up for this preview.
tasks-chat-redistribute-title = Redistribution preview — nothing transferred
tasks-chat-redistribute-questions = Unresolved conditions: which task/scope, the backup candidate, and whether a transfer is allowed. Default rule: follow up the current owner first; no automatic transfer without explicit approval.
tasks-chat-redistribute-rule = Proposed rule: trigger {trigger}; grace {grace} business day(s); transfer mode {mode}.
tasks-chat-redistribute-result = Proposed owner: {owner}; eligible backups: {count}; requires approval: {approval}; capacity before → after: {before} → {after}; writes: {writes}; transfers: {transfers}
tasks-chat-none = none
tasks-chat-yes = yes
tasks-chat-no = no
tasks-chat-paused = Follow-up paused. Pending sends are suppressed and the pause is visible in Tasks. No transfer was executed.
tasks-chat-no-preview = No follow-up preview is waiting for approval. No change was made.
tasks-chat-already-approved = This preview is already approved with the same request ID; no duplicate follow-up was scheduled.
tasks-chat-approved = Follow-up policy approved (status: {status}, mode: {mode}). Only this one follow-up rule is bound to request {request}. Confirmed by the service; no transfer was executed.
tasks-chat-cancelled-preview = Preview cancelled. No policy was approved, no message was sent and no transfer was made.
tasks-chat-not-handled = I can list overdue/due-soon tasks read-only, preview a follow-up, or preview redistribution. No change was made.
tasks-chat-failed = The task service did not confirm the operation ({detail}). No success is claimed and nothing was changed.
tasks-chat-working = Checking Tasks…

# #3680 work item / narrow / review strings
chat-conversation-search-label = Unterhaltungen durchsuchen
chat-conversation-search-placeholder = Unterhaltungen durchsuchen…
chat-conversation-search-loading = Unterhaltungen werden durchsucht…
chat-conversation-search-empty = Keine Unterhaltung passt zu „{query}“
chat-conversation-search-failed = Unterhaltungssuche fehlgeschlagen
chat-conversation-search-open = Unterhaltung öffnen: {title}

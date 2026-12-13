# Assistant shell — chrome, chat, consent, Drive and Sources (#3293)
#
# German. The shell rewrites `.` to `-` before reading the catalogue
# (modules/01_state.js, A.t), so these ids are the dashed form of the
# `assistant.x` / `settings.x` keys the modules call.

# ─── Sidebar, chat header, composer

assistant-new-chat = Neuer Chat
assistant-search = Suchen…
assistant-drive = Drive
assistant-settings = Einstellungen
assistant-placeholder = Wie kann ich Ihnen helfen?
assistant-good-morning = Guten Morgen
assistant-good-afternoon = Guten Tag
assistant-good-evening = Guten Abend
assistant-today = Heute
assistant-yesterday = Gestern
assistant-earlier = Früher
assistant-untitled = Ohne Titel
assistant-user = Benutzer
assistant-copy = Kopieren
assistant-copied = Kopiert
assistant-wrap = Umbruch
assistant-code-lang = Code
assistant-text-lang = Text
assistant-nowrap = Kein Umbruch
assistant-rename = Umbenennen
assistant-delete = Löschen
assistant-delete-confirm = Diese Unterhaltung löschen?
assistant-connected = Verbunden
assistant-connecting = Verbindung wird hergestellt…
assistant-disconnected = Getrennt
assistant-on-this-computer = auf diesem Computer
assistant-on-your-network = in Ihrem Netzwerk
assistant-external = extern
assistant-send = Senden
assistant-stop = Generierung stoppen
assistant-attach = Datei anhängen
assistant-sign-out = Abmelden
assistant-drive-error = Drive konnte nicht geladen werden.
assistant-reasoning = Denkprozess
assistant-thinking = Denkt nach…
assistant-thought-for = Nachgedacht für
assistant-reconnecting = Verbindung wird wiederhergestellt…
assistant-reconnected = Verbindung wiederhergestellt
assistant-scroll-bottom = Zum Ende springen
assistant-sources = Quellen
assistant-details = Details
assistant-tool-unavailable = Werkzeug in dieser Edition nicht verfügbar
assistant-save-send = Speichern & senden
assistant-wait-response = Warten Sie, bis die Antwort fertig ist
assistant-cancel = Abbrechen
assistant-confirm-continue = Weiter
assistant-export = Exportieren
assistant-export-md = Als Markdown exportieren
assistant-export-error = Die Unterhaltung konnte nicht exportiert werden
assistant-print = Drucken / PDF

# ─── Errors

assistant-error-generic = Ein Fehler ist aufgetreten. Bitte versuchen Sie es erneut.
assistant-error-model-unreachable = Das Sprachmodell ist nicht erreichbar.
assistant-error-model-auth = Die Zugangsdaten des Modells wurden abgelehnt.
assistant-error-model-rate-limited = Das Modell drosselt die Anfragen. Warten Sie einen Moment.
assistant-error-model-error = Das Modell hat einen Fehler zurückgegeben.
assistant-error-timeout = Zeitüberschreitung der Anfrage.
assistant-error-context-exceeded = Diese Unterhaltung ist länger, als das Modell auf einmal lesen kann. Starten Sie eine neue Unterhaltung oder senden Sie eine kleinere Datei.
assistant-open-model-settings = Modelleinstellungen öffnen
assistant-retry = Erneut versuchen
assistant-load-error = Diese Unterhaltung konnte nicht geladen werden.

# ─── Consent and the Virtual Machine permission cards

assistant-consent-title = Berechtigungsanfrage
assistant-consent-allow = Einmal erlauben
assistant-consent-deny = Ablehnen
assistant-consent-granted = Erlaubt
assistant-consent-denied = Abgelehnt
assistant-consent-failed = Entscheidung konnte nicht gespeichert werden
assistant-consent-expired = Diese Anfrage ist abgelaufen.
assistant-consent-forbidden = Diese Entscheidung konnte hier nicht gespeichert werden.
assistant-consent-open-row = Offene Anfrage
assistant-vm-agent-chat = Assistent
assistant-vm-wants-file-read = { $agent } möchte eine Datei in der Virtuellen Maschine lesen
assistant-vm-wants-file-write = { $agent } möchte eine Datei in der Virtuellen Maschine ändern
assistant-vm-wants-file-delete = { $agent } möchte eine Datei in der Virtuellen Maschine löschen
assistant-vm-wants-browser = { $agent } möchte von der Virtuellen Maschine aus auf das Internet zugreifen
assistant-vm-wants-network = { $agent } möchte in der Virtuellen Maschine Pakete aus dem Internet installieren
assistant-vm-wants-drive-save = { $agent } möchte Dateien aus der Virtuellen Maschine in Ihrem Drive speichern
assistant-vm-wants-external-save = { $agent } möchte Dateien aus der Virtuellen Maschine an ein externes Laufwerk ({ $provider }) senden
assistant-vm-repair = Korrigierte Version des Programms
assistant-vm-background = Läuft im Hintergrund
assistant-vm-language = Sprache:
assistant-vm-packages = Installationen aus dem Internet:
assistant-vm-from = Von:
assistant-vm-protected = Diese Anfrage betrifft die Zugangsdaten des Agenten: Sie kann nur einmal erlaubt werden.
assistant-vm-allow-once = Einmal erlauben
assistant-vm-allow-conversation = In dieser Unterhaltung erlauben
assistant-vm-allow-all = Alles erlauben
assistant-vm-deny = Ablehnen
assistant-vm-allowed-once = Einmal erlaubt
assistant-vm-allowed-conversation = In dieser Unterhaltung erlaubt
assistant-vm-allowed-all = Volle Berechtigung in dieser Unterhaltung
assistant-vm-chip = Volle Berechtigung: { $agent }
assistant-vm-revoke = Entziehen
assistant-vm-revoked = Volle Berechtigung entzogen
assistant-vm-agent-chat-subject = Der Assistent
assistant-vm-agent-subject = { $name }
assistant-vm-send-head = Bestätigung
assistant-vm-send-confirm = Senden bricht die offene Berechtigungsanfrage ab. Trotzdem senden?
assistant-vm-send-go = Senden
assistant-vm-send-back = Zurück zur Anfrage
assistant-vm-kicker = Benötigt Ihre Berechtigung
assistant-vm-where = Wo:
assistant-vm-where-vm = Virtuelle Maschine
assistant-vm-dest = Ziel:
assistant-vm-where-drive = Ihr Drive
assistant-vm-where-external = externes Laufwerk ({ $provider })
assistant-vm-all-note = Alles erlauben: jede Aktion dieses Agenten in dieser Unterhaltung, nur innerhalb der Virtuellen Maschine.
assistant-vm-outside-note = Verlässt die Virtuelle Maschine: „Alles erlauben“ gilt nicht für diese Aktion.
assistant-vm-denied = Von Ihnen abgelehnt: nichts wurde ausgeführt
assistant-vm-shown-typing = { $title }. Drücken Sie Alt+P zum Antworten.
assistant-vm-still-open = Die Berechtigungsanfrage ist weiterhin offen.
assistant-vm-esc-open = Eine Berechtigungsanfrage ist offen. Wählen Sie eine Option; „Ablehnen“ führt nichts aus.
assistant-vm-waiting-row = Wartet auf Ihre Berechtigung
assistant-vm-all-scope = nur innerhalb der Virtuellen Maschine

# ─── Settings chrome

settings-back = Zurück zur Unterhaltung
settings-model = Modell
settings-agent-runtime = Agent-Modus
settings-current-model = Aktuelles Modell
settings-bg-opacity = Deckkraft
settings-bg-scale = Skalierung
settings-frost = Frostschicht (Weichzeichnen)
settings-slider-reset = Standard
settings-retry = Erneut versuchen
settings-text-small = Klein
settings-text-default = Standard
settings-text-large = Groß
settings-text-xlarge = Sehr groß
settings-preview-windowed = Fenster-Suite
settings-preview-windowed-title = Fenster-Suite (Vorschau)
settings-preview-windowed-desc = Öffnet den klassischen Suite-Fenstermanager mit Chat in einem Fenster und allen verfügbaren Apps. Der Assistent bleibt Ihre Standardansicht.
settings-preview-windowed-open = Fenster-Suite öffnen
assistant-agent-label = Agent
assistant-agent-on-tip = Agent an: der Assistent kann Befehle auf diesem Computer ausführen
assistant-agent-off-tip = Agent aus: der Assistent antwortet nur mit Text
assistant-agent-unavailable = Der Agent-Modus ist auf diesem Computer nicht verfügbar. Was nötig ist, steht in Einstellungen › Modell › Abo-Agent.

# ─── Drive

drive-name = Name
drive-size = Größe
drive-modified = Geändert
drive-root = Drive
drive-loading = Wird geladen...
drive-empty-title = Noch keine Dateien
drive-empty-desc = Laden Sie Dateien über die Schaltfläche oben hoch oder ziehen Sie sie hierher.
drive-empty-search-title = Nichts gefunden
drive-empty-search-desc = Keine Datei mit „{ $query }“ im Namen.
drive-empty-inbox-desc = Dateien, die Sie in einer Unterhaltung anhängen, erscheinen hier.
drive-empty-desc-long = Laden Sie Dateien über die Schaltfläche oben hoch oder ziehen Sie sie hierher. Verwenden Sie sie dann in einer Unterhaltung.
drive-empty-limit = PDF · WORD · EXCEL · BILDER · BIS ZU
drive-error-title = Laden fehlgeschlagen
drive-error-desc = Prüfen Sie die Verbindung und versuchen Sie es erneut.
drive-uploading = Wird hochgeladen...
drive-upload-done = Hochladen abgeschlossen
drive-replaced = ersetzt
drive-upload-failed = fehlgeschlagen
drive-upload-failed-title = Hochladen nicht abgeschlossen
drive-search-empty = Keine Ergebnisse gefunden
drive-folder-prompt = Name des neuen Ordners:
drive-folder-error = Ordner konnte nicht erstellt werden
drive-folder-exists = Ein Element mit diesem Namen existiert bereits
drive-delete-confirm = Löschen
drive-rename-exists = Ein Element mit diesem Namen existiert bereits
drive-rename-error = Umbenennen fehlgeschlagen
drive-download-error = Herunterladen fehlgeschlagen
drive-preview-error = Vorschau fehlgeschlagen
drive-fetching = Datei wird geladen...
drive-attached = Datei an die Unterhaltung angehängt
drive-chat-attachments = Chat-Anhänge
drive-conversation-files = Dateien der Unterhaltung
drive-storage-unavailable = Der Speicher ist derzeit nicht verfügbar.
drive-version-history = Versionsverlauf
drive-share-link = Freigabelink kopieren
drive-copy-link = Link kopieren
drive-versions-loading = Versionen werden geladen...
drive-versions-empty = Keine früheren Versionen aufgezeichnet. Versionen werden automatisch gespeichert, wenn Sie eine Datei überschreiben.
drive-versions-restore = Wiederherstellen
drive-versions-restored = Version wiederhergestellt
drive-versions-denied = Sie haben keine Berechtigung, den Verlauf dieser Datei zu sehen.
drive-versions-restore-denied = Sie haben keine Berechtigung, diese Version wiederherzustellen.
drive-link-creating = Link wird erstellt...
drive-link-denied = Sie haben keine Berechtigung, diese Datei freizugeben.
attach-pdf-no-preview = Die PDF-Vorschau ist in diesem Browser nicht verfügbar.
attach-pasted-text = eingefügter-text
attach-unavailable = Inhalt nicht verfügbar
panel-close = Bereich schließen
suggestion-remove = Vorschlag entfernen
key-models-empty = Der Anbieter hat keine Modelle zurückgegeben.
key-models-no-match = Kein Modell mit diesem Namen.

# ─── Sources (MCP servers and Agent Skills)

settings-sources = Quellen
settings-sources-heading = Server und Fähigkeiten
settings-sources-desc = Was dieser Assistent in jeder Unterhaltung aufrufen kann: MCP-Server, die Werkzeuge hinzufügen, und Agent-Fähigkeiten, die Abläufe hinzufügen.
settings-sources-mcp-title = MCP-Server
settings-sources-mcp-hint = Server, die der Agent über das Model Context Protocol aufrufen kann; jeder fügt Werkzeuge und UI-Ressourcen hinzu.
settings-sources-loading-mcp = MCP-Server werden geladen…
settings-sources-mcp-empty = Keine MCP-Server registriert
settings-sources-mcp-empty-hint = Fügen Sie in der App „Quellen“ einen MCP-Server hinzu, um dem Agenten mehr Werkzeuge zu geben.
settings-sources-mcp-count = %n konfiguriert
settings-sources-active = Aktiv
settings-sources-inactive = Deaktiviert
settings-sources-enable = Aktivieren
settings-sources-disable = Deaktivieren
settings-sources-tool-single = %n Werkzeug
settings-sources-tool-count = %n Werkzeuge
settings-sources-skills-title = Agent-Fähigkeiten
settings-sources-skills-hint = Fügen Sie ein SKILL.md-Paket ein, um diesem Bot einen wiederverwendbaren Ablauf beizubringen.
settings-sources-skills-placeholder = SKILL.md-Dokument einfügen
settings-sources-skills-import = Fähigkeit importieren
settings-sources-loading-skills = Fähigkeiten werden geladen…
settings-sources-skills-empty = Keine Fähigkeiten installiert
settings-sources-skills-empty-hint = Importieren Sie oben das erste SKILL.md-Dokument.
settings-sources-skills-count = %n installiert
settings-sources-agent = Vom Agenten
settings-sources-importing = Wird importiert…
settings-sources-imported = %n importiert
settings-sources-import-failed = Import fehlgeschlagen: %n
settings-sources-paste-first = Fügen Sie zuerst ein SKILL.md-Dokument ein
settings-sources-toggled = %n aktualisiert
settings-sources-toggle-failed = Aktualisierung fehlgeschlagen: %n
settings-sources-remove = Entfernen
settings-sources-removed = %n entfernt
settings-sources-remove-failed = Entfernen fehlgeschlagen: %n
settings-sources-remove-confirm = Fähigkeit %n löschen? Das kann nicht rückgängig gemacht werden.
settings-sources-unavailable = Quellen nicht verfügbar
settings-sources-unavailable-hint = Der Quellen-Dienst hat nicht geantwortet.
settings-sources-load-failed = Laden fehlgeschlagen: %n

# ─── Machine, patterns and file kinds

assistant-loading = Wird geladen…
file-kind-archive = Archiv
file-kind-data-json = Daten (JSON)
file-kind-presentation-pptx = Präsentation (PPTX)
file-kind-spreadsheet-ods = Tabelle (ODS)
file-kind-spreadsheet-xlsx = Tabelle (XLSX)
file-kind-text = Text
file-kind-text-document-odt = Textdokument (ODT)
machine-configure = Agenten einrichten
machine-disk-used = Belegter Speicher
machine-image = Abbild
machine-no-accounts = Kein Abo-Agent verbunden.
machine-no-activity = Keine Vorgänge in dieser Sitzung.
machine-no-snaps = Keine Wiederherstellungspunkte.
machine-snap-count = Wiederherstellungspunkte
machine-snaps-off = Wiederherstellungspunkte nicht verfügbar.
memory-delete = Löschen
pattern-none = Keine
quota-no-usage-30-days = Keine Nutzung in den letzten 30 Tagen.
shell-sidebar = Seitenleiste
stay-on-local-model = Beim lokalen Modell bleiben
vm-reason-file-not-found = Datei nicht im Drive gefunden
vm-reason-too-large = Datei über dem Limit von 100 MB
vm-verb-drive-save = In Drive speichern
vm-verb-external-save = An ein externes Laufwerk senden
vm-verb-file = Datei

# ─── Login recovery and file naming (carried over from the original file)

login-recovery-save = Speichern und anmelden
login-recovery-saving = Speichern…
login-recovery-back = Zurück zur Anmeldung
download-failed = Download fehlgeschlagen
no-file-named = Keine Datei mit „{$q}“ im Namen.

# ─── Shared keys with a shell-specific wording

assistant-shell-conversations = Unterhaltungen
assistant-shell-machine = Virtuelle Maschine
assistant-shell-close = Schließen
assistant-drive-close = Schließen
assistant-drive-folders = Ordner

# Composer (#3293)
assistant-engine = Motor
assistant-enter-sends = Enter sendet · Umschalt+Enter fügt eine Zeile ein
assistant-use-drive-file = Eine Drive-Datei verwenden

# ─── Assistant shell strings not shared with another suite feature

assistant-copy-code = Code kopieren
assistant-rename-prompt = Unterhaltung umbenennen:
assistant-remove-file = Datei entfernen
assistant-model = Modell
assistant-auto = Automatisch
assistant-sign-in = Anmelden
assistant-session-expired = Sitzung abgelaufen. Bitte melden Sie sich erneut an.
assistant-settings-error = Einstellungen konnten nicht geladen werden.
assistant-expand-sidebar = Seitenleiste ausklappen
assistant-collapse-sidebar = Seitenleiste einklappen
assistant-vm-cwd = Ordner:
assistant-vm-folder = Drive-Ordner:
attach-too-big = Datei zu groß (maximal 50 MB pro Datei):
attach-too-big-total = Die Anhänge sind zu groß für eine einzelne Nachricht (insgesamt bis zu 70 MB; zusammen sind es
attach-empty-file = Leere Datei:
attach-duplicate = Datei bereits angehängt:
settings-about = Info
settings-name = Name
settings-email = E-Mail
settings-accent-label = Akzentfarbe
settings-custom-colour = Benutzerdefiniert
settings-preview-button = Schaltfläche
settings-preview-link = Linktext
settings-preview-selected = Ausgewählte Zeile
settings-saved-server = Gespeichert.
settings-saved-local = Auf diesem Gerät gespeichert.
settings-model-machine = Unterhaltungen werden auf diesem Computer verarbeitet.
settings-model-network = Unterhaltungen werden auf einem Server in Ihrem Netzwerk verarbeitet.
settings-model-external = Ihre Texte und Anhänge werden an einen externen Anbieter außerhalb dieses Computers gesendet:
settings-unknown-host = einen externen Anbieter
settings-model-setup-note = Das Modell wird während der Einrichtung ausgewählt.
settings-product = Produkt
settings-version = Version
settings-build-date = Build-Datum
settings-commit = Commit
settings-licence = Lizenz
settings-open-source = Open Source
settings-model-switch = Modell wechseln…
settings-bg-label = Chat-Hintergrund
settings-bg-none = Kein
settings-bg-image = Matrix
settings-bg-dots = Punkte
settings-bg-microdots = Mikropunkte
settings-bg-bubbles = Blasen
settings-bg-grid = Raster
settings-bg-blueprint = Bauplan
settings-bg-weave = Gewebe
settings-bg-mosaic = Mosaik
attach-open-drive = In Drive öffnen
attach-preview = Vorschau
assistant-regenerate = Neu generieren
assistant-edit = Bearbeiten
drive-back = Zurück
drive-versions-stored = in Drive gespeichert
shortcut-new-chat = Neuer Chat
shortcut-search = Suchen
shortcut-sidebar = Seitenleiste ein- oder ausblenden
shortcut-settings = Einstellungen
shortcut-stop = Generierung stoppen
shortcut-edit-last = Letzte Nachricht bearbeiten
shortcut-title = Tastenkombinationen
settings-theme-label = Design
settings-text-size-label = Textgröße
settings-text-size-hint = Strg+= / Strg+- / Strg+0
shortcut-text-increase = Text vergrößern
shortcut-text-decrease = Text verkleinern
shortcut-text-reset = Textgröße zurücksetzen
settings-instructions = Eigene Anweisungen
settings-instructions-desc = Erzählen Sie dem Assistenten etwas über sich und wie er antworten soll.
settings-instructions-enabled = Eigene Anweisungen aktivieren
settings-instructions-about = Was sollte der Assistent über Sie wissen?
settings-instructions-response = Wie soll der Assistent antworten?
feedback-good = Gute Antwort
feedback-bad = Schlechte Antwort
feedback-comment = Was könnte besser sein?
blocks-unit-chars = Zeichen
blocks-unit-items = Elemente
blocks-unit-results = Ergebnisse
blocks-unit-sources = Quellen

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-auth-retry = Verbindung zum Arbeitsbereich wird wiederhergestellt. Automatischer neuer Versuch — prüfen Sie die Verbindung.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-title = Assistent

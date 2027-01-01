# =============================================================================
# General Bots — de — Settings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Settings
# -----------------------------------------------------------------------------
settings-title = Einstellungen
settings-general = Allgemein
settings-account = Konto
settings-notifications = Benachrichtigungen
settings-privacy = Privatsphäre
settings-security = Sicherheitseinstellungen

# -----------------------------------------------------------------------------
# Settings navigation of the assistant shell (#3293)
# -----------------------------------------------------------------------------
settings-persona = Persona
settings-back-to-chat = Zurück zum Gespräch
settings-sign-out = Abmelden
settings-language = Sprache
settings-theme = Thema
settings-theme-light = Licht
settings-theme-dark = Dunkel
settings-theme-system = System
settings-save = Änderungen speichern
settings-saved = Einstellungen erfolgreich gespeichert
settings-create-api-key = API-Schlüssel erstellen
settings-api-key-name = Schlüsselname
settings-api-key-scopes = Bereiche (durch Kommas getrennt)
settings-api-key-scopes-hint = Für den Standardbereich „Benutzer“ leer lassen.
settings-api-key-expiry = Läuft in (Tagen) ab
settings-api-key-expiry-hint = Leer lassen, damit kein Ablaufdatum vorliegt.
settings-add-webhook = Webhook hinzufügen
settings-webhook-url = Webhook-URL
settings-webhook-events = Ereignisse (durch Kommas getrennt)
settings-webhook-events-hint = Lassen Sie das Feld leer, um alle Ereignisse zu erhalten.
settings-timezone = Zeitzone
settings-date-format = Datumsformat
settings-time-format = Zeitformat

# -----------------------------------------------------------------------------
# Settings - Language & Localization
# -----------------------------------------------------------------------------
settings-language-desc = Wählen Sie Ihre bevorzugte Sprache
settings-display-language = Anzeigesprache
settings-language-affects = Wirkt sich auf den gesamten Text in der Anwendung aus
settings-date-format-desc = Wie Datumsangaben angezeigt werden
settings-time-format-desc = 12-Stunden- oder 24-Stunden-Uhr
settings-language-changed = Die Sprache wurde erfolgreich geändert
settings-reload-required = Zum Übernehmen der Änderungen ist ein Neuladen der Seite erforderlich

# Settings - Profile
settings-profile-desc = Verwalten Sie Ihre persönlichen Daten und Präferenzen
settings-profile-photo = Profilfoto
settings-profile-photo-desc = Ihr Profilfoto ist für andere Benutzer sichtbar
settings-upload-photo = Foto hochladen
settings-remove-photo = Entfernen
settings-basic-info = Grundlegende Informationen
settings-display-name = Anzeigename
settings-username = Benutzername
settings-email-address = E-Mail-Adresse
settings-bio = Bio
settings-bio-placeholder = Erzählen Sie uns etwas über sich...
settings-contact-info = Kontaktinformationen
settings-phone-number = Telefonnummer
settings-location = Standort
settings-website = Website

# Settings - Security
settings-security-desc = Schützen Sie Ihr Konto mit erhöhter Sicherheit
settings-change-password = Passwort ändern
settings-change-password-desc = Aktualisieren Sie Ihr Passwort regelmäßig, um die Sicherheit zu erhöhen
settings-current-password = Aktuelles Passwort
settings-new-password = Neues Passwort
settings-confirm-password = Bestätigen Sie das neue Passwort
settings-update-password = Passwort aktualisieren
settings-2fa = Zwei-Faktor-Authentifizierung
settings-2fa-desc = Fügen Sie Ihrem Konto eine zusätzliche Sicherheitsebene hinzu
settings-authenticator-app = Authentifizierungs-App
settings-authenticator-desc = Verwenden Sie eine Authentifizierungs-App für 2FA-Codes
settings-enable-2fa = Aktivieren Sie 2FA
settings-disable-2fa = Deaktivieren Sie 2FA
settings-active-sessions = Aktive Sitzungen
settings-active-sessions-desc = Verwalten Sie Ihre aktiven Anmeldesitzungen
settings-this-device = Dieses Gerät
settings-terminate-session = Beenden
settings-terminate-all = Beenden Sie alle anderen Sitzungen

# Settings - Appearance
settings-appearance = Aussehen
settings-appearance-desc = Passen Sie das Aussehen der Anwendung an
settings-theme-selection = Thema
settings-theme-selection-desc = Wählen Sie Ihr bevorzugtes Farbthema
settings-theme-blue = Blau
settings-theme-purple = Lila
settings-theme-green = Grün
settings-theme-orange = Orange
settings-layout-preferences = Layout-Einstellungen
settings-compact-mode = Kompaktmodus
settings-compact-mode-desc = Reduzieren Sie den Abstand für mehr Inhalt
settings-show-sidebar = Seitenleiste anzeigen
settings-show-sidebar-desc = Navigationsseitenleiste immer anzeigen
settings-animations = Animationen
settings-animations-desc = Aktivieren Sie UI-Animationen und Übergänge

# Settings - Notifications
settings-notifications-title = Benachrichtigungen
settings-notifications-desc = Steuern Sie, wie Sie Benachrichtigungen erhalten
settings-email-notifications = E-Mail-Benachrichtigungen
settings-direct-messages = Direktnachrichten
settings-direct-messages-desc = Erhalten Sie E-Mails für neue Direktnachrichten
settings-mentions = Erwähnungen
settings-mentions-desc = Erhalten Sie eine E-Mail, wenn jemand Sie erwähnt
settings-weekly-digest = Wöchentliche Zusammenfassung
settings-weekly-digest-desc = Erhalten Sie eine wöchentliche Zusammenfassung der Aktivitäten
settings-marketing = Marketing
settings-marketing-desc = Erhalten Sie Neuigkeiten und Produktupdates
settings-push-notifications = Push-Benachrichtigungen
settings-enable-push = Aktivieren Sie Push-Benachrichtigungen
settings-enable-push-desc = Erhalten Sie Browser-Push-Benachrichtigungen
settings-notification-sound = Ton
settings-notification-sound-desc = Ton für Benachrichtigungen abspielen
settings-in-app-notifications = In-App-Benachrichtigungen

# Settings - Storage
settings-storage = Lagerung
settings-storage-desc = Verwalten Sie Ihre Speichernutzung
settings-storage-usage = Speichernutzung
settings-storage-used = { $used } von { $total } verwendet
settings-storage-upgrade = Speicher aufrüsten

# Settings - Privacy
settings-privacy-title = Privatsphäre
settings-privacy-desc = Kontrollieren Sie Ihre Datenschutzeinstellungen
settings-data-collection = Datenerfassung
settings-analytics = Analytik
settings-analytics-desc = Helfen Sie uns, uns zu verbessern, indem Sie anonyme Nutzungsdaten senden
settings-crash-reports = Absturzberichte
settings-crash-reports-desc = Absturzberichte automatisch senden
settings-download-data = Laden Sie Ihre Daten herunter
settings-download-data-desc = Erhalten Sie eine Kopie aller Ihrer Daten
settings-delete-account = Konto löschen
settings-delete-account-desc = Löschen Sie Ihr Konto und alle Daten dauerhaft
settings-delete-account-warning = Diese Aktion kann nicht rückgängig gemacht werden

# Settings - Billing
settings-billing = Abrechnung
settings-billing-desc = Verwalten Sie Ihr Abonnement und Ihre Zahlungsmethoden
settings-current-plan = Aktueller Plan
settings-free-plan = Kostenloser Plan
settings-pro-plan = Pro-Plan
settings-enterprise-plan = Unternehmensplan
settings-upgrade-plan = Upgrade-Plan
settings-payment-methods = Zahlungsmethoden
settings-add-payment = Zahlungsmethode hinzufügen
settings-billing-history = Abrechnungsverlauf

# -----------------------------------------------------------------------------
# OAuth Account Linking (Settings)
# -----------------------------------------------------------------------------
oauth-connected-accounts = Verbundene Konten
oauth-connect = Verbinden
oauth-unlink = Verknüpfung aufheben
oauth-not-connected = Nicht verbunden
oauth-linked = Verlinkt
oauth-no-accounts = Noch keine Konten verknüpft.
oauth-loading = Verknüpfte Konten werden geladen…

## Payment cards (Stripe SetupIntent)
cards-title = Zahlung & Karten
cards-saved = Gespeicherte Karten
cards-hint = Karten werden von unserem Zahlungsanbieter sicher gespeichert. Kartennummern erreichen niemals unsere Server.
cards-add = Karte hinzufügen
cards-add-first = Fügen Sie Ihre erste Karte hinzu
cards-none = Noch keine Karten gespeichert
cards-empty-hint = Fügen Sie eine Karte hinzu, um die automatische Abrechnung und schnellere Bezahlvorgänge zu ermöglichen. Sie werden zu unserem sicheren Zahlungsanbieter weitergeleitet, um Ihre Kartendaten einzugeben.
cards-default = Standard
cards-set-default = Standard festlegen
cards-default-btn = Standardkarte
cards-remove = Entfernen
cards-remove-confirm = Diese Karte entfernen?
cards-expires = Läuft ab
cards-load-error = Gespeicherte Karten konnten nicht geladen werden.
cards-add-error = Es konnte keine Karte hinzugefügt werden
cards-default-error = Standard konnte nicht aktualisiert werden
cards-remove-error = Karte konnte nicht entfernt werden
cards-default-updated = Standardkarte aktualisiert
cards-removed = Karte entfernt

# Settings → Model (#2568)
mdl-title = Modell
mdl-subtitle = Wo der Assistent denkt. Wählen Sie ein Modell auf diesem Rechner, den Endpoint Ihres Anbieters, das kostenlos gehostete Modell oder Ihren Abonnement-Agenten.
mdl-current = Aktuelles Modell
mdl-where = Wo der Assistent denkt
mdl-local = Auf diesem Rechner
mdl-own = Server Ihrer Organisation oder Ihr Schlüssel
mdl-free = Kostenloses gehostetes Modell
mdl-active = In Verwendung
mdl-endpoint = Endpoint-URL
mdl-model = Modell
mdl-key = API-Schlüssel
mdl-key-stored = Schlüssel gespeichert
mdl-test = Testen
mdl-save = Speichern
mdl-test-ok = Erreichbar, Latenz %ms ms
mdl-test-fail = Fehlgeschlagen: %e
mdl-testing = Wird getestet…
mdl-saving = Wird gespeichert…
mdl-saved = Gespeichert. Gilt ab der nächsten Nachricht.
mdl-swapped = Fertig. Das neue Modell ist aktiv.
mdl-restart = Gespeichert. Starten Sie die App neu, um das neue Modell zu nutzen.
mdl-admin-only = Nur der Administrator kann das Modell ändern.
mdl-loading = Wird geladen…
mdl-local-active = Aktives lokales Modell: %m
mdl-local-hint = Wählen Sie auf der Seite On-device AI ein Modell, um es hier zu nutzen.
mdl-local-open = On-device AI öffnen
mdl-free-note = Alles, was Sie schreiben und anhängen, wird an %h gesendet.
mdl-inconsistent = Die Modellkonfiguration ist inkonsistent.
mdl-restore-free = Kostenloses Modell wiederherstellen
mdl-confirm-external = Was Sie schreiben und anhängen, wird an %h gesendet, außerhalb dieses Rechners. Fortfahren?
mdl-scope-machine = Auf diesem Rechner
mdl-scope-network = Server Ihrer Organisation (%h)
mdl-scope-external = Ein externer Host (%h)
mdl-unavailable = Dieser Server stellt die Modell-API nicht bereit.
mdl-acp = Abonnement-Agent
mdl-acp-hint = Der Agent läuft getrennt vom übrigen System in einer isolierten virtuellen Maschine auf diesem Rechner. Ihr Abonnement antwortet über ihn, und Sie wählen ihn im Motor-Menü des Chats.
mdl-acp-none = Es ist noch kein Abonnement-Konto verbunden.
mdl-acp-connect = Konto verbinden
mdl-acp-use = Im Chat verwenden
mdl-acp-used = Der Chat verwendet jetzt %a.

mdl-acp-scope = Im Chat in Verwendung, im isolierten Bereich dieses Rechners.
mdl-acp-retry = Erneut versuchen
mdl-acp-store-fail = Dieser Browser lässt die Seite die Motor-Auswahl des Chats nicht speichern.
mdl-local-failed = Das lokale Modell %m wurde nicht gestartet. %e
mdl-fail-too-old = Die Inferenz-Engine ist älter als dieses Modell. Aktualisieren Sie die lokale Engine auf der Seite On-device AI und versuchen Sie es erneut.
mdl-fail-memory = Es ist nicht genug freier Speicher für dieses Modell vorhanden. Wählen Sie auf der Seite On-device AI ein kleineres.
mdl-fail-integrity = Die Engine-Dateien haben sich seit der Installation geändert. Installieren Sie die lokale Engine auf der Seite On-device AI neu.
mdl-fail-generic = Das Modell konnte nicht gestartet werden.
mdl-local-retry = Lokal erneut versuchen
mdl-local-retrying = Das lokale Modell wird erneut gestartet…
mdl-local-retry-ok = Das lokale Modell läuft wieder.
mdl-local-use-free = Kostenloses Modell verwenden
# Settings → Model: sampling, response cache and the engine values (#3236)
mdl-cache-title = Antwort-Cache
mdl-cache-subtitle = Verwende eine Antwort für dieselbe Frage erneut, statt sie zweimal zu bezahlen.
mdl-cache-enabled = Antworten zwischenspeichern
mdl-cache-semantic = Ähnliche Fragen erkennen, nicht nur identischen Text
mdl-cache-semantic-note = Benötigt die auf diesem Rechner installierte Einbettungs-Engine.
mdl-cache-threshold = Ähnlichkeitsschwelle
mdl-cache-threshold-hint = Eine Frage, die einer gespeicherten mindestens so ähnlich ist, übernimmt deren Antwort. Standard: %v.
mdl-cache-ttl = Antwort aufbewahren für (Sekunden)
mdl-cache-save = Cache speichern
mdl-cache-saved = Cache gespeichert. Gilt ab der nächsten Nachricht.
mdl-cache-invalid-threshold = Die Schwelle muss über 0 und höchstens 1 sein.
mdl-cache-invalid-ttl = Die Aufbewahrungszeit muss zwischen %min und %max Sekunden liegen.
mdl-temp-title = Erzeugung
mdl-temp-label = Temperatur
mdl-temp-hint = 0 hält Antworten nah an der Quelle, 2 lässt sie stärker variieren (Standard %v). Die Chat-Anfrage sendet noch den Standard des Anbieters, bis die Pipeline diesen Wert liest.
mdl-temp-invalid = Die Temperatur muss zwischen 0 und 2 liegen.
mdl-temp-save = Erzeugung speichern
mdl-temp-saved = Erzeugung gespeichert.
mdl-derived-title = Erweitert: Werte, die die Engine setzt
mdl-derived-subtitle = Diese kommen von der installierten Engine und diesem Rechner, nicht aus einer Einstellung. Sie helfen bei der Diagnose des lokalen Modells und sind hier nicht bearbeitbar.
mdl-derived-source-engine = installierte Engine
mdl-derived-source-host = dieser Rechner
mdl-derived-source-model = die Modelldatei
mdl-derived-source-limits = Ausführungslimits
mdl-derived-source-stack = Installationslayout
mdl-tuning-loading = Wird geladen…
mdl-tuning-unavailable = Dieser Server stellt die Modell-Einstellungen nicht bereit.
# Settings → Model — provider picker and per-key models (#2568)
mdl-prov-intro = Wählen Sie den Anbieter. Die Adresse wird automatisch eingetragen; Sie wählen nur das Modell und fügen den Schlüssel ein.
mdl-prov-search = Anbieter suchen
mdl-prov-connect = Verbinden
mdl-prov-none = Kein Anbieter mit diesem Namen.
mdl-prov-org-title = Server Ihrer Organisation
mdl-prov-org-desc = Jeder Server, der mit der OpenAI-API kompatibel ist (vLLM, Ollama, LM Studio, Azure…)
mdl-prov-add = Hinzufügen
mdl-prov-back = Alle Anbieter
mdl-prov-address = Adresse
mdl-prov-auto = automatisch
mdl-prov-url-ph = https://server.example/v1/chat/completions
mdl-prov-model-list = Modellliste
mdl-prov-other = Anderes Modell…
mdl-prov-other-ph = Exakter Modellname
mdl-prov-get-key = Wo es sie gibt
mdl-prov-key-ph = Schlüssel hier einfügen
mdl-prov-key-opt = Leer lassen, wenn der Server keinen Schlüssel verlangt.
mdl-prov-key-again = Ein Schlüssel ist gespeichert. Fügen Sie den Schlüssel erneut ein, um zu speichern.
mdl-prov-sent = Was Sie schreiben und anhängen, geht an %h, außerhalb dieses Computers.
mdl-prov-said = Der Anbieter sagte:
mdl-prov-test = Verbindung testen
mdl-prov-use = Diesen Anbieter verwenden
mdl-prov-url-needed = Geben Sie die Serveradresse ein.
mdl-prov-model-needed = Wählen Sie das Modell.
mdl-prov-key-needed = Fügen Sie den API-Schlüssel ein.
mdl-err-key-refused = der Schlüssel wurde abgelehnt
mdl-err-provider-refused = der Anbieter hat die Anfrage abgelehnt: Prüfen Sie Schlüssel und Modell
mdl-err-not-found = Modell oder Adresse nicht gefunden
mdl-err-limit = Nutzungslimit erreicht
mdl-err-no-answer = der Server hat nicht geantwortet
mdl-err-timeout = der Server hat zu lange gebraucht
mdl-prov-desc-openai = GPT-Modelle
mdl-prov-desc-xai = Grok-Modelle
mdl-prov-desc-kimi = Kimi-Modelle
mdl-prov-desc-zhipu = GLM-Modelle
mdl-prov-desc-hunyuan = Hunyuan-Modelle
mdl-prov-desc-minimax = MiniMax-Modelle
mdl-prov-desc-anthropic = Claude Opus, Sonnet und Haiku
mdl-prov-desc-gemini = Gemini über Google AI Studio
mdl-prov-desc-meta = Llama über die Meta-API
mdl-prov-desc-mistral = Mistral Large und Small (Europa)
mdl-prov-desc-deepseek = DeepSeek Chat und Reasoner
mdl-prov-desc-qwen = Qwen über Model Studio
mdl-prov-desc-openrouter = Hunderte Modelle mit einem Schlüssel
mdl-prov-desc-groq = Offene Modelle mit sehr schnellen Antworten
mdl-km-title = Modelle für diesen Schlüssel
mdl-km-fetch = Modelle abrufen
mdl-km-hint = Rufen Sie die Modelle ab, die dieser Schlüssel freischaltet, und aktivieren Sie die, die im Chat-Menü erscheinen sollen.
mdl-km-unavailable = Die Modellerkennung ist auf diesem Server nicht verfügbar.
mdl-km-no-match = Kein Modell mit diesem Namen.
mdl-km-filter = Modelle filtern
mdl-km-count = %n von %t aktiv
mdl-km-save = Modelle speichern
mdl-km-fetch-fail = Modelle konnten nicht abgerufen werden (%e).
mdl-km-empty = Der Anbieter hat keine Modelle zurückgegeben.
mdl-km-fetching = Modelle werden abgerufen…
mdl-km-saving = Speichern…
mdl-km-saved = Modelle gespeichert. Die aktivierten erscheinen im Chat-Menü.
mdl-km-save-fail = Speichern fehlgeschlagen (%e).
mdl-km-stored = Bei leerem Schlüsselfeld nutzt die Suche den gespeicherten Schlüssel.

# Settings → Instructions, Shortcuts, Text size (#2568)
instr-title = Eigene Anweisungen
instr-subtitle = Erzählen Sie dem Assistenten von sich und wie er antworten soll.
instr-enabled = Eigene Anweisungen aktivieren
instr-enabled-desc = Ausgeschaltet antwortet der Assistent ohne diese Anweisungen.
instr-about = Was soll der Assistent über Sie wissen?
instr-about-placeholder = Rolle, Sprache, Kontext, Vorlieben…
instr-response = Wie soll der Assistent antworten?
instr-response-placeholder = Ton, Detailtiefe, Format…
instr-save = Speichern
instr-saving = Wird gespeichert…
instr-saved = Gespeichert.
instr-save-failed = Speichern fehlgeschlagen: %e
instr-loading = Wird geladen…
instr-load-failed = Laden fehlgeschlagen: %e
instr-unavailable = Dieser Server stellt keine eigenen Anweisungen bereit.

# Settings → Persona identity + memory master switch (#3261)
# Same payload as the assistant shell: name, icon, photo, about, response, enabled.
persona-title = Identität des Assistenten
persona-subtitle = Der Name und das Gesicht, die der Assistent in der Kopfzeile jeder neuen Unterhaltung zeigt.
persona-name = Name des Assistenten
persona-name-placeholder = Z. B. Assistent der Abteilung
persona-icon-label = Symbol oder Foto
persona-icon-robot = Roboter
persona-icon-spark = Funke
persona-icon-building = Öffentliches Gebäude
persona-icon-book = Buch
persona-icon-shield = Schild
persona-icon-feather = Feder
persona-icon-leaf = Blatt
persona-icon-compass = Kompass
persona-photo-hint = Ein PNG-, JPEG- oder WebP-Bild bis 10 MB. Das Foto wird quadratisch zugeschnitten und in Ihrem Profil gespeichert.
persona-photo-upload = Foto hochladen
persona-photo-change = Foto ändern
persona-photo-invalid = Wählen Sie ein PNG-, JPEG- oder WebP-Bild bis 10 MB.
persona-styles = Mit einem Stil beginnen
persona-style-professional = Professionell
persona-style-friendly = Freundlich
persona-style-direct = Direkt
persona-style-teaching = Erklärend
persona-style-technical = Technisch
persona-style-professional-text = Antworte auf formellem, sachlichem Deutsch, mit Aufzählungspunkten, wenn sie helfen. Nenne die Quelle, wenn du ein Dokument verwendest.
persona-style-friendly-text = Sei herzlich und zugänglich, mit einem gesprächsnahen, positiven Ton, ohne an Nützlichkeit zu verlieren.
persona-style-direct-text = Komm direkt auf den Punkt. Kurze Antworten, keine Füllsätze, die Frage nicht wiederholen.
persona-style-teaching-text = Erkläre Schritt für Schritt mit einfachen Beispielen, als für jemanden, der das Thema gerade lernt.
persona-style-technical-text = Verwende Fachbegriffe präzise und zeige die Herleitung, wenn die Antwort von einer Berechnung oder Regel abhängt.
memory-master-title = Gedächtnis verwenden
memory-master-desc = Ausgeschaltet liest und speichert der Assistent keine Erinnerungen.
memory-master-off-note = Das Gedächtnis ist aus: Neue Unterhaltungen starten ohne erinnerte Fakten und es wird nichts Neues gespeichert. Nichts wurde gelöscht — die Fakten unten bleiben gespeichert und kommen zurück, sobald Sie das Gedächtnis wieder einschalten.
memory-master-saving = Wird gespeichert…
memory-master-saved-on = Das Gedächtnis ist an: Der Assistent liest und speichert wieder Erinnerungen.
memory-master-saved-off = Das Gedächtnis ist aus: Es wird nichts gelesen oder gespeichert, gespeicherte Fakten bleiben erhalten.
memory-master-failed = Die Gedächtniseinstellung konnte nicht geändert werden. Versuchen Sie es erneut.
memory-syncing = Wird synchronisiert…
memory-synced = Synchronisiert
memory-sync-signed-out = Nicht angemeldet
memory-empty = Noch nichts gemerkt. Der Assistent ergänzt Fakten im Gespräch; suchen oder filtern Sie oben.
memory-edit = Bearbeiten
memory-forget = Vergessen
memory-edit-value-aria = Erinnerungswert bearbeiten
memory-scope-aria = Geltungsbereich der Erinnerung
memory-clear-confirm = Alle erinnerten Fakten auf dem Server und in diesem Browser vergessen?
sc-subtitle = Drücken Sie Shift + ?, um diese Liste überall in der Suite zu öffnen.
sc-group-general = Allgemein
sc-group-drive = Drive
sc-note = Tastenkürzel werden beim Tippen in einem Feld ignoriert, damit sie keine Nachricht und kein Formular unterbrechen.
ts-title = Textgröße
ts-desc = Wählen Sie die Textgröße in der gesamten Suite
ts-small = Klein
ts-default = Standard
ts-large = Groß
ts-xlarge = Sehr groß
# Settings → Appearance: chat background pattern
chatbg-title = Chat-Hintergrund
chatbg-desc = Wählen Sie das Muster hinter Ihren Unterhaltungen
chatbg-none = Keins
chatbg-image = Papier
chatbg-dots = Punkte
chatbg-microdots = Mikropunkte
chatbg-grid = Raster
chatbg-blueprint = Blaupause
chatbg-weave = Gewebe
chatbg-mosaic = Mosaik

# semantic i18n key (#2542)
settings-network-participation-desc = Steuern Sie, ob diese Installation am Peer-Netzwerk teilnimmt

# semantic i18n key (#2542)
settings-p2p-network = P2P-Netzwerk

# semantic i18n key (#2542)
settings-network-mode-label = Netzwerkmodus

# semantic i18n key (#2542)
settings-network-mode-p2p = P2P (empfohlen)
settings-network-p2p-description = Im Offline-Modus bleibt jede Verbindung auf <code>127.0.0.1</code> und freigegebene Links funktionieren nur in Ihrem lokalen Netzwerk.<br />P2P aktiviert zukünftige Funktionen wie kostenloses Weiterleiten freigegebener Links und Peer-Erkennung. Es verlassen keine Daten dieses Gerät, bis Sie ausdrücklich etwas freigeben.
settings-network-p2p-restart-hint = Diese Einstellung wird lokal gespeichert und tritt nach einem Neustart der App in Kraft. Der Relay-Endpunkt ist festgelegt (<code id="network-relay-host">peer.generalbots.org</code>); die Peer- und Heimseitenauflösung verwendet ihn immer, daher ist keine manuelle Konfiguration erforderlich.

# semantic i18n key (#2542)
settings-role-viewer = Betrachter

# semantic i18n key (#2542)
settings-register-dns-hostname = DNS-Hostname registrieren

# semantic i18n key (#2542)
settings-dns-aaaa-ipv6 = AAAA (IPv6)

# semantic i18n key (#2542)
settings-dns-cname = CNAME

# semantic i18n key (#2542)
settings-create-token = Token erstellen

# semantic i18n key (#2542)
settings-system-preview-desc = Vorschaumodus und Versionsinformationen für diese Bereitstellung

# semantic i18n key (#2542)
settings-system-preview-surface-desc = Steuert, wie viel Oberfläche angezeigt wird, nicht was installiert ist.

# semantic i18n key (#2542)
settings-system-preview-toggle-desc = Zeigt Apps in der Vorschau und den vollständigen Einstellungsbaum an. Aus zeigt nur die wesentlichen Einstellungen dieser Edition.

# semantic i18n key (#2542)
settings-component-versions = Komponentenversionen

# semantic i18n key (#2542)
settings-component-versions-desc = BotServer-, BotUI- und Dienstversionen dieser Installation

# semantic i18n key (#2542)
settings-open-versions = Versionen öffnen

# semantic i18n key (#2542)
settings-on-device-ai = KI auf dem Gerät

# semantic i18n key (#2542)
settings-operating-system = Betriebssystem

# semantic i18n key (#2542)
settings-ledger = Hauptbuch

# semantic i18n key (#2542)
settings-updates = Aktualisierungen

# semantic i18n key (#2542)
settings-this-workspace = Dieser Arbeitsbereich

# semantic i18n key (#2542)
settings-loading-identity = Identität wird geladen…

# semantic i18n key (#2542)
settings-plan-placeholder = Plan: —

# semantic i18n key (#2542)
settings-preview-placeholder = Vorschau: —

# semantic i18n key (#2542)
settings-oda-subtitle = Modelle, die auf diesem Rechner laufen. Lade ein zum Gerät passendes Modell herunter und aktiviere es: Die lokale Engine lädt es sofort. Hier werden keine API-Schlüssel verwendet.

# semantic i18n key (#2542)
settings-oda-detecting-hardware = Hardware wird erkannt…

# semantic i18n key (#2542)
settings-oda-recommended-for-machine = Für dieses Gerät empfohlen

# semantic i18n key (#2542)
settings-oda-activate = Aktivieren

# semantic i18n key (#2542)
settings-oda-models = Modelle

# semantic i18n key (#2542)
settings-oda-model = Modell

# semantic i18n key (#2542)
settings-oda-params = Parameter

# semantic i18n key (#2542)
settings-oda-quant = Quant.

# semantic i18n key (#2542)
settings-oda-min-vram = Min. VRAM

# semantic i18n key (#2542)
settings-oda-loading-models = Modelle werden geladen…

# semantic i18n key (#2542)
settings-date-format-mm-dd-yyyy-us = MM/TT/JJJJ (USA)

# semantic i18n key (#2542)
settings-date-format-dd-mm-yyyy-eu-br = TT/MM/JJJJ (EU/BR)

# semantic i18n key (#2542)
settings-date-format-yyyy-mm-dd-iso = JJJJ-MM-TT (ISO)

# semantic i18n key (#2542)
settings-timezone-america-new-york = New York (GMT-5)

# semantic i18n key (#2542)
settings-timezone-america-los-angeles = Los Angeles (GMT-8)

# semantic i18n key (#2542)
settings-timezone-europe-london = London (GMT+0)

# semantic i18n key (#2542)
settings-timezone-europe-paris = Paris (GMT+1)

# semantic i18n key (#2542)
settings-timezone-asia-tokyo = Tokio (GMT+9)

# semantic i18n key (#2542)
settings-desktop-wallpaper = Desktop-Hintergrund

# semantic i18n key (#2542)
settings-desktop-wallpaper-desc = Wählen Sie den auf Ihrem Desktop angezeigten Hintergrund

# semantic i18n key (#2542)
settings-organizations-bots = Organisationen und Bots

# semantic i18n key (#2542)
settings-organizations-bots-desc = Verwalten Sie Ihre Organisationen und die Bot-Hierarchie

# semantic i18n key (#2542)
settings-current-organization = Aktuelle Organisation

# semantic i18n key (#2542)
settings-current-organization-desc = Wählen Sie die Organisation aus, die Sie verwalten möchten

# semantic i18n key (#2542)
settings-loading-organizations = Organisationen werden geladen...

# semantic i18n key (#2542)
settings-bot-tree = Bot-Baum

# semantic i18n key (#2542)
settings-bot-tree-desc = Bots, die zur ausgewählten Organisation gehören

# semantic i18n key (#2542)
settings-loading-bots = Bots werden geladen...

# semantic i18n key (#2542)
settings-storage-sync-desc = Verwalten Sie Ihre Speicher- und Synchronisierungseinstellungen

# semantic i18n key (#2542)
settings-knowledge = Wissen

# semantic i18n key (#2542)
settings-drive-files-as-context = Alle Drive-Dateien als Wissenskontext verwenden

# semantic i18n key (#2542)
settings-drive-files-as-context-desc = Wenn aktiviert (Standard), werden die Namen Ihrer neuesten Drive-Dateien bei jeder Chat-Nachricht mitgesendet, damit der Assistent sie als Kontext nutzen kann. Deaktivieren Sie dies, um Drive aus dem Prompt herauszuhalten.

# semantic i18n key (#2542)
settings-loading-storage-information = Speicherinformationen werden geladen...

# semantic i18n key (#2542)
settings-connected-cloud-storage = Verbundenes Cloud-Speicher

# semantic i18n key (#2542)
settings-loading-storage-connections = Speicherverbindungen werden geladen...

# semantic i18n key (#2542)
settings-os-subtitle = Low-Level-Hosteinstellungen und -werkzeuge für diese Shell-Installation

# semantic i18n key (#2542)
settings-os-host-identity-desc = Host-Identität, Kernel und Zeitzone

# semantic i18n key (#2542)
settings-os-kernel = Kernel

# semantic i18n key (#2542)
settings-os-architecture = Architektur

# semantic i18n key (#2542)
settings-os-host-readonly-hint = Hostname und Zeitzone sind in dieser Phase schreibgeschützt. Verwenden Sie die Terminal-App oder die Host-Werkzeuge im Kiosk-Image, um sie zu ändern.

# semantic i18n key (#2542)
settings-os-services-desc = Host-Dienste starten, stoppen und neu starten

# semantic i18n key (#2542)
settings-os-load-services-hint = Öffnen Sie das Panel, um Dienste zu laden.

# semantic i18n key (#2542)
settings-os-disk-usage-desc = Speichernutzung der eingebundenen Dateisysteme

# semantic i18n key (#2542)
settings-os-load-storage-hint = Öffnen Sie das Panel, um den Speicher zu laden.

# semantic i18n key (#2542)
settings-os-log-files = Protokolldateien

# semantic i18n key (#2542)
settings-os-log-files-desc = Von dieser Installation geschriebene Dateien mit Speicherort und Größe

# semantic i18n key (#2542)
settings-os-load-log-files-hint = Öffnen Sie das Panel, um Protokolldateien zu laden.

# semantic i18n key (#2542)
settings-os-tail-log-desc = Die letzten 200 Zeilen eines Dienstprotokolls anzeigen

# semantic i18n key (#2542)
settings-os-reload = Neu laden

# semantic i18n key (#2542)
settings-os-restart-service-title = Dienst neu starten

# semantic i18n key (#2542)
settings-os-the-service = den Dienst

# semantic i18n key (#2542)
settings-os-service-name = Dienstname

# semantic i18n key (#2542)
settings-os-restart-action = Neu starten

# semantic i18n key (#2542)
settings-os-restart-confirm-message = <strong id="os-restart-service-name" data-i18n="settings-os-the-service">Den Dienst</strong> neu starten? Geben Sie den Dienstnamen zur Bestätigung ein; der Neustart wird im Audit-Protokoll aufgezeichnet.

# semantic i18n key (#2542)
settings-profile-directory-managed = Vom Zitadel-Verzeichnis verwaltet

# semantic i18n key (#2542)
settings-profile-open-directory-profile = Verzeichnisprofil öffnen

# semantic i18n key (#2542)
settings-profile-public-title = Öffentliches Profil

# semantic i18n key (#2542)
settings-profile-public-desc = Wie Sie auf Ihrer General Bots-Startseite erscheinen

# semantic i18n key (#2542)
settings-profile-public-display-name = Öffentlicher Anzeigename

# semantic i18n key (#2542)
settings-profile-public-url-label = Ihre Profil-URL wird sein

# semantic i18n key (#2542)
settings-profile-coming-soon = Demnächst

# semantic i18n key (#2542)
settings-profile-public-bio = Öffentliche Biografie

# semantic i18n key (#2542)
settings-profile-public-url-placeholder = ihr-name.generalbots.org

# semantic i18n key (#2542)
settings-profile-language-region = Sprache & Region

# semantic i18n key (#2542)
settings-profile-public-url-hint-html = Die Seite wird unter <strong><span id="public-profile-url-hint" data-i18n="settings-profile-public-url-placeholder">ihr-name.generalbots.org</span></strong> live sein, sobald das General-Bots-Home-Site-Relay bereitgestellt wird (#1867).

# semantic i18n key (#2542)
settings-security-directory-note = Identität, Sitzungen und 2FA befinden sich im Zitadel-Verzeichnis

# semantic i18n key (#2542)
settings-security-open-directory-security = Verzeichnissicherheit öffnen

# semantic i18n key (#2542)
settings-security-connected-devices = Verbundene Geräte

# semantic i18n key (#2542)
settings-security-connected-devices-desc = Geräte, die auf Ihr Konto zugegriffen haben

# semantic i18n key (#2542)
settings-security-local-data = Lokale Daten

# semantic i18n key (#2542)
settings-security-local-data-desc = Diese Installation behält alles auf diesem Gerät.

# semantic i18n key (#2542)
settings-security-export-local-data = Lokale Daten exportieren

# semantic i18n key (#2542)
settings-security-export-local-data-desc = Auf diesem Gerät gespeicherte Daten herunterladen

# semantic i18n key (#2542)
settings-security-clear-local-cache = Lokalen Cache leeren

# semantic i18n key (#2542)
settings-security-clear-local-cache-desc = Entfernt zwischengespeicherte Einstellungen und Entwürfe in diesem Browserprofil

# semantic i18n key (#2542)
settings-security-clear-cache-action = Cache leeren

# semantic i18n key (#2542)
settings-shared-links-subtitle = Wählen Sie, wie ein öffentlicher Dateilink die Person erreicht, der Sie ihn senden

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-title = Nur dieser Computer ist derzeit erreichbar.

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-body-html = Ein kopierter Loopback-Link (<code>127.0.0.1</code>) öffnet sich auf dem Computer des Empfängers, nicht auf Ihrem. Verwenden Sie eine LAN-Adresse, richten Sie eine Domain ein oder warten Sie auf die kostenlose General-Bots-Adresse, bevor Sie einen Link außerhalb dieses Computers teilen.

# semantic i18n key (#2542)
settings-shared-links-lan-title = Dieses Netzwerk

# semantic i18n key (#2542)
settings-shared-links-lan-desc = Jeder in Ihrem WLAN oder kabelgebundenen Netzwerk

# semantic i18n key (#2542)
settings-shared-links-on-this-computer = Auf diesem Computer

# semantic i18n key (#2542)
settings-shared-links-on-this-network = In diesem Netzwerk

# semantic i18n key (#2542)
settings-shared-links-lan-detail = Funktioniert für jeden im selben Netzwerk. Nichts verlässt diesen Computer.

# semantic i18n key (#2542)
settings-shared-links-lan-config-title = Konfiguration

# semantic i18n key (#2542)
settings-shared-links-lan-config-body-html = Diese Stufe ist standardmäßig aktiv: Der lokale Server lauscht auf allen Schnittstellen. Öffnen Sie die Netzwerkadresse von einem anderen Gerät im selben Netzwerk. Wenn der Datenverkehr zwischen Geräten blockiert ist, erlauben Sie den eingehenden TCP-Port <code id="shared-links-port">8080</code> auf diesem Computer.

# semantic i18n key (#2542)
settings-shared-links-lan-config-local-html = Wenn der <code>.local</code>-Name nicht aufgelöst wird, verwenden Sie stattdessen die IPv4-Adresse dieses Computers (zum Beispiel <code>http://192.168.1.20:8080</code>).

# semantic i18n key (#2542)
settings-shared-links-domain-title = Meine eigene Domain

# semantic i18n key (#2542)
settings-shared-links-domain-desc = Ein Name, den Sie kontrollieren und der über das Internet erreichbar ist

# semantic i18n key (#2542)
settings-shared-links-public-link = Öffentlicher Link

# semantic i18n key (#2542)
settings-shared-links-domain-not-configured = Nicht konfiguriert — neue Links verwenden die obige lokale Adresse.

# semantic i18n key (#2542)
settings-shared-links-domain-config-title = So konfigurieren Sie

# semantic i18n key (#2542)
settings-shared-links-domain-config-dns-html = Richten Sie einen DNS-Eintrag (zum Beispiel <code>files.example.com</code>) auf die öffentliche Adresse dieses Computers.

# semantic i18n key (#2542)
settings-shared-links-domain-config-url-html = Legen Sie die öffentliche Basis-URL für diese Installation fest: <pre><code>PUBLIC_BASE_URL=https://files.example.com</code></pre> oder in der Produktdatei: <pre><code>public_base_url=https://files.example.com</code></pre>

# semantic i18n key (#2542)
settings-shared-links-domain-config-restart = Starten Sie die Desktop-App neu, damit neue Freigabelinks mit der Domain erstellt werden; bestehende Links behalten ihre Token.

# semantic i18n key (#2542)
settings-shared-links-domain-config-hint = Das Registrar-Token bleibt im lokalen Tresor und wird niemals in Protokolle geschrieben. Automatische DNS-Aktualisierung und TLS-Zertifikate sind Teil der in diesem Issue verfolgten Domain-Provider-Arbeit; bis dahin halten Sie den Eintrag bei Ihrem Registrar aktuell.

# semantic i18n key (#2542)
settings-shared-links-free-title = Kostenlose General-Bots-Adresse

# semantic i18n key (#2542)
settings-shared-links-free-desc = Ein von General Bots bereitgestellter Name, keine Domain erforderlich

# semantic i18n key (#2542)
settings-shared-links-free-unavailable-html = Noch nicht verfügbar. Der Desktop funktioniert offline, daher benötigt diese Stufe eine kostenlose DNS-Zone und ein Relay für nicht direkt erreichbare Computer. Sie wird deaktiviert ausgeliefert; die <code>botpublic</code>-Arbeit wird in #1864 verfolgt.

# semantic i18n key (#2542)
settings-shared-links-free-what-title = Was es tun wird

# semantic i18n key (#2542)
settings-shared-links-free-what-body-html = Das kostenlose Konto hält einen Namen — nicht Ihre Dateien. Wenn ein Computer nicht direkt erreichbar ist, behält das verwaltete Relay (<code id="shared-links-relay-host">peer.generalbots.org</code>) nur eine verschlüsselte Kopie der freigegebenen Datei, und diese Kopie läuft ab. Keine manuelle Relay-Konfiguration erforderlich.

# semantic i18n key (#2542)
settings-shared-links-peer-title = Master-Peer-Schalter

# semantic i18n key (#2542)
settings-shared-links-peer-desc-html = Stoppt den gesamten P2P-Verkehr für diese Installation. Der Offline-Modus hält jede Verbindung auf <code>127.0.0.1</code>.

# semantic i18n key (#2542)
settings-shared-links-offline-default = Offline (Standard)

# semantic i18n key (#2542)
settings-shared-links-p2p-opt-in = P2P (optional)

# semantic i18n key (#2542)
settings-shared-links-relay-hint-html = Der Relay-Endpunkt ist fest (<code>peer.generalbots.org</code>). Eine Änderung dieser Einstellung kann einen Neustart der App erfordern, um vollständig wirksam zu werden.

# semantic i18n key (#2542)
settings-shared-links-check-again = Erneut prüfen

# semantic i18n key (#2542)
settings-admin-bots-loading = Bots werden geladen...

# semantic i18n key (#2542)
settings-admin-domain-configuration = Domain-Konfiguration

# semantic i18n key (#2542)
settings-admin-audit-loading = Audit-Protokoll wird geladen...

# semantic i18n key (#2542)
settings-updates-subtitle = Prüfen Sie die neueste GitHub-Version und wechseln Sie zum offiziellen Download

# semantic i18n key (#2542)
settings-updates-desktop-title = Desktop-Updates

# semantic i18n key (#2542)
settings-updates-desktop-checks-html = Die App prüft <code>github.com/generalbots/generalbots/releases/latest</code>. Die Installation erfolgt immer auf Wunsch.

# semantic i18n key (#2542)
settings-updates-check-startup = Beim Start nach Updates suchen

# semantic i18n key (#2542)
settings-updates-check-startup-desc = Läuft höchstens einmal pro Tag und zeigt nur eine Benachrichtigung an. Sie können „Jetzt prüfen“ weiterhin verwenden, wenn dies deaktiviert ist.

# semantic i18n key (#2542)
settings-updates-current-version = Aktuelle Version

# semantic i18n key (#2542)
settings-updates-never = Nie

# semantic i18n key (#2542)
settings-updates-check-now = Jetzt prüfen

# semantic i18n key (#2542)
settings-updates-view-release-notes = Versionshinweise anzeigen

# semantic i18n key (#2542)
settings-updates-not-checked-yet = Noch nicht geprüft.

# semantic i18n key (#2542)
settings-versions-subtitle = Komponentenversionen und Update-Verfügbarkeit

# semantic i18n key (#2542)
settings-versions-loading = Versionsinformationen werden geladen...

# semantic i18n key (#2542)
settings-ledger-description = Jede Terminal- und Browseraktion mit Einwilligungsentscheidung, Ergebnis und Screenshot-Pfad.

# semantic i18n key (#2542)
settings-ledger-actions-title = Aktionsprotokoll

# semantic i18n key (#2542)
settings-ledger-tab-terminal = Terminal

# semantic i18n key (#2542)
settings-ledger-tab-browser = Browser

# semantic i18n key (#2542)
settings-ledger-tab-budgets = Budgets

# semantic i18n key (#2542)
settings-ledger-tab-ttft = TTFT

# semantic i18n key (#2542)
settings-integrations-subtitle = Verbinden Sie externe Dienste und verwalten Sie den API-Zugriff

# semantic i18n key (#2542)
settings-open-integrations = Integrationen öffnen

# semantic i18n key (#2542)
settings-personal-access-tokens = Persönliche Zugriffstoken

# semantic i18n key (#2542)
settings-personal-tokens-desc = Token, die Sie erstellen, um die API in Ihrem Namen aufzurufen (<code>gb_…</code>). Modellanbieter-Schlüssel befinden sich in der App Integrationen.

# semantic i18n key (#2542)
settings-no-api-keys = Noch keine API-Schlüssel erstellt

# semantic i18n key (#2542)
settings-webhooks-title = Webhooks

# semantic i18n key (#2542)
settings-no-webhooks = Keine Webhooks konfiguriert

# semantic i18n key (#2542)
settings-full-catalog = Vollständiger Katalog

# semantic i18n key (#2542)
settings-loading-mcp-servers = MCP-Server werden geladen

# semantic i18n key (#2542)
settings-agent-skills = Agenten-Fähigkeiten

# semantic i18n key (#2542)
settings-import-skill = Fähigkeit importieren

# semantic i18n key (#2542)
settings-loading-skills = Fähigkeiten werden geladen

# semantic i18n key (#2542)
settings-ai-accounts-subtitle = Claude-Code- und ChatGPT-Plan-Abonnements gelten pro Benutzer. Anmeldedaten bleiben in Ihrer Agenten-VM oder im lokalen Tresor; hier werden nur Status und Anzeigemetadaten gespeichert.

# semantic i18n key (#2542)
settings-subscription-accounts = Abonnementkonten

# semantic i18n key (#2542)
settings-ai-accounts-desc = Verbinden Sie ein Konto und weisen Sie es einem Vibe-Agententyp zu

# semantic i18n key (#2542)
settings-loading-ai-accounts = KI-Konten werden geladen…

# Per-agent model toggles and "use in chat" (#3260)
settings-ai-accounts-models-hint = Verbundene Agenten listen die Modelle, die im Chat-Menü erscheinen.
settings-ai-models-title = Modelle im Chat-Menü
settings-ai-models-tip = Schalte die Modelle dieses Agenten ein, die im Chat-Menü erscheinen sollen.
settings-ai-models-count = { $on } von { $total } an
settings-ai-models-agent-default = Standard des Agenten
settings-ai-models-default-chip = Standard
settings-ai-models-loading = Modelle des Agenten werden gelesen…
settings-ai-models-empty = Der Agent hat keine Modelle gemeldet.
settings-ai-models-read-failed = Die Modelle des Agenten konnten nicht gelesen werden:
settings-ai-models-saving = Wird gespeichert…
settings-ai-models-saved = Gespeichert.
settings-ai-models-save-failed = Speichern nicht möglich:
settings-ai-models-not-linked = Mit diesem Agenten ist noch kein Konto verbunden. Verbinden Sie es oben, dann erscheinen seine Modelle hier.
settings-ai-models-off-hint = Ein ausgeschaltetes Modell verschwindet aus dem Chat-Menü; eine Unterhaltung, die es noch gewählt hat, wird als ausgeschaltet abgelehnt und verweist auf dieses Panel.
settings-ai-models-preview-title = Modelle dieses Agenten
settings-ai-models-preview-tip = Verbinde das Konto oben, um zu wählen, welche dieser Modelle im Chat-Menü erscheinen.
settings-ai-models-preview-hint = Vorerst nur lesbar: das Chat-Menü listet nur Modelle eines verbundenen Agenten. Dies sind die Modelle, die er anbietet, sobald du das Konto oben verbindest.
settings-ai-use-chat = Im Chat verwenden
settings-ai-use-chat-done = Im Chat in Verwendung: Neue Unterhaltungen starten mit diesem Agenten, und der Agent-Schalter wird eingeschaltet.
settings-ai-use-chat-failed = Das Chat-Modell konnte nicht gesetzt werden:
settings-ai-use-for-vibe = Für Vibe verwenden
settings-ai-status-linked = Verbunden
settings-ai-status-connecting = Verbinden…
settings-ai-status-expired = Abgelaufen
settings-ai-status-error = Verbindung fehlgeschlagen
settings-ai-status-off = Nicht verbunden
settings-ai-no-providers = In dieser Version sind keine KI-Kontenanbieter verfügbar.
settings-ai-unavailable = KI-Konten nicht verfügbar:
settings-ai-none-connected = Es ist noch kein Abonnementkonto verbunden.
settings-ai-connect-starting = Anmeldung wird gestartet…
settings-ai-code-message = Code: { $code } — öffne die URL und gib diesen Code im Browser ein.
settings-ai-pair-code = Pairing-Code: { $code } — öffne die General-Bots-Browsererweiterung → Free AI Router und gib ihn dort ein.
settings-ai-code-placeholder = Autorisierungscode einfügen
settings-ai-submit-code = Code senden
settings-ai-no-active-bot = Kein aktiver Bot; öffne zuerst einen Bot.
settings-ai-vibe-assigned = { $provider } dem Vibe-Slot { $agent } zugewiesen ({ $model }).
settings-ai-desc-claude = Führt die Claude-Code-CLI in der VM deines Agenten aus; die Anmeldedaten verlassen sie nie.
settings-ai-desc-chatgpt = Nutzt deinen ChatGPT-Plan über die lokale OAuth-Schleife; das Token liegt in Vault.
settings-ai-desc-codex = Abonnement-Ablauf der Codex-CLI (Einrichtung läuft).
settings-ai-desc-antigravity = Antigravity-Kontoablauf (Einrichtung läuft).
settings-ai-desc-free = Nutzt kostenlose KI-Anbieter über die General-Bots-Browsererweiterung; die Zugangsdaten bleiben in deinem Browser.
settings-ai-desc-generic = KI-Kontoabonnement.
settings-ai-vibe-reasoning = Reasoning
settings-ai-vibe-agentic = Agentisch
settings-ai-vibe-fast = Schnell

# semantic i18n key (#2542)
settings-vibe-subtitle = Weisen Sie jedem Vibe-Agententyp einen LLM-Anbieter zu. Anbieter werden in Integrationen → Modellanbieter (BYOK) oder im Cloud-Store definiert.

# semantic i18n key (#2542)
settings-agent-llm-providers = LLM-Anbieter des Agenten

# semantic i18n key (#2542)
settings-agent-llm-providers-desc = Jeder Agententyp leitet seine Ausführungen an den hier für diesen Zweig ausgewählten Anbieter weiter

# semantic i18n key (#2542)
settings-loading-agent-providers = Agentenanbieter werden geladen…

# semantic i18n key (#2542)
settings-privacy-subtitle = Verwalten Sie Ihre Daten- und Datenschutzeinstellungen

# semantic i18n key (#2542)
settings-privacy-preferences = Datenschutzeinstellungen

# semantic i18n key (#2542)
settings-profile-visibility = Profilsichtbarkeit

# semantic i18n key (#2542)
settings-profile-visibility-desc = Wer Ihr Profil sehen kann

# semantic i18n key (#2542)
settings-contacts-only = Nur Kontakte

# semantic i18n key (#2542)
settings-online-status = Online-Status

# semantic i18n key (#2542)
settings-online-status-desc = Anzeigen, wenn Sie online sind

# semantic i18n key (#2542)
settings-read-receipts = Lesebestätigungen

# semantic i18n key (#2542)
settings-read-receipts-desc = Anderen mitteilen, wenn Sie Nachrichten gelesen haben

# semantic i18n key (#2542)
settings-your-data = Ihre Daten

# semantic i18n key (#2542)
settings-export-data = Daten exportieren

# semantic i18n key (#2542)
settings-export-data-desc = Laden Sie alle Ihre Daten in einem portablen Format herunter

# semantic i18n key (#2542)
settings-delete-account-title = Ihr Konto und alle zugehörigen Daten dauerhaft löschen

# semantic i18n key (#2542)
settings-delete-my-account = Mein Konto löschen

# semantic i18n key (#2542)
settings-memory-subtitle = Was sich der Assistent über Sie über Gespräche hinweg merkt

# semantic i18n key (#2542)
settings-remembered-facts = Gemerkte Fakten

# semantic i18n key (#2542)
settings-memory-facts-desc = Diese Fakten werden mit jeder Nachricht gesendet, damit Antworten zwischen Gesprächen konsistent bleiben. Entfernen Sie alles, was der Assistent nicht mehr verwenden soll.

# semantic i18n key (#2542)
settings-memory-all-scopes = Alle Bereiche

# semantic i18n key (#2542)
settings-memory-global-all-bots = Global (alle Bots)

# semantic i18n key (#2542)
settings-memory-bot-specific = Bot-spezifisch

# semantic i18n key (#2542)
settings-default-scope = Standard

# semantic i18n key (#2542)
settings-manage-memories = Erinnerungen verwalten

# semantic i18n key (#2542)
settings-manage-memories-desc = Erinnerungen werden vom Assistenten erstellt. Bearbeiten oder entfernen Sie sie hier.

# semantic i18n key (#2542)
settings-no-plan-info = Diese Bereitstellung verwaltet keine Tarifinformationen.

# semantic i18n key (#2542)
settings-manage-plan-on-cloud = Tarif in der Cloud verwalten

# semantic i18n key (#2542)
settings-add-method = Methode hinzufügen

# semantic i18n key (#2542)
settings-no-payment-method = Keine Zahlungsmethode hinterlegt.

# semantic i18n key (#2542)
settings-add-method-on-cloud = Methode in der Cloud hinzufügen

# semantic i18n key (#2542)
settings-no-invoices = Keine Rechnungen für dieses Konto.

# semantic i18n key (#2542)
settings-view-invoices-on-cloud = Rechnungen in der Cloud anzeigen

# semantic i18n key (#2542)
settings-skills-placeholder =
    Fügen Sie ein SKILL.md-Paket ein:
    ---
    name: deploy-check
    description: Überprüfen Sie ein Deployment vor der Ankündigung
    ---
    1. …
settings-memory-search-placeholder = Erinnerungen suchen…
settings-notification-recipient-placeholder = sie@beispiel.com

# semantic i18n key (#2542)
settings-profile-placeholder-display-name = Max Mustermann
settings-profile-placeholder-username = maxmustermann
settings-profile-placeholder-email = max@beispiel.com
settings-profile-placeholder-public-display-name = Ihr Name
settings-profile-placeholder-public-bio = Eine kurze Beschreibung, die in Ihrem öffentlichen Profil sichtbar ist...
settings-profile-placeholder-phone = +49 170 0000000
settings-profile-placeholder-location = Stadt, Land
settings-profile-placeholder-website = https://beispiel.com

# semantic i18n key (#2542)
settings-placeholder-dns-hostname = meinbot.beispiel.com
settings-placeholder-dns-target = 192.168.1.1 oder ziel.domain.com
settings-placeholder-api-key-name = Produktionsschlüssel
settings-placeholder-api-key-scopes = user, admin
settings-placeholder-api-key-expiry = 90
settings-placeholder-webhook-url = https://beispiel.com/hooks/gb
settings-placeholder-webhook-events = user.created, order.completed
os-update-channel = Channel
os-update-size = Download size
os-update-usb = Install from USB stick
os-update-slot = Active slot: {slot} · channel: {channel} · rollback: {rollback}
weba-title = Site Builder
weba-subtitle = Publish pages with forms to the XRM
weba-site-name = Site name
weba-slug = Slug
weba-create = Create site
weba-refresh = Refresh
weba-domain = Custom domain
weba-domain-save = Set domain
weba-campaign = Campaign link
weba-campaign-save = Create link
weba-publish = Publish
weba-unpublish = Unpublish
weba-preview = Preview
weba-domain-pending = Domain verification pending: 
weba-campaign-created = Campaign link: 
weba-created = Site created: 
weba-published = Site published.
weba-unpublished = Site unpublished.
weba-error = Could not load sites: 
weba-submissions-count = Übermittlungen: 
weba-submissions-campaign = Kampagne: 
theme-high-contrast = Hoher Kontrast
theme-load-failed-title = Theme unverändert
theme-load-failed-body = Das Theme "{ $theme }" konnte nicht geladen werden. Das vorherige Theme wurde beibehalten.
theme-updated = Theme aktualisiert

# Shell switching (assistant / windowed suite)
settings-shell-assistant = Assistentenmodus
settings-shell-assistant-desc = Zurück zur Chat-first-Assistentenoberfläche. Ihre Gespräche bleiben hier.
settings-shell-assistant-open = Assistenten öffnen

# Settings → Usage & limits (.ftl keys added for the Settings port)
eng-short-local = Local
eng-short-free = Kostenlos
eng-short-own-key = Eigener Schlüssel
eng-short-acp = Abonnement
eng-group-local = Lokale Modelle
eng-group-free = Kostenloses Modell
eng-group-own-key = Eigene Schlüssel
eng-group-acp = Abonnements
eng-detail-acp = Abonnement-Agent
settings-limits = Nutzung & Limits
lim-title = Nutzung & Limits
lim-subtitle = Wie viel jeder Motor nutzen kann.
lim-intro = Jeder Motortyp hat ein anderes Limit: das Abonnement-Kontingent, die Ausgaben Ihres Schlüssels, das Limit des kostenlosen Dienstes oder die Kapazität dieses Computers.
lim-engine-types = Motortypen
lim-refresh = Aktualisieren
lim-refresh-tip = Limits jetzt erneut lesen
lim-updated = Aktualisiert um
lim-refreshing = Aktualisierung…
lim-refresh-fail = Jetzt konnte nicht aktualisiert werden.
lim-loading = Limits werden geladen…
lim-unavailable = Dieser Server stellt keine Nutzungslimits bereit.
lim-load-fail = Limits konnten nicht geladen werden: %e
lim-no-data = Dieser Motor hat noch keine Limits gemeldet.
lim-none-acp = Der Agent hat das Abonnement-Kontingent nicht gemeldet. Prüfen Sie das Agentenkonto.
lim-none-key = Der Anbieter meldet die Ausgaben des Schlüssels nicht. Prüfen Sie das Anbieter-Dashboard.
lim-none-free = Der kostenlose Dienst legt sein Kontingent fest, meldet es aber nicht.
lim-none-local = Das lokale Modell hat kein Nutzungskontingent. Das Limit ist die Kapazität dieses Computers.
lim-local-capacity-live = Generierungsslots: { $slots }; aktiv: { $active }; wartend: { $interactive } interaktiv und { $agent } im Hintergrund; durchschnittliche Wartezeit: { $wait } ms.
lim-w-5h = 5-Stunden-Fenster
lim-w-weekly = Wöchentliches Limit
lim-w-daily = Tägliches Limit
lim-w-requests = Anfragen
lim-w-tokens = Tokens
lim-w-input = Eingabe-Tokens
lim-w-output = Ausgabe-Tokens
lim-w-plan = Abonnement-Kontingent
lim-within = Innerhalb des Limits
lim-close = Nahe am Limit
lim-full = Kontingent aufgebraucht
lim-left = %n von %t übrig
lim-remaining = %n übrig
lim-limit = Limit %n
lim-renew = ERNEUERT %s
lim-renews-midnight = ERNEUERT UM MITTERNACHT
lim-renews-today = ERNEUERT UM %s

# #3099 — learned skills (agent-authored badge, review, accept)
settings-skills-unavailable = Fähigkeiten nicht verfügbar
settings-skills-unavailable-hint = Der Quellen-Dienst hat nicht geantwortet.
settings-skills-load-failed = Fähigkeiten konnten nicht geladen werden: { $error }
settings-skills-empty = Keine Fähigkeiten installiert
settings-skills-empty-hint = Füge oben ein SKILL.md-Paket ein, um diesem Bot eine wiederverwendbare Prozedur beizubringen.
settings-skills-count = { $installed } Fähigkeiten installiert, { $learned } aus Läufen gelernt
settings-skills-paste-first = Füge zuerst ein SKILL.md-Dokument ein
settings-skills-importing = Importieren…
settings-skills-imported = { $name } importiert
settings-skills-import-failed = Import fehlgeschlagen: { $error }
settings-skill-agent-authored = Vom Agenten verfasst
settings-skill-run = Aus Lauf { $run } gelernt
settings-skill-version = Version { $version }
settings-skill-review = Prüfen
settings-skill-review-title = Gelernte Fähigkeit prüfen
settings-skill-draft = Dokument der gelernten Fähigkeit
settings-skill-diff-summary = { $added } hinzugefügt, { $removed } entfernt
settings-skill-diff-truncated = … { $count } weitere Zeilen
settings-skill-accept = Änderungen übernehmen
settings-skill-accepted = { $name } als Version { $version } übernommen
settings-skill-accept-failed = Prüfung konnte nicht übernommen werden: { $error }
settings-skill-enabled = Aktiviert
settings-skill-disabled = Deaktiviert
settings-skill-enable = Aktivieren
settings-skill-disable = Deaktivieren
settings-skill-remove = Entfernen
settings-skill-delete = Löschen
settings-skill-remove-confirm = Fähigkeit { $name } löschen? Das kann nicht rückgängig gemacht werden.
settings-skill-confirm-title = Bestätigen
settings-skill-removed = Fähigkeit { $name } entfernt
settings-skill-remove-failed = Entfernen der Fähigkeit fehlgeschlagen: { $error }
settings-skill-update-failed = Aktualisieren der Fähigkeit fehlgeschlagen: { $error }
settings-skill-close = Schließen

# Local inference engine card (#3087) — install, verify and reinstall the
# engine that runs on-device models, ported from the gblite shell.
settings-engine-title = Lokale Engine
settings-engine-checking = Wird geprüft…
settings-engine-loading = Die lokale Engine wird geprüft…
settings-engine-state-not-installed = Nicht installiert
settings-engine-state-installing = Wird installiert
settings-engine-state-updating = Wird aktualisiert
settings-engine-state-running = Läuft
settings-engine-state-stopped = Installiert, gestoppt
settings-engine-state-damaged = Dateien geändert
settings-engine-state-update = Update verfügbar
settings-engine-state-stalled = Kein Fortschritt
settings-engine-state-failed = Installation fehlgeschlagen
settings-engine-needed = Wird benötigt, um Modelle auf diesem Rechner auszuführen. Download von etwa { $size } von { $host }.
settings-engine-install = Lokale Engine installieren
settings-engine-reinstall = Lokale Engine neu installieren
settings-engine-update = Lokale Engine aktualisieren
settings-engine-verify = Dateien prüfen
settings-engine-verifying = Die Dateien der Engine werden geprüft…
settings-engine-verified = Die Dateien der Engine stimmen mit der Installation überein.
settings-engine-verified-recorded = Die Dateien der Engine wurden als Basis für künftige Prüfungen aufgezeichnet.
settings-engine-build = Engine-Version: { $build }
settings-engine-update-hint = Eine neuere Version der Engine ist verfügbar ({ $build }). Neuere Modelle öffnen nur damit. Download von etwa { $size } von { $host }.
settings-engine-damaged-hint = Die Dateien der Engine haben sich seit der Installation geändert. Installiere sie neu, um lokale Modelle zu nutzen.
settings-engine-progress = { $stage } · { $elapsed }
settings-engine-stalled-hint = Die Installation wurde nach { $elapsed } nicht abgeschlossen. Sie läuft möglicherweise im Hintergrund weiter; lade die Seite neu, um es zu prüfen.
settings-engine-started = Die Installation wurde gestartet. Sie läuft weiter, auch wenn du diese Seite verlässt.
settings-engine-blocked-running = Es läuft bereits eine Installation. Warte, bis sie abgeschlossen ist.
settings-engine-blocked-disk = Nicht genug Speicherplatz: mindestens 500 MB werden benötigt.
settings-engine-blocked = Die Installation kann nicht starten: { $reason }
settings-engine-start-failed = Die Installation konnte nicht starten ({ $code }).
settings-engine-confirm = Etwa { $size } von { $host } herunterladen und die lokale Engine installieren? Modelle auf diesem Rechner laufen ohne sie nicht.
settings-engine-confirm-update = Etwa { $size } von { $host } herunterladen und die lokale Engine ersetzen? Das verwendete Modell stoppt während des Wechsels. Wenn die neue Engine fehlschlägt, wird die vorherige wiederhergestellt.
settings-engine-confirm-title = Lokale Engine
settings-engine-fail-in-use = Die verwendete Engine konnte für den Wechsel nicht gestoppt werden. Schließe andere Programme, die das lokale Modell nutzen, und versuche es erneut.
settings-engine-fail-download = Der Download der neuen Engine ist fehlgeschlagen. Die vorherige Engine bleibt installiert.
settings-engine-fail-new = Die neue Engine konnte das verwendete Modell nicht starten. Die vorherige Engine wurde wiederhergestellt.
settings-engine-fail-install = Die lokale Engine konnte nicht installiert werden. Prüfe die Internetverbindung und versuche es erneut.
settings-engine-fail-integrity = Die Dateien der Engine haben sich seit der Installation geändert, daher wurde sie nicht gestartet. Installiere die lokale Engine neu.
settings-engine-fail-generic = Die Installation der Engine ist fehlgeschlagen.
settings-engine-fail-reason = Letzter Versuch: { $reason }
settings-engine-fail-not-installed = Die lokale Engine ist noch nicht installiert.
settings-engine-fail-already = Die lokale Engine ist bereits installiert.
settings-engine-load-failed = Der Status der lokalen Engine konnte nicht gelesen werden: { $error }
settings-engine-stage-stopping = Die verwendete Engine wird gestoppt…
settings-engine-stage-downloading = Die Engine wird heruntergeladen und installiert…
settings-engine-stage-starting = Das Modell wird mit der neuen Engine gestartet…
settings-engine-stopped-hint = Installiert. Sie startet, wenn du ein Modell auf diesem Rechner wählst.
settings-engine-running-hint = Die Engine läuft.

# Starting the chosen local model from the engine card (#3087) — the
# failure sentence names the code a refused start answers with.
settings-engine-start = Lokales Modell starten
settings-engine-start-again = Lokales Modell erneut starten
settings-engine-starting = Lokales Modell wird gestartet…
settings-engine-start-ok = Das lokale Modell läuft.
settings-engine-model-failed = Das lokale Modell konnte nicht starten.
settings-engine-start-too-old = Die Engine ist älter als dieses Modell. Aktualisiere die lokale Engine und starte sie erneut.
settings-engine-start-memory = Für dieses Modell ist nicht genug Arbeitsspeicher frei. Wähle auf dieser Seite ein kleineres.
settings-engine-start-missing = Die Modelldatei fehlt auf diesem Computer. Lade sie erneut herunter und starte sie.
settings-engine-start-no-model = Wähle zuerst ein Modell von diesem Computer und starte es dann.
settings-engine-loaded = Geladenes Modell: { $model }
settings-oda-activated = { $model } ist das Modell dieses Computers und läuft.
settings-oda-activated-restart = { $model } ist das Modell dieses Computers. Starte die Anwendung neu, um es zu nutzen.
settings-oda-activate-failed = Das Modell konnte nicht aktiviert werden. { $reason }
settings-oda-confirm-switch = Modell dieses Computers wechseln? Die Engine startet jetzt mit dem neuen Modell neu.
settings-sandbox-backends = Verfügbare Kommando-Backends
settings-sandbox-saving = Sitzungs-Backend wird gespeichert…

# #3246 — Vibe limits: the branch policy record (cap / run timeout / price)
# and the per-project run limits the Settings → Vibe panel edits.
settings-vibe-limits-title = Vibe-Limits
settings-vibe-limits-desc = Wie viele Projekte ein Zweig behält, wie lange ein Lauf dauern darf und der Preis eines Modells, das in der Preistabelle fehlt. Gespeichert im Zweigdatensatz, nicht in der Umgebung.
settings-vibe-limits-cap = Projekte je Typ
settings-vibe-limits-cap-desc = Wie viele Projekte eines Typs dieser Zweig behalten darf.
settings-vibe-limits-timeout = Laufzeitlimit (Sekunden)
settings-vibe-limits-timeout-desc = Harte Obergrenze für einen Agentenlauf.
settings-vibe-limits-price = Preis pro 1 Mio. Token
settings-vibe-limits-price-desc = Wird für ein Modell ohne Preis in der Tabelle verwendet.
settings-vibe-limits-range-cap = zwischen 1 und 100
settings-vibe-limits-range-timeout = zwischen 30 und 86400 Sekunden (24 Stunden)
settings-vibe-limits-range-price = null oder mehr
settings-vibe-limits-ceiling = Erlaubt: { $range }
settings-vibe-limits-number = Geben Sie eine Zahl für { $field } ein.
settings-vibe-limits-out-of-range = { $field } muss { $range } sein.
settings-vibe-limits-save = Limits des Zweigs speichern
settings-vibe-limits-saving = Wird gespeichert…
settings-vibe-limits-saved = Limits des Zweigs gespeichert.
settings-vibe-limits-save-fail = Limits konnten nicht gespeichert werden: { $error }
settings-vibe-limits-admin-only = Nur ein Organisationsadministrator kann die Limits des Zweigs ändern.
settings-vibe-limits-forbidden = Sie dürfen diese Limits weder einsehen noch ändern.
settings-vibe-limits-loading = Vibe-Limits werden geladen…
settings-vibe-limits-load-fail = Vibe-Limits konnten nicht geladen werden: { $error }
settings-vibe-limits-no-branch = Noch kein Vibe-Projekt, daher zeigen die Limits des Zweigs die Codewerte. Legen Sie ein Projekt an, um sie zu bearbeiten.
settings-vibe-limits-project-title = Projekt-Limits
settings-vibe-limits-project-desc = Überschreibungen je Projekt für Laufzeit und Preis. Die Projektgrenze gehört zum Zweig.
settings-vibe-limits-project = Projekt
settings-vibe-limits-project-none = Noch keine Projekte
settings-vibe-limits-project-save = Projekt-Limits speichern
settings-vibe-limits-project-saved = Projekt-Limits gespeichert.

# Assistant › Account and password surface (#3293).
# The assistant settings pages paint Portuguese/English text; the shell maps
# the English value back to one of these keys (A.settingsKeyFor, in
# botui/ui/suite/assistant/modules/01_state.js) so the surface reads in all
# ten locales. Keep the English value identical to the string in
# 09d_settings_profile.js: the index matches by exact text.
settings-account-title = Konto
settings-account-subtitle = Wer nutzt den Assistenten?
settings-account-appearance = So erscheinen Sie im Chat
settings-account-name-placeholder = Wie dürfen wir Sie nennen?
settings-account-avatar-colour = Avatarfarbe
settings-account-preview = Vorschau
settings-account-preview-message = Fassen Sie diesen Brief in drei Punkten zusammen.
settings-account-name = Name
settings-account-email = E-Mail
settings-account-access = Zugang
settings-account-created = Beim ersten Start dieses Computers erstellt
settings-account-save-fail = Ihr Profil konnte nicht gespeichert werden.
settings-account-role-user = Benutzer
settings-account-swatch-graphite = Graphit
settings-account-swatch-accent = Akzent
settings-password-change = Passwort ändern
settings-password-current = Aktuelles Passwort
settings-password-new = Neues Passwort
settings-password-confirm = Neues Passwort bestätigen
settings-password-hint = Mindestens 8 Zeichen, mit Großbuchstaben, Kleinbuchstaben, einer Zahl und einem Symbol. Andere Sitzungen werden abgemeldet.
settings-password-show = Passwörter anzeigen
settings-password-changed = Passwort geändert. Verwenden Sie beim nächsten Anmelden das neue Passwort.
settings-password-changed-mailboxes = Passwort für die Anmeldung und { $count } Postfach/Postfächer aktualisiert.
settings-password-error-too-short = Das neue Passwort braucht mindestens 8 Zeichen.
settings-password-error-too-long = Das neue Passwort darf höchstens 128 Zeichen haben.
settings-password-error-needs-lowercase = Das neue Passwort braucht einen Kleinbuchstaben.
settings-password-error-needs-uppercase = Das neue Passwort braucht einen Großbuchstaben.
settings-password-error-needs-digit = Das neue Passwort braucht eine Zahl.
settings-password-error-needs-symbol = Das neue Passwort braucht ein Symbol, etwa ! oder #.
settings-password-error-unchanged = Das neue Passwort muss sich vom aktuellen unterscheiden.
settings-password-error-current-wrong = Das aktuelle Passwort ist nicht korrekt.
settings-password-error-refused = Der Verzeichnisdienst hat dieses Passwort abgelehnt. Wählen Sie ein anderes.
settings-password-error-directory-unavailable = Der Passwortdienst ist gerade nicht verfügbar. Versuchen Sie es gleich noch einmal.
settings-password-error-not-saved = Das neue Passwort konnte nicht gespeichert werden.
settings-password-error-mismatch = Das neue Passwort und seine Bestätigung stimmen nicht überein.
settings-password-error-generic = Das Passwort konnte nicht geändert werden. Versuchen Sie es erneut.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
settings-profile-saved = Profil aktualisiert

# Hardcoded UI strings moved to the catalogue (#i18n gate)
settings-theme-default = default
error-save-failed = Änderungen konnten nicht gespeichert werden.
settings-ai-pair-qr-alt = Pairing-QR-Code
settings-ai-pair-open = Pairing-Seite öffnen
settings-ai-pair-expires = Code läuft in { $minutes } Minuten ab.
settings-pair-device-title = Ein Gerät koppeln
settings-pair-device-desc = Erzeuge einen QR-Code oder kurzen Code, um dich auf einem anderen Gerät ohne Passworteingabe anzumelden.
settings-pair-device-action-title = Auf einem anderen Gerät anmelden
settings-pair-device-action-desc = Öffne auf diesem Gerät die Anmeldeseite und scanne den QR-Code oder gib den Code unten ein.
settings-pair-device-start = Code erzeugen
settings-pair-device-regenerate = Neuen Code erzeugen
settings-pair-device-code-label = Pairing-Code
settings-pair-device-open = Pairing-Seite öffnen
settings-pair-device-expires = Code läuft in { $minutes } Minuten ab.
settings-pair-device-expired = Dieser Code ist abgelaufen. Erzeuge einen neuen.
settings-pair-device-inactive = Dieser Code ist nicht mehr aktiv. Prüfen Sie das andere Gerät.
settings-pair-device-claimed = Gerät gekoppelt. Das andere Gerät ist jetzt angemeldet.
settings-pair-device-error = Pairing-Code konnte nicht erzeugt werden: { $error }
settings-pair-device-unavailable = Die Kopplung ist derzeit nicht verfügbar.
settings-pair-device-qr-alt = QR-Code zum Koppeln eines Geräts
settings-pair-device-cancel = Anfrage abbrechen
settings-pair-device-approved = Anfrage bestätigt. Warte auf das andere Gerät.
settings-pair-device-denied = Kopplungsanfrage abgelehnt.
settings-pair-device-cancelled = Kopplungsanfrage abgebrochen.
settings-pair-device-request-device = Anfragendes Gerät: { $device }
settings-pair-device-purpose = Zweck: { $purpose }

# Settings MVP: app permissions, directory policy, account preferences (#4773)
settings-app-permissions-title = App-Berechtigungen
settings-app-permissions-subtitle = Apps, in denen der Assistent ohne erneute Rückfrage handeln darf. Widerrufen Sie eine Berechtigung, um beim nächsten Mal wieder eine Genehmigung zu verlangen.
settings-app-permissions-list-title = Erteilte Berechtigungen
settings-app-permissions-hint = Durch das Widerrufen wird die gespeicherte Berechtigung entfernt; die nächste Aktion fragt erneut nach Zustimmung.
settings-app-permissions-loading = App-Berechtigungen werden geladen…
settings-app-permissions-scope-always = Immer
settings-app-permissions-scope-run = Dieser Lauf
settings-app-permissions-scope-workspace = Dieser Arbeitsbereich
settings-app-permissions-scope-conversation = Diese Unterhaltung
settings-app-permissions-revoked-status = Widerrufen
settings-app-permissions-active = Aktiv
settings-app-permissions-expired = Abgelaufen
settings-app-permissions-no-expiry = Kein Ablauf
settings-app-permissions-expires = Läuft ab am {date}
settings-app-permissions-empty = Für Ihr Konto sind keine App-Berechtigungen gespeichert.
settings-app-permissions-scope = Umfang
settings-app-permissions-revoke = Widerrufen
settings-app-permissions-denied = Sie haben keine Berechtigung, App-Berechtigungen anzuzeigen.
settings-app-permissions-sign-in = Melden Sie sich erneut an, um App-Berechtigungen zu verwalten.
settings-app-permissions-error = App-Berechtigungen sind derzeit nicht verfügbar. Versuchen Sie es erneut.
settings-app-permissions-revoking = Berechtigung wird widerrufen…
settings-app-permissions-revoked = Berechtigung widerrufen. Die nächste Aktion fragt erneut nach Zustimmung.
settings-app-permissions-not-found = Diese Berechtigung ist bereits entfernt.
settings-app-permissions-revoke-failed = Die Berechtigung konnte nicht widerrufen werden. Versuchen Sie es erneut.
settings-directory-policy-title = Verzeichnisrichtlinie
settings-directory-policy-subtitle = Vom Identitätsverzeichnis angewandte Passwortregeln und aktuell geltende MFA-Richtlinie.
settings-directory-policy-open-directory = Verzeichniskonsole öffnen
settings-directory-policy-password-title = Passwortrichtlinie
settings-directory-policy-password-desc = Beim Speichern werden diese Regeln an das Identitätsverzeichnis übertragen und bei der nächsten Passwortvergabe verwendet.
settings-directory-policy-min-length = Mindestlänge
settings-directory-policy-max-length = Maximale Länge
settings-directory-policy-require-lowercase = Kleinbuchstaben verlangen
settings-directory-policy-require-uppercase = Großbuchstaben verlangen
settings-directory-policy-require-digit = Zahl verlangen
settings-directory-policy-require-symbol = Symbol verlangen
settings-directory-policy-max-length-note = Das Verzeichnis hat kein Feld für die maximale Länge; das Maximum setzt General Bots beim Setzen eines Passworts durch.
settings-directory-policy-save = Passwortrichtlinie speichern
settings-directory-policy-mfa-title = Mehrfaktorauthentifizierung
settings-directory-policy-mfa-desc = Die wirksame MFA-Richtlinie aus der Anmelderichtlinie des Verzeichnisses.
settings-directory-policy-loading = Verzeichnisrichtlinie wird geladen…
settings-directory-policy-mfa-note = MFA ist hier bewusst schreibgeschützt: Eine Erzwingung, bevor Konten einen Faktor einrichten, kann sie aussperren. Ändern Sie dies in der Verzeichniskonsole.
settings-directory-policy-unavailable = Die MFA-Richtlinie des Verzeichnisses ist nicht verfügbar.
settings-directory-policy-yes = Ja
settings-directory-policy-no = Nein
settings-directory-policy-unknown = Unbekannt
settings-directory-policy-mfa-force = MFA erforderlich
settings-directory-policy-mfa-second = Zweite Faktoren
settings-directory-policy-mfa-multi = Mehrere Faktoren
settings-directory-policy-source-directory = Verzeichnisrichtlinie
settings-directory-policy-source-local = Lokale Standardwerte (Verzeichnis nicht verfügbar)
settings-directory-policy-source-unavailable = Nicht verfügbar
settings-directory-policy-denied = Für die Verzeichnisrichtlinie ist Administratorzugriff erforderlich.
settings-directory-policy-sign-in = Melden Sie sich erneut an, um die Verzeichnisrichtlinie anzuzeigen.
settings-directory-policy-load-failed = Die Verzeichnisrichtlinie konnte nicht geladen werden.
settings-directory-policy-invalid-min = Die Mindestlänge muss mindestens 8 betragen.
settings-directory-policy-invalid-max = Die maximale Länge muss zwischen dem Minimum und 128 liegen.
settings-directory-policy-invalid-classes = Verlangen Sie mindestens eine Zeichenklasse.
settings-directory-policy-saving = Passwortrichtlinie wird gespeichert…
settings-directory-policy-saved = Passwortrichtlinie gespeichert.
settings-directory-policy-invalid = Das Verzeichnis hat diese Regeln abgelehnt. Prüfen Sie die Werte und versuchen Sie es erneut.
settings-directory-policy-save-failed = Die Passwortrichtlinie konnte nicht gespeichert werden. Versuchen Sie es erneut.
settings-preferences-saved = In Ihrem Konto gespeichert.
settings-preferences-save-failed = Ihre Einstellungen konnten nicht gespeichert werden. Versuchen Sie es erneut.
settings-preferences-load-failed = Gespeicherte Einstellungen konnten nicht geladen werden; die Auswahl dieses Browsers bleibt erhalten.

# #4638 — paired device revocation in Settings → Security.
settings-pair-device-list-title = Gekoppelte Geräte
settings-pair-device-list-empty = Keine gekoppelten Geräte.
settings-pair-device-unknown = Unbekanntes Gerät
settings-pair-device-purpose-login = Browser-Anmeldung
settings-pair-device-purpose-free-ai = Kostenloser KI-Router
settings-pair-device-last-seen = Zuletzt gesehen: { $time }
settings-pair-device-revoke = Widerrufen
settings-pair-device-revoked = Gerät widerrufen.
settings-pair-device-load-failed = Gekoppelte Geräte konnten nicht geladen werden.

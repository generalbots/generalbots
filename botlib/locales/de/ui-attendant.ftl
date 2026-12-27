# =============================================================================
# General Bots — de — Attendant (support queue)
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# =============================================================================
# ATTENDANT / XRM SCREENS
# =============================================================================
# -----------------------------------------------------------------------------
# XRM Disabled State
# -----------------------------------------------------------------------------
attendant-xrm-disabled = XRM-Funktionen nicht aktiviert
attendant-xrm-disabled-desc = Für die Attendant Console müssen XRM-Funktionen für diesen Bot aktiviert sein. Dadurch können menschliche Agenten vom Bot übertragene Gespräche empfangen und darauf reagieren.
attendant-xrm-enable-instruction = Um XRM-Funktionen zu aktivieren, fügen Sie diese Zeile zu Ihren Bots hinzu
attendant-xrm-config-file = config.csv
attendant-xrm-create-attendant = Dann erstellen Sie eine
attendant-xrm-attendant-file = attendant.csv
attendant-xrm-configure-team = Datei zum Konfigurieren Ihres Teams

# -----------------------------------------------------------------------------
# Queue Sidebar
# -----------------------------------------------------------------------------
attendant-title = Vermittlungskonsole
attendant-status-online = Online
attendant-status-busy = Beschäftigt
attendant-status-away = Weg
attendant-status-offline = Offline
attendant-status-ready = Online – Bereit für Gespräche
attendant-status-busy-msg = Beschäftigt – Gespräche führen
attendant-status-away-msg = Weg – Wir kommen bald wieder
attendant-status-offline-msg = Offline – Nicht verfügbar

# -----------------------------------------------------------------------------
# Queue Stats
# -----------------------------------------------------------------------------
attendant-waiting = Warten
attendant-active = Aktiv
attendant-resolved = Gelöst
attendant-mine = Meins

# -----------------------------------------------------------------------------
# Queue Filters
# -----------------------------------------------------------------------------
attendant-filter-all = Alle
attendant-filter-waiting = Warten
attendant-filter-mine = Meins
attendant-filter-priority = Priorität

# -----------------------------------------------------------------------------
# Conversation List
# -----------------------------------------------------------------------------
attendant-no-conversations = Keine Gespräche in der Warteschlange
attendant-new-conversations-appear = Neue Konversationen werden hier angezeigt
attendant-unread = Ungelesen
attendant-typing = tippen...
attendant-select-conversation = Wählen Sie eine Konversation aus
attendant-select-conversation-desc = Wählen Sie eine Konversation aus der Warteschlange aus, um mit der Beantwortung zu beginnen

# -----------------------------------------------------------------------------
# Channel Tags
# -----------------------------------------------------------------------------
attendant-channel-whatsapp = WhatsApp
attendant-channel-teams = Mannschaften
attendant-channel-instagram = Instagram
attendant-channel-web = Web
attendant-channel-telegram = Telegramm
attendant-channel-email = E-Mail

# -----------------------------------------------------------------------------
# Priority Tags
# -----------------------------------------------------------------------------
attendant-priority-urgent = Dringend
attendant-priority-high = Hoch
attendant-priority-normal = Normal

# -----------------------------------------------------------------------------
# Chat Area
# -----------------------------------------------------------------------------
attendant-message-placeholder = Geben Sie Ihre Nachricht ein...
attendant-send = Senden
attendant-attach-file = Datei anhängen
attendant-insert-emoji = Emoji einfügen
attendant-quick-responses = Schnelle Antworten
attendant-transfer = Übertragen
attendant-resolve = Lösen
attendant-more-actions = Weitere Aktionen

# -----------------------------------------------------------------------------
# Quick Responses
# -----------------------------------------------------------------------------
attendant-quick-greeting = Hallo! Wie kann ich Ihnen heute helfen?
attendant-quick-thanks = Vielen Dank für Ihre Geduld.
attendant-quick-checking = Lassen Sie mich das für Sie überprüfen.
attendant-quick-moment = Einen Moment bitte.

# -----------------------------------------------------------------------------
# Transfer Modal
# -----------------------------------------------------------------------------
attendant-transfer-title = Gespräch übertragen
attendant-transfer-to = Übertragen an
attendant-transfer-reason = Grund (optional)
attendant-transfer-reason-placeholder = Warum übertragen Sie dieses Gespräch?
attendant-transfer-cancel = Abbrechen
attendant-transfer-confirm = Übertragen

# -----------------------------------------------------------------------------
# AI Insights Sidebar
# -----------------------------------------------------------------------------
attendant-ai-insights = KI-Einblicke
attendant-ai-summary = Zusammenfassung des Gesprächs
attendant-ai-tips = Hinweise
attendant-ai-sentiment = Kundenstimmung
attendant-sentiment-positive = Positiv
attendant-sentiment-neutral = Neutral
attendant-sentiment-negative = Negativ
attendant-smart-replies = Intelligente Antworten
attendant-confidence = Vertrauen
attendant-source = Quelle

# -----------------------------------------------------------------------------
# Customer Details
# -----------------------------------------------------------------------------
attendant-customer-details = Kundendaten
attendant-customer-name = Name
attendant-customer-email = E-Mail
attendant-customer-phone = Telefon
attendant-customer-location = Standort
attendant-customer-tags = Schlagworte

# -----------------------------------------------------------------------------
# Conversation History
# -----------------------------------------------------------------------------
attendant-history = Geschichte
attendant-history-resolved = Gelöst
attendant-history-transferred = Übertragen
attendant-history-abandoned = Verlassen
attendant-view-history = Vollständigen Verlauf anzeigen

# -----------------------------------------------------------------------------
# Toast Messages
# -----------------------------------------------------------------------------
attendant-toast-transferred = Konversation erfolgreich übertragen
attendant-toast-resolved = Konversation als gelöst markiert
attendant-toast-assigned = Ihnen zugewiesenes Gespräch
attendant-toast-error = Es ist ein Fehler aufgetreten
attendant-toast-connection-lost = Verbindung verloren. Verbindung wird wieder hergestellt...
attendant-toast-connection-restored = Verbindung wiederhergestellt

# semantic i18n key (#2542)
handoff-title = Chatbot-Übergabe & Analysen

# semantic i18n key (#2542)
handoff-tab-queue = Übergabewarteschlange

# semantic i18n key (#2542)
handoff-tab-agents = Agenten

# semantic i18n key (#2542)
handoff-tab-channels = Kanäle

# semantic i18n key (#2542)
handoff-tab-csat = CSAT

# semantic i18n key (#2542)
handoff-tab-transcripts = Transkripte

# semantic i18n key (#2542)
handoff-tab-sla = SLA-Monitor

# semantic i18n key (#2542)
handoff-transfer-title = Gespräch übertragen

# semantic i18n key (#2542)
handoff-transfer-reason-skill = Fähigkeitskonflikt

# semantic i18n key (#2542)
handoff-transfer-reason-workload = Arbeitslastverteilung

# semantic i18n key (#2542)
handoff-transfer-reason-escalation = Kundeneskalation

# semantic i18n key (#2542)
handoff-transfer-reason-vip = VIP-Betreuung

# semantic i18n key (#2542)
handoff-placeholder-search-conversations = Gespräche suchen...
handoff-placeholder-search-transcripts = Transkripte nach Stichwort oder Agent suchen...
handoff-placeholder-transfer-note = Optionaler Kontext für den empfangenden Agenten

# semantic i18n key (#2542)
attendant-placeholder-transfer-reason = z. B. Technisches Problem, Spezialist benötigt

# -----------------------------------------------------------------------------
# AI insights placeholder while the model answers
# -----------------------------------------------------------------------------
attendant-insights-analyzing = Analyse läuft...

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
attendant-open-queue = Gesprächswarteschlange öffnen

# #3438 — Handoff console: queue → claim → resolve → transcript.
handoff-auth-required = Melden Sie sich an, um Handoff zu öffnen
handoff-queue-error = Warteschlange konnte nicht geladen werden: {error}
handoff-summary-pending = Ausstehende Übergaben
handoff-summary-total = Gesamt in der Warteschlange
handoff-summary-avg-wait = Durchschnittliche Wartezeit
handoff-summary-longest = Längste Wartezeit
handoff-queue-empty-title = Keine offenen Handoffs
handoff-queue-empty-desc = Wenn ein Kunde im Chat eine Person verlangt (TRANSFER TO HUMAN) oder ein Agent eskaliert, erscheint der Fall hier.
handoff-claimed-by = Zugewiesen an {agent}
handoff-unassigned = Nicht zugewiesen
handoff-unknown-customer = Unbekannter Kunde
handoff-no-topic = Kein Thema erfasst
handoff-wait = Warten
handoff-priority = Priorität
handoff-claim = Übernehmen
handoff-open = Öffnen
handoff-resolve = Abschließen
handoff-claimed = Gespräch übernommen
handoff-claim-failed = Übernahme fehlgeschlagen: {error}
handoff-no-conversation = Kein Gespräch ausgewählt
handoff-select-agent = Agent auswählen…
handoff-transferred = Gespräch zugewiesen
handoff-transferred-context = {conversation} an {agent} übergeben.
handoff-transfer-failed = Übergabe fehlgeschlagen: {error}
handoff-conversation = Gespräch
handoff-conversation-error = Gespräch konnte nicht geladen werden: {error}
handoff-no-session = Dieser Handoff hat keine verknüpfte Chat-Sitzung.
handoff-thread-empty = Für dieses Gespräch sind noch keine Nachrichten gespeichert.
handoff-customer = Kunde
handoff-agent = Agent
handoff-reply-sent = Antwort im Gespräch gespeichert
handoff-reply-failed = Antwort fehlgeschlagen: {error}
handoff-rating-none = Keine Bewertung
handoff-resolved-transcript = Abgeschlossen — Transkript {id} gespeichert
handoff-resolved = Gespräch abgeschlossen
handoff-resolve-failed = Abschluss fehlgeschlagen: {error}
handoff-agents-empty = Noch keine Agenten in diesem Workspace.
handoff-agents-error = Agenten nicht verfügbar: {error}
handoff-join-agent = Als Agent beitreten
handoff-you = Sie
handoff-agent-joined = Sie sind jetzt Agent
handoff-agent-join-failed = Agentenplatz konnte nicht erstellt werden: {error}
handoff-agent-name = Agentenname:
handoff-agent-email = Agenten-E-Mail:
handoff-agent-skills = Fähigkeiten (durch Kommas getrennt):
handoff-agent-create-failed = Agent konnte nicht erstellt werden: {error}
handoff-sla-error = SLA nicht verfügbar: {error}
handoff-sla-no-data = Noch keine abgeschlossenen Gespräche
handoff-sla-first-response = Erste Antwort < 30s
handoff-sla-resolution = Lösung < 4h
handoff-sla-csat = CSAT > 4,0
handoff-sla-target = Ziel {target}%
handoff-sla-first-response-short = Erste Antwort
handoff-sla-breached = Verletzt
handoff-sla-no-breaches = Keine aktiven SLA-Verletzungen
handoff-transcripts-error = Transkripte nicht verfügbar: {error}
handoff-transcripts-empty = Noch keine Transkripte. Schließen Sie ein Gespräch ab, um eines zu speichern.
handoff-transcript = Transkript
handoff-transcript-empty = Für dieses Transkript wurde kein Nachrichten-Snapshot gespeichert.
handoff-transcript-notes = Abschlussnotizen
handoff-transcript-error = Transkript nicht verfügbar: {error}
handoff-deflection-empty = Keine Ablenkungsdaten
handoff-deflection-error = Ablenkungsdaten nicht verfügbar
handoff-analytics-error = Analysen nicht verfügbar: {error}
handoff-analytics-empty = Noch keine abgeschlossenen Gespräche — Analysen erscheinen nach dem ersten Transkript.
handoff-analytics-transfers = Übergaben (gespeichert)
handoff-analytics-periods = {count} Tage mit Aktivität
handoff-analytics-avg-wait = Durchschnittliche Wartezeit vor einem Agenten
handoff-analytics-avg-handle = Durchschnittliche Bearbeitungszeit
handoff-analytics-satisfaction = Zufriedenheit
handoff-channels-error = Kanäle nicht verfügbar: {error}
handoff-channels-empty = Noch keine Kanäle. Ein Kanal erscheint, wenn ein Handoff aus dem Chat eintrifft.
handoff-channel-active = Aktiv
handoff-channel-waiting = Wartend
handoff-channel-agents = Agenten
handoff-channel-kind = Art
handoff-channel-source = Quelle
handoff-channel-derived = aus der Warteschlange
handoff-channel-configured = konfiguriert
handoff-csat-error = CSAT nicht verfügbar: {error}
handoff-csat-overall = Gesamtbewertung
handoff-csat-count = {count} Bewertungen
handoff-csat-positive = Mit 4 oder 5 bewertet
handoff-csat-helpfulness = Hilfreich
handoff-csat-responses = Antworten
handoff-csat-collected = Beim Abschluss erfasst
handoff-csat-recent = Aktuelle Bewertungen
handoff-csat-empty = Noch keine Bewertungen
handoff-csat-no-comment = Kein Kommentar
handoff-analytics-day-detail = Warten {wait} · Bearbeitung {handle}
handoff-all-channels = Alle Kanäle
handoff-channel-webchat = Webchat
handoff-channel-whatsapp = WhatsApp
handoff-channel-telegram = Telegram
handoff-channel-email = E-Mail
handoff-refresh = Aktualisieren
handoff-stat-active = Aktive Gespräche
handoff-stat-queue = In der Warteschlange
handoff-stat-agents = Verfügbare Agenten
handoff-stat-wait = Durchschnittliche Wartezeit (s)
handoff-stat-csat = CSAT-Wert
handoff-agents-invite = + Agent einladen
handoff-agents-export = CSV exportieren
handoff-col-agent = Agent
handoff-col-status = Status
handoff-col-active-chats = Aktive Chats
handoff-col-handled-today = Heute bearbeitet
handoff-col-avg-handling = Durchschnittliche Bearbeitungszeit
handoff-col-csat = CSAT
handoff-col-skills = Fähigkeiten
handoff-col-actions = Aktionen
handoff-deflection-title = Häufigste Ablenkungsgründe
handoff-col-reason = Grund
handoff-col-count = Anzahl
handoff-col-trend = Trend
handoff-recent-csat = Aktuelle CSAT-Antworten
handoff-col-date = Datum
handoff-col-customer = Kunde
handoff-col-channel = Kanal
handoff-col-rating = Bewertung
handoff-col-comment = Kommentar
handoff-col-duration = Dauer
handoff-col-messages = Nachrichten
handoff-col-outcome = Ergebnis
handoff-sla-breaches-title = Aktive SLA-Verletzungen
handoff-col-conversation = Gespräch
handoff-col-stage = Phase
handoff-col-elapsed = Verstrichen
handoff-col-sla = SLA
handoff-target-agent = Ziel-Agent
handoff-transfer-reason = Übergabegrund
handoff-internal-note = Interne Notiz
handoff-reply-placeholder = Antwort an den Kunden schreiben…
handoff-reply-send = Antwort senden
handoff-resolve-title = Gespräch abschließen
handoff-outcome = Ergebnis
handoff-outcome-resolved = Gelöst
handoff-outcome-transferred = Übergeben
handoff-outcome-abandoned = Abgebrochen
handoff-csat-rating = Kundenbewertung
handoff-notes = Abschlussnotizen
handoff-notes-placeholder = Was wurde für diesen Kunden getan?

# --- #3427 attendant join, queue and connection states ---
attendant-queue-loading = Gespräche werden geladen…
attendant-queue-empty = Keine wartenden Gespräche
attendant-filter-empty = Keine Gespräche entsprechen diesem Filter.
attendant-filter-queue = Gespräche filtern
attendant-join-title = Als Mitarbeiter beitreten
attendant-join-desc = Registrieren Sie dieses angemeldete Konto, um vom Bot übergebene Gespräche zu erhalten.
attendant-join = Als Mitarbeiter beitreten
attendant-joining = Beitritt läuft…
attendant-join-failed = Der Beitritt als Mitarbeiter ist fehlgeschlagen.
attendant-join-first = Treten Sie als Mitarbeiter bei, bevor Sie ein Gespräch übernehmen.
attendant-join-rejoin = Ihre vorherige Sitzung ist beendet. Treten Sie erneut bei, um Gespräche zu erhalten.
attendant-not-joined = Nicht beigetreten
attendant-status-not-joined = Treten Sie bei, um Gespräche zu erhalten
attendant-status-waiting = Wartend
attendant-status-queued = In der Warteschlange
attendant-status-assigned = Zugewiesen
attendant-status-active = Aktiv
attendant-status-resolved = Gelöst
attendant-anonymous = Anonym
attendant-you = Sie
attendant-claim = Übernehmen
attendant-claim-next = Nächste übernehmen
attendant-claim-next-title = Die nächste Unterhaltung in der Warteschlange übernehmen (N)
attendant-claim-next-hint = Nächste in der Warteschlange · N drücken
attendant-claim-next-empty = Keine Unterhaltungen warten. Die Warteschlange ist leer.
attendant-claim-next-taken = Ein anderer Mitarbeiter hat diese Unterhaltung übernommen. Die Warteschlange wurde aktualisiert.
attendant-claim-next-denied = Als Mitarbeiter beitreten, bevor die nächste Unterhaltung übernommen wird.
attendant-claim-next-unavailable = Die Warteschlange ist derzeit nicht verfügbar. Versuchen Sie es erneut.
attendant-claim-next-success = {name} übernommen · Position {position} in der Warteschlange
attendant-claim-next-in-progress = Nächste Unterhaltung wird übernommen…
attendant-retry = Erneut versuchen
attendant-connection-offline = Offline
attendant-connection-live = Live
attendant-connection-polling = Regelmäßige Aktualisierung
attendant-sign-in-required = Melden Sie sich an, um die Mitarbeiterkonsole zu verwenden.
attendant-forbidden = Sie haben keine Berechtigung, die Mitarbeiterkonsole zu verwenden.
attendant-server-error = Der Mitarbeiterdienst ist nicht verfügbar. Versuchen Sie es erneut.
attendant-http-error = Anfrage fehlgeschlagen ({status})
attendant-history-empty = Keine früheren Gespräche.
attendant-no-messages = Noch keine Nachrichten.
attendant-intent-empty = Warten auf Nachrichten…
attendant-intent-general = Allgemeine Anfrage
attendant-summary-empty = Kein Gespräch ausgewählt
attendant-ai-intent = Erkannte Absicht
attendant-transfer-no-agents = Keine anderen Mitarbeiter sind online.
attendant-select-attendant = Wählen Sie zuerst einen Mitarbeiter.
attendant-select-first = Wählen Sie zuerst ein Gespräch.
attendant-toast-joined = Sie sind als Mitarbeiter online.
attendant-toast-message-sent = Nachricht gesendet
attendant-toast-message-accepted = Nachricht zur Zustellung angenommen
attendant-toast-new-conversation = Neues Gespräch in der Warteschlange
attendant-toast-new-message = Neue Nachricht von {name}
attendant-toast-transfer-in = Ein Gespräch wurde an Sie übergeben
attendant-just-now = Gerade eben
attendant-reply-greeting = Hallo! Wie kann ich Ihnen heute helfen?
attendant-reply-help = Gerne helfe ich dabei. Ich sehe es mir an.
attendant-reply-anything = Kann ich Ihnen noch weiterhelfen?
attendant-polish = Nachricht mit KI verbessern
attendant-polish-disabled = Die Nachrichtenverbesserung ist deaktiviert.
attendant-polish-done = Nachricht verbessert.
attendant-polish-empty = Geben Sie zuerst eine Nachricht ein.
attendant-quick-anything = Kann ich Ihnen noch weiterhelfen?
attendant-status-abandoned = Abgebrochen

# --- #4727 attendant MVP: fixture, canned responses, tags and wrap-up ---
attendant-fixture-load = Beispieldaten laden
attendant-fixture-ready = Die Beispiel-Chatdaten sind bereit.
attendant-fixture-forbidden = Zum Laden der Beispieldaten ist Administratorzugriff erforderlich.
attendant-fixture-failed = Beispieldaten konnten nicht geladen werden: {error}
attendant-canned-load-failed = Vorgefertigte Antworten konnten nicht geladen werden.
attendant-tags-edit = Gesprächs-Tags bearbeiten
attendant-tags-title = Gesprächs-Tags
attendant-tags-empty = Keine Tags angewendet
attendant-tags-none-available = Keine Tags verfügbar
attendant-tags-save = Tags speichern
attendant-tags-saved = Tags gespeichert
attendant-tags-load-failed = Tags konnten nicht geladen werden.
attendant-wrap-up-title = Gespräch abschließen
attendant-wrap-up-code = Abschlusscode
attendant-wrap-up-code-none = Kein Abschlusscode
attendant-wrap-up-no-codes = Keine Abschlusscodes verfügbar
attendant-wrap-up-notes = Abschlussnotizen
attendant-wrap-up-notes-placeholder = Lösungsnotizen für den Eintrag hinzufügen
attendant-wrap-up-follow-up = Nachverfolgung erforderlich
attendant-wrap-up-follow-up-date = Nachverfolgungsdatum
attendant-wrap-up-confirm = Beenden und abschließen
attendant-wrap-up-codes-load-failed = Abschlusscodes konnten nicht geladen werden.
attendant-wrap-up-failed = Gespräch konnte nicht abgeschlossen werden: {error}
attendant-toast-wrap-up-done = Gespräch abgeschlossen

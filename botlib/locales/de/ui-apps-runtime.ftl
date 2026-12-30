# =============================================================================
# General Bots — de — App runtime strings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# Dashboards widget editing
dashboards-edit-widget = Widget bearbeiten
dashboards-widget-title = Titel
dashboards-widget-title-placeholder = Widget-Titel
dashboards-widget-type = Typ
dashboards-width = Breite
dashboards-height = Höhe
dashboards-data-source = Datenquelle
dashboards-x-axis = Feld der X-Achse
dashboards-y-axis = Y-Achsenfeld

# Office app chrome labels (i18n)
slides-sorter = Folien sortieren
slides-title = Folien
slides-undo-save-style-failed = Stiländerung konnte nicht gespeichert werden
slides-undo-delete-failed = Löschung konnte nicht gespeichert werden
slides-undo-restore-failed = Element konnte nicht wiederhergestellt werden
collab-undo-skipped = Ein Mitbearbeiter hat dieses Element geändert — nichts wurde rückgängig gemacht.
collab-undo-other-worksheet = Die Änderung gehört zu einem anderen Arbeitsblatt — dort rückgängig machen.
collab-undo-cell-gone = Diese Zelle ist nicht mehr im Blatt — nichts wurde rückgängig gemacht.
collab-undo-other-slide = Die Änderung gehört zu einer anderen Folie — dort rückgängig machen.
collab-undo-element-gone = Dieses Element ist nicht mehr auf der Folie — nichts wurde rückgängig gemacht.
collab-undo-other-deck = Die Änderung gehört zu einer anderen Präsentation — dort rückgängig machen.
collab-undo-partial = Nur Ihre Änderungen rückgängig gemacht: { $count } von einem Mitbearbeiter geändert.
collab-offline-queued = Offline — die Änderung wird bei der Wiederverbindung synchronisiert.
collab-offline-synced = Wieder online — { $count } Offline-Änderung(en) zusammengeführt.
docs-files = Dateien
docs-panels = Bereiche
docs-outline = Gliederung
docs-styles = Formatvorlagen
docs-footnotes = Fußnoten
docs-endnotes = Endnoten
docs-toc = Inhaltsverzeichnis
docs-ai-panel = KI-Bereich
sheet-files = Dateien
sheet-panels = Bereiche
sheet-font-family = Schriftart
sheet-font-size = Schriftgröße
docs-font-family = Schriftart
docs-font-size = Schriftgröße
slides-font-family = Schriftart
slides-font-size = Schriftgröße
slides-font-identity-any = Schrift
slides-font-identity-heading = Überschriften
slides-font-identity-body = Fließtext
slides-font-identity-mono = Monospace
docs-no-documents-yet = Noch keine Dokumente. Klicken Sie auf + Neu.
# #3866 — Docs startup: the file area announces progress and offers a way back.
docs-loading = Dokumente werden geladen…
docs-auth-required = Melden Sie sich erneut an, um Ihre Dokumente zu öffnen.
docs-sign-in = Anmelden
docs-load-failed = Ihre Dokumente konnten nicht geladen werden.
docs-retry = Erneut versuchen
docs-open-failed = Das Dokument konnte nicht geöffnet werden.
docs-references = Referenzen
docs-reference-numbered = Referenz { $number }
docs-no-references-yet = Noch keine Referenzen — füge unten eine hinzu und füge dann ein Zitat ein.
docs-presenting = Präsentation

# semantic i18n key (#2542)
templates-channel-notification = Benachrichtigung

# semantic i18n key (#2542)
templates-create = Vorlage erstellen

# semantic i18n key (#2542)
templates-name-label = Vorlagenname

# semantic i18n key (#2542)
templates-channel-label = Kanal

# semantic i18n key (#2542)
templates-subject-label = Betreff (für E-Mail)

# semantic i18n key (#2542)
templates-ai-prompt-label = KI-Prompt (optional)

# semantic i18n key (#2542)
templates-available-variables = Verfügbare Variablen

# semantic i18n key (#2542)
templates-preview-title = Vorlagenvorschau

# semantic i18n key (#2542)
project-loading-projects = Projekte werden geladen...

# semantic i18n key (#2542)
project-list-empty = Keine Projekte gefunden

# semantic i18n key (#2542)
project-list-load-failed = Projekte konnten nicht geladen werden

# semantic i18n key (#2542)
project-list-error = Fehler beim Laden der Projekte

# semantic i18n key (#2542)
project-list-retry = Erneut versuchen

# semantic i18n key (#2542)
project-list-session-expired = Ihre Sitzung ist abgelaufen. Melden Sie sich an, um Projekte anzuzeigen.

# semantic i18n key (#2542)
project-list-sign-in = Anmelden

# semantic i18n key (#2542)
project-select-project-title = Projekt auswählen

# semantic i18n key (#2542)
project-no-project-selected-status = Kein Projekt ausgewählt

# semantic i18n key (#2542)
project-no-project-selected-title = Kein Projekt ausgewählt

# semantic i18n key (#2542)
project-status-planning = Planung

# semantic i18n key (#2542)
project-status-not-started = Nicht gestartet

# semantic i18n key (#2542)
project-progress-label = Fortschritt:

# semantic i18n key (#2542)
project-action-comments = 💬 Kommentare

# semantic i18n key (#2542)
project-action-open = 📂 Öffnen

# semantic i18n key (#2542)
project-action-export = ⬇ Exportieren

# semantic i18n key (#3698)
project-import-mpp-unsupported = Native Microsoft Project-Dateien (.mpp) können hier nicht gelesen werden. Wählen Sie in Microsoft Project Datei > Speichern unter > XML und dann erneut Öffnen. Es wurde kein Projekt erstellt.
project-import-choose-xml = XML wählen
project-import-mpp-action = Microsoft Project (.mpp)
project-import-mpp-help = Microsoft Project 2010 und neuer können direkt geöffnet werden. Ältere Versionen: Datei > Speichern unter > XML.
project-export-mpp-unavailable = Das native Speichern als Microsoft Project (.mpp) ist in diesem Build nicht verfügbar. Exportieren Sie das Projekt stattdessen als XML (.xml); es wurde nichts überschrieben.
project-export-mpp-action = Microsoft Project-Kopie (.mpp) speichern
project-export-save-copy-anyway = Trotzdem eine Kopie speichern
project-export-overwrite-refused = Das destruktive Überschreiben wurde abgelehnt, da die Treue des nativen Microsoft Project-Speicherns nicht nachgewiesen werden konnte. Die Originaldatei blieb unverändert; speichern Sie eine Kopie oder exportieren Sie das Projekt als XML.
project-export-xml-action = Projekt als XML exportieren
project-export-unsupported-fields = {count} Feld(er) können nicht mit voller Wiedergabetreue gespeichert werden: {fields}. Speichern Sie eine Kopie oder exportieren Sie das Projekt als XML.
project-export-original-action = Originaldatei herunterladen
project-export-original-title = Die ursprünglich hochgeladene Datei herunterladen (nicht bearbeitet)
project-export-original-unavailable = Die ursprünglich hochgeladene Datei wurde für dieses Projekt nicht aufbewahrt. Exportieren Sie stattdessen das Projekt als XML (.xml); es wurde keine bearbeitete .mpp-Datei geschrieben.
project-export-original-corrupt = Die aufbewahrte Originaldatei hat ihre Integritätsprüfung nicht bestanden und wird nicht heruntergeladen. Exportieren Sie stattdessen das Projekt als XML (.xml).
project-task-xml-rename-title = Im aufbewahrten Projekt-XML umbenennen
project-task-xml-rename-label = Neuer Aufgabenname
project-task-xml-rename-action = Umbenennen & XML erhalten
project-task-xml-rename-success = Im aufbewahrten Projekt-XML umbenannt; nur dieser Name-Bereich wurde geändert (Revision {revision}).
project-task-xml-rename-failed = Byte-erhaltende XML-Umbenennung abgelehnt: {error}. Weder Aufgabe noch Quelldatei wurden geändert.
project-task-xml-rename-unavailable = Für dieses Projekt ist kein aufbewahrtes Projekt-XML zum direkten Patchen vorhanden. Die Aufgabe kann im Projektmodell umbenannt werden, exportiertes XML wird jedoch neu erzeugt.
project-task-xml-rename-fallback-action = Nur im Projektmodell umbenennen
project-task-xml-rename-fallback-success = Aufgabe im Projektmodell umbenannt. Exportiertes Projekt-XML wird neu erzeugt und nicht byteweise erhalten.
project-export-preserved-action = Erhaltenes Projekt-XML herunterladen
project-export-preserved-unavailable = Kein aktueller byte-erhaltender XML-Kandidat passt zur aktuellen Projektversion. Exportieren Sie Projekt-XML, um das Dokument neu zu erzeugen.
project-export-regenerated-xml-action = Neu erzeugtes Projekt-XML exportieren
# #4088 — Simulation der Ressourcenüberlastung
project-load-title = Ressourcenauslastung
project-load-hint = Temporäre Vorschau — nichts wird gespeichert
project-load-total-over = Gesamtüberlastung
project-load-over-days = Tage über Kapazität
project-load-missing = Fehlende Schätzungen
project-load-hours = { $hours } Std.
project-load-resource = Ressource
project-load-day = Tag
project-load-assigned = Zugewiesen
project-load-available = Verfügbar
project-load-over = Über
project-load-tasks = Aufgaben
project-load-empty = Kein datierter Aufwand zum Simulieren. Fügen Sie den Zuweisungen Stunden hinzu, um die Auslastung zu sehen.
project-load-table-caption = Auslastung pro Person und Tag
project-load-reason-holiday = Feiertag
project-load-reason-time-off = Abwesenheit
project-load-reason-weekend = Nichtarbeitstag
project-load-candidate = Beitragende Zuweisung
project-load-target = Verschieben nach
project-load-preview-action = Verschiebung prüfen
project-load-discard = Vorschau verwerfen
project-load-select-empty = Keine überlastete Zuweisung zum Verschieben
project-load-status-feasible = Machbar
project-load-status-overload = Weiterhin überlastet
project-load-status-blocked = Durch eine Abhängigkeit blockiert
project-load-status-delay = Verzögert den Meilenstein
project-load-status-unknown = Unbekannt — fehlende Schätzungen
project-load-status-cycle = Durch einen Abhängigkeitszyklus blockiert
project-load-status-invalid = Vorschau nicht möglich
project-load-preview-title = Temporäre Verschiebung
project-load-milestone = Meilenstein
project-load-contractual-milestone = Vertragsmeilenstein
project-load-load-line = Überlastung an betroffenen Tagen
project-load-violation = { $task } kann nicht am { $requested } beginnen: { $predecessor } endet am { $required }.
project-load-snapped = Das Ziel ist kein Arbeitstag; der nächste Arbeitstag wurde verwendet.
project-load-critical-changed = Der kritische Pfad hat sich geändert.
project-load-impacted = Betroffene Aufgaben
project-load-task = Aufgabe
project-load-before = Vorher
project-load-after = Nachher
project-load-stale = Diese Vorschau wurde verworfen, weil sich das Projekt geändert hat.

# #4292 — whole-schedule resource leveling
project-load-level-action = Ressourcen ausgleichen
project-load-level-allow-reassign = Neuzuweisung erlauben
project-load-level-allow-overtime = Überstunden erlauben
project-load-level-allow-splitting = Aufteilung erlauben
project-load-level-preserve-deadlines = Fristen erhalten
project-load-level-title = Vorgeschlagener Ausgleich
project-load-level-before-total = Überlast vorher
project-load-level-after-total = Überlast nachher
project-load-level-moves = Vorgeschlagene Verschiebungen
project-load-level-milestones = Betroffene Meilensteine
project-load-level-none = Keine Überlast zum Ausgleichen.
project-load-level-pinned = Angeheftet
project-load-level-pin = Anheften
project-load-level-reject = Ablehnen
project-load-level-task = Aufgabe
project-load-level-owner = Verantwortlich
project-load-level-original = Original
project-load-level-proposed = Vorgeschlagen
project-load-finish = Ende
project-load-level-daily-hours = Tägliche Stunden
project-load-level-float = Puffer
project-load-level-reason = Grund
project-load-level-unresolved = Ungelöste Engpässe
project-load-level-scarce-role = Knappe Rolle: { $role }
project-load-level-feasible = Überlast behoben
project-load-level-infeasible = Nachweislich unmöglich
project-load-level-limit = Suche am Zeitlimit gestoppt
project-load-level-shift-reason = Innerhalb von { $float } Tagen Puffer auf { $date } verschoben, um { $hours } Überlast am { $day } zu beseitigen.
project-load-level-reassign-reason = An qualifizierte { $resource } neu zugewiesen, um { $hours } Überlast am { $day } ohne Datumsänderung zu beseitigen.
project-load-level-unresolved-reason = { $resource } bleibt um { $hours } über der Kapazität vom { $start } bis { $end }.
project-load-level-alt-unlock = Gesperrte Aufgabe freigeben, Überstunden erlauben, qualifizierte Kapazität hinzufügen oder Frist verlängern.
project-load-level-alt-role = Knappe Rolle: { $role }.
project-load-level-explanation = Überlast { $before } → { $after }; { $count } Verschiebung(en).
project-load-level-explanation-unresolved = Überlast { $before } → { $after }; { $count } ungelöster Engpass/Engpässe.
project-import-mpp-version-unsupported = Diese Datei ist {version}. Nur Microsoft Project 2010 und neuer werden direkt gelesen. Wählen Sie in Microsoft Project Datei > Speichern unter > XML. Es wurde kein Projekt erstellt.
project-import-mpp-password = Diese Microsoft Project-Datei (.mpp) ist passwortgeschützt, daher kann ihr Inhalt nicht gelesen werden. Entfernen Sie das Passwort in Microsoft Project und versuchen Sie es erneut oder speichern Sie die Datei als XML. Es wurde kein Projekt erstellt.

# semantic i18n key (#2542)
project-zoom-quarter = Quartal

# semantic i18n key (#2542)
project-fit-to-screen = An Bildschirm anpassen

# semantic i18n key (#2542)
project-col-task-name = Aufgabenname

# semantic i18n key (#2542)
project-col-duration = Dauer

# semantic i18n key (#2542)
project-col-progress = Fortschritt

# semantic i18n key (#2542)
project-col-assignee = Zugewiesen an

# semantic i18n key (#2542)
project-select-to-view-tasks = Wählen Sie ein Projekt aus, um Aufgaben anzuzeigen

# semantic i18n key (#2542)
project-no-tasks-to-display = Keine Aufgaben zum Anzeigen

# semantic i18n key (#2542)
project-select-to-view-timeline = Wählen Sie ein Projekt aus, um die Zeitleiste anzuzeigen

# semantic i18n key (#2542)
project-select-from-sidebar = Wählen Sie ein Projekt aus der Seitenleiste aus oder erstellen Sie ein neues

# semantic i18n key (#2542)
project-select-task-details = Wählen Sie eine Aufgabe aus, um Details anzuzeigen

# semantic i18n key (#2542)
campaign-wizard-step-channel = Kanal

# semantic i18n key (#2542)
campaign-wizard-audience = Zielgruppe

# semantic i18n key (#2542)
campaign-wizard-schedule = Zeitplan

# semantic i18n key (#2542)
campaign-wizard-review = Überprüfen

# semantic i18n key (#2542)
campaign-wizard-choose-channels = Kanäle auswählen

# semantic i18n key (#2542)
campaign-wizard-channels-hint = Der Mehrkanalversand erfolgt parallel pro Kanal.

# semantic i18n key (#2542)
campaign-wizard-channel-push = Push

# semantic i18n key (#2542)
campaign-wizard-campaign-name = Kampagnenname

# semantic i18n key (#2542)
campaign-wizard-saved-list = Gespeicherte Liste

# semantic i18n key (#2542)
campaign-wizard-dynamic-segment = Dynamisches Segment

# semantic i18n key (#2542)
campaign-wizard-tag-filter = Tag-Filter

# semantic i18n key (#2542)
campaign-wizard-list-segment = Liste / Segment

# semantic i18n key (#2542)
campaign-wizard-all-contacts = Alle Kontakte

# semantic i18n key (#2542)
campaign-wizard-vip-customers = VIP-Kunden

# semantic i18n key (#2542)
campaign-wizard-recent-leads = Aktuelle Leads

# semantic i18n key (#2542)
campaign-wizard-estimated-reach = Geschätzte Reichweite

# semantic i18n key (#2542)
campaign-wizard-estimated-contacts = — Kontakte

# semantic i18n key (#2542)
campaign-wizard-generate-copy-ai =  Text mit KI generieren

# semantic i18n key (#2542)
campaign-wizard-ai-image-instagram =  KI-Bild (Instagram)

# semantic i18n key (#2542)
campaign-wizard-ai-video-script =  KI-Videoskript

# semantic i18n key (#2542)
campaign-wizard-manual-template =  Manuell / Vorlage

# semantic i18n key (#2542)
campaign-wizard-ai-prompt = KI-Prompt

# semantic i18n key (#2542)
campaign-wizard-template = Vorlage

# semantic i18n key (#2542)
campaign-wizard-template-promo = Aktion

# semantic i18n key (#2542)
campaign-wizard-template-newsletter = Newsletter

# semantic i18n key (#2542)
campaign-wizard-template-event-invite = Veranstaltungseinladung

# semantic i18n key (#2542)
campaign-wizard-mode = Modus

# semantic i18n key (#2542)
campaign-wizard-send-now = Jetzt senden

# semantic i18n key (#2542)
campaign-wizard-at-specific-time = Zu einer bestimmten Zeit

# semantic i18n key (#2542)
campaign-wizard-drip-sequence = Drip-Sequenz

# semantic i18n key (#2542)
campaign-wizard-when = Wann

# semantic i18n key (#2542)
campaign-wizard-timezone-sao-paulo = Amerika/Sao_Paulo

# semantic i18n key (#2542)
campaign-wizard-timezone-new-york = Amerika/New_York

# semantic i18n key (#2542)
campaign-wizard-timezone-lisbon = Europa/Lissabon

# semantic i18n key (#2542)
campaign-wizard-channels = Kanäle

# semantic i18n key (#2542)
campaign-wizard-launch-campaign = Kampagne starten

# semantic i18n key (#3376)
campaign-new = Neue Kampagne

# semantic i18n key (#3376)
campaigns-all = Übersicht

# semantic i18n key (#3376)
campaigns-lists = Listen

# semantic i18n key (#3376)
campaigns-templates = Vorlagen

# semantic i18n key (#3376)
campaigns-title = Kampagnen-Studio

# semantic i18n key (#3376)
templates-title = Nachrichtenvorlagen

# semantic i18n key (#2542)
campaigns-loading = Kampagnen werden geladen…

# semantic i18n key (#2542)
campaigns-unavailable = Kampagnen nicht verfügbar

# semantic i18n key (#2542)
campaigns-email-filter = 📧 E-Mail

# semantic i18n key (#2542)
campaigns-instagram-filter = 📸 Instagram

# semantic i18n key (#2542)
campaigns-facebook-filter = 📘 Facebook

# semantic i18n key (#2542)
campaigns-table-campaign = Kampagne

# semantic i18n key (#2542)
campaigns-table-delivered = Zugestellt

# semantic i18n key (#2542)
campaigns-table-opened = Geöffnet

# semantic i18n key (#2542)
campaigns-table-clicked = Geklickt

# semantic i18n key (#2542)
campaigns-table-replied = Beantwortet
campaigns-table-suppressed = Unterdrückt
campaigns-table-failed = Fehlgeschlagen
campaigns-table-pending = Ausstehend
campaigns-table-queued = In Warteschlange

# semantic i18n key (#2542)
campaigns-new-list = Neue Liste

# semantic i18n key (#2542)
campaigns-loading-lists = Listen werden geladen...

# semantic i18n key (#2542)
campaigns-new-template = Neue Vorlage

# semantic i18n key (#2542)
campaigns-loading-templates = Vorlagen werden geladen...

# semantic i18n key (#2542)
campaigns-publish-campaign-title = 🚀 Kampagne veröffentlichen

# semantic i18n key (#2542)
campaigns-recipient-list = Empfängerliste

# semantic i18n key (#2542)
campaigns-whatsapp-business = WhatsApp Business
campaigns-whatsapp-channels-unsupported = WhatsApp-Business-Nachrichten verwenden die ausgewählte Empfängerliste und den konfigurierten Transport. Das Veröffentlichen in WhatsApp-Kanälen wird nicht unterstützt.

campaigns-instagram-feed-post =  📸 Instagram (Feed-Beitrag)

# semantic i18n key (#2542)
campaigns-publishing = Wird veröffentlicht…

# semantic i18n key (#2542)
campaigns-publish-btn = 🚀 Veröffentlichen
# #3078 — publish totals must name every counter, not only sent/failed.
campaigns-edit-title = Kampagne bearbeiten
campaigns-create-title = Kampagne erstellen
campaigns-published-totals = Veröffentlicht: { $sent } gesendet, { $failed } fehlgeschlagen, { $skipped } übersprungen über { $channels }.
campaigns-published-errors = Kein Anbieter für: { $channels }. Auf diesen Kanälen wurde nichts gesendet.
campaigns-published-unavailable = Kanal nicht verfügbar: { $channels }. Auf diesen Kanälen wurde nichts gesendet. Konfigurieren Sie den Zustelltransport und versuchen Sie es erneut.

# semantic i18n key (#2542)
campaigns-ai-image-generator = 🖼 KI-Bildgenerator

# semantic i18n key (#2542)
campaigns-prompt = Prompt

# semantic i18n key (#2542)
campaigns-style = Stil

# semantic i18n key (#2542)
campaigns-no-style = Kein Stil

# semantic i18n key (#2542)
campaigns-photorealistic = Fotorealistisch

# semantic i18n key (#2542)
campaigns-minimalist = Minimalistisch

# semantic i18n key (#2542)
campaigns-vibrant = Lebendig

# semantic i18n key (#2542)
campaigns-generating = Wird generiert…

# semantic i18n key (#2542)
campaigns-generate-image-btn = 🖼 Generieren

# semantic i18n key (#2542)
campaigns-ai-content-writer = ✨ KI-Inhaltsersteller

# semantic i18n key (#2542)
campaigns-goal = Ziel

# semantic i18n key (#2542)
campaigns-persuasive = Überzeugend

# semantic i18n key (#2542)
campaigns-length = Länge

# semantic i18n key (#2542)
campaigns-short = Kurz

# semantic i18n key (#2542)
campaigns-long = Lang

# semantic i18n key (#2542)
campaigns-generating-with-ai = Wird mit KI generiert…

# semantic i18n key (#2542)
campaigns-generate-btn = ✨ Generieren

# semantic i18n key (#2542)
campaigns-list-name = Listenname

# semantic i18n key (#2542)
campaigns-static = Statisch

# semantic i18n key (#2542)
campaigns-dynamic-query-based = Dynamisch (abfragebasiert)

# semantic i18n key (#2542)
campaigns-segment-query-optional = Segmentabfrage (optional)

# semantic i18n key (#2542)
campaigns-create-list = Liste erstellen

# semantic i18n key (#2542)
hr-management-title = Personalverwaltung

hr-dashboard-cycle = Beurteilungszeitraum
hr-dashboard-source-updated = Quelldaten aktualisiert
hr-dashboard-on-leave = Abwesend
hr-sync-incomplete = Unvollständige Antwort für die Personalübersicht.
hr-cycle-unconfigured = Kein aktiver Bewertungszyklus (nicht konfiguriert)
hr-refreshed-label = Geprüft
hr-sync-denied-data = Zugriff verweigert – die zuletzt autorisierten Daten werden angezeigt.
hr-sync-denied = Zugriff verweigert – HR-Daten erfordern eine autorisierte Rolle.
hr-sync-stale = Veraltet – die Aktualisierung ist fehlgeschlagen; die zuletzt geladenen Daten werden angezeigt.
hr-sync-error = Nicht verfügbar – HR-Daten konnten nicht geladen werden.
hr-sync-partial = Teilweise – einige HR-Daten konnten nicht geladen werden; Summen sind möglicherweise unvollständig.

# semantic i18n key (#2542)
hr-tab-recruitment = Rekrutierung

# semantic i18n key (#2542)
hr-tab-attendance = Anwesenheit

# semantic i18n key (#2542)
hr-tab-payroll = Gehaltsabrechnung

# semantic i18n key (#2542)
hr-tab-benefits = Leistungen

# semantic i18n key (#2542)
hr-stat-headcount = Mitarbeiterzahl

# semantic i18n key (#2542)
hr-stat-on-leave-today = Heute abwesend

# semantic i18n key (#2542)
hr-stat-open-requisitions = Offene Stellenanforderungen

# semantic i18n key (#2542)
hr-stat-pending-reviews = Ausstehende Bewertungen

# semantic i18n key (#2542)
hr-stat-turnover-90d = Fluktuation (90 T.)

# semantic i18n key (#2542)
hr-employee-directory = Mitarbeiterverzeichnis

# semantic i18n key (#2542)
hr-add-employee = Mitarbeiter hinzufügen

# semantic i18n key (#2542)
hr-filter-all-departments = Alle Abteilungen

# semantic i18n key (#2542)
hr-dept-engineering = Technik

# semantic i18n key (#2542)
hr-status-on-leave = Beurlaubt

# semantic i18n key (#2542)
hr-status-terminated = Beendet

# semantic i18n key (#2542)
hr-filter-all-locations = Alle Standorte

# semantic i18n key (#2542)
hr-location-remote = Remote

# semantic i18n key (#2542)
hr-field-hire-date = Einstellungsdatum

# semantic i18n key (#2542)
hr-field-employment-type = Beschäftigungsart

# semantic i18n key (#2542)
hr-employment-full-time = Vollzeit

# semantic i18n key (#2542)
hr-employment-part-time = Teilzeit

# semantic i18n key (#2542)
hr-employment-contractor = Auftragnehmer

# semantic i18n key (#2542)
hr-employment-intern = Praktikant

# semantic i18n key (#2542)
hr-job-postings = Interne Stellen

# semantic i18n key (#2542)
hr-post-job = Interne Stelle hinzufügen

# semantic i18n key (#2542)
hr-pipeline-overview = Pipeline-Übersicht

# #4441 — internal vacancies and truthful pipeline states
hr-internal-vacancies = Interne Stellen
hr-add-internal-vacancy = Interne Stelle hinzufügen
hr-internal-vacancies-empty = Noch keine internen Stellen gespeichert.
hr-vacancies-unavailable = Interne Stellen konnten nicht geladen werden.
hr-vacancy-internal = Intern
hr-vacancy-candidates = { $count } Kandidaten
hr-vacancy-view-details = Stelle ansehen: { $title }
hr-vacancy-opened = Eröffnet: { $date }
hr-vacancy-opened-label = Eröffnungsdatum
hr-vacancy-status-open = Offen
hr-vacancy-status-closed = Geschlossen
hr-vacancy-details = Details der internen Stelle
hr-vacancy-visibility = Sichtbarkeit
hr-vacancy-public-posting = Öffentliche Ausschreibung
hr-vacancy-public-unavailable = Nicht verfügbar. Dieser Bildschirm speichert nur interne Stellen; es gibt keine öffentliche Stellenanzeige.
hr-vacancy-applications = Bewerbungsübersicht
hr-vacancy-applications-unavailable = Nicht verfügbar. Bewerbungsphasen werden für interne Stellen nicht gespeichert; importierte Kontakte und Prüfentscheidungen gelten nicht als Bewerbungen.
hr-internal-vacancy-note = Nur zur internen HR-Nachverfolgung gespeichert. Es werden keine öffentliche Stelle und keine externe Benachrichtigung erstellt.
hr-vacancy-title-label = Stellentitel
hr-vacancy-select-department = Abteilung auswählen
hr-vacancy-title-required = Geben Sie einen Stellentitel ein.
hr-vacancy-department-required = Wählen Sie eine Abteilung.
hr-save-internal-vacancy = Interne Stelle speichern
hr-vacancy-saved = Interne Stelle gespeichert.
hr-vacancy-save-failed = Die interne Stelle konnte nicht gespeichert werden.
hr-vacancy-not-found = Stellendetails sind nicht verfügbar. Laden Sie die Liste neu.
hr-pipeline-applied = Beworben
hr-pipeline-screening = Vorauswahl
hr-pipeline-interview = Interview
hr-pipeline-hired = Eingestellt
hr-pipeline-unavailable-note = Bewerbungsphasen werden für interne Stellen nicht gespeichert. Importierte Kontakte und Prüfentscheidungen werden nicht als Bewerbungen gezählt.
hr-pipeline-partial-note = Phasen ohne gespeicherte Daten werden als nicht verfügbar angezeigt.
hr-pipeline-load-failed-note = Die Pipeline-Zahlen sind nicht verfügbar, weil die Recruiting-Daten nicht geladen werden konnten.
hr-dept-hr = Personal

# semantic i18n key (#2542)
hr-todays-attendance = Heutige Anwesenheit

# semantic i18n key (#2542)
hr-col-employee = Mitarbeiter

# semantic i18n key (#2542)
hr-col-clock-in = Einstempeln

# semantic i18n key (#2542)
hr-col-clock-out = Ausstempeln

# semantic i18n key (#2542)
hr-col-hours = Stunden

# semantic i18n key (#2542)
hr-department-summary = Abteilungsübersicht

# semantic i18n key (#2542)
hr-review-cycles = Bewertungszyklen

# semantic i18n key (#2542)
hr-start-new-cycle = Neuen Zyklus starten

# semantic i18n key (#2542)
hr-goal-completion = Zielerreichung

# semantic i18n key (#2542)
hr-payroll-runs = Gehaltsabrechnungsläufe

# semantic i18n key (#2542)
hr-run-payroll = Gehaltsabrechnung ausführen

# semantic i18n key (#2542)
hr-col-period = Zeitraum

# semantic i18n key (#2542)
hr-col-gross = Brutto

# semantic i18n key (#2542)
hr-col-taxes = Steuern

# semantic i18n key (#2542)
hr-benefits-enrollment = Leistungsanmeldung

# semantic i18n key (#2542)
hr-col-plan = Plan

# semantic i18n key (#2542)
hr-col-enrolled = Angemeldet

# semantic i18n key (#2542)
hr-col-monthly-cost = Monatliche Kosten

# semantic i18n key (#2542)
hr-training-certifications = Schulungen und Zertifizierungen

# semantic i18n key (#2542)
hr-add-course = + Kurs hinzufügen

# semantic i18n key (#2542)
hr-col-course = Kurs

# semantic i18n key (#2542)
hr-col-duration = Dauer

# semantic i18n key (#2542)
hr-col-assigned = Zugewiesen

# semantic i18n key (#2542)
hr-analytics-title = HR-Analysen

# semantic i18n key (#2542)
hr-report-headcount-by-department = Mitarbeiterzahl nach Abteilung

# semantic i18n key (#2542)
hr-report-attrition-12m = Fluktuation (12 M.)

# semantic i18n key (#2542)
hr-report-time-to-hire = Zeit bis zur Einstellung

# semantic i18n key (#2542)
hr-report-compensation-distribution = Vergütungsverteilung

# semantic i18n key (#2542)
templates-search-placeholder = Vorlagen suchen...
templates-name-placeholder = z. B. Willkommens-E-Mail
templates-subject-placeholder = z. B. Willkommen bei {{company}}!
templates-body-placeholder = Schreiben Sie hier Ihre Nachricht. Verwenden Sie {{contact.name}}, {{company}} usw.
templates-ai-prompt-placeholder = Beschreiben Sie, wie die KI Inhalte generieren soll...

# semantic i18n key (#2542)
project-search-placeholder = Projekte suchen...

# semantic i18n key (#2542)
docs-font-size-placeholder = 12 pt

# semantic i18n key (#2542)
hr-search-employees-placeholder = Mitarbeiter suchen...
hr-manager-placeholder = Name oder E-Mail des Managers

# semantic i18n key (#2542)
dashboards-loading = Dashboards werden geladen

# semantic i18n key (#2542)
dashboards-query-results = Abfrageergebnisse
# semantic i18n key (#2542)
campaign-wizard-campaign-name-placeholder = Frühlingsaktion 2026
campaign-wizard-ai-prompt-placeholder = Beschreiben Sie das Kampagnenziel, den Ton und das Hauptangebot…
campaigns-img-prompt-placeholder = z. B. Modernes Café-Interieur, warmes Licht, Produkt auf Holztisch, vertikale 4:5-Komposition für Instagram
campaigns-ai-goal-placeholder = z. B. 20 % Rabatt für Bestandskunden an diesem Wochenende ankündigen
campaigns-ai-audience-placeholder = z. B. Bestandskunden im Alter von 25–40 Jahren mit Interesse an Technik
campaigns-list-name-placeholder = z. B. Newsletter-Abonnenten
campaigns-segment-query-placeholder = z. B. status = 'active' AND country = 'BR'
# semantic i18n key (#2542)
dashboards-width-placeholder = 4
dashboards-height-placeholder = 2
dashboards-x-axis-placeholder = Datum
dashboards-y-axis-placeholder = Wert
# semantic i18n key (#2542)
campaigns-list-name-required = Listenname ist erforderlich
campaigns-failed-save-list = Liste konnte nicht gespeichert werden
campaigns-delete-list-confirm = Diese Liste löschen?
campaigns-failed-delete-list = Liste konnte nicht gelöscht werden
campaigns-no-lists-yet = Noch keine Listen — erstellen Sie die erste.
campaigns-members = Mitglieder
campaigns-failed-load-lists = Listen konnten nicht geladen werden
campaigns-template-name-required = Vorlagenname ist erforderlich
campaigns-failed-save-template = Vorlage konnte nicht gespeichert werden
campaigns-delete-template-confirm = Diese Vorlage löschen?
campaigns-failed-delete-template = Vorlage konnte nicht gelöscht werden
campaigns-no-templates-yet = Noch keine Vorlagen — erstellen Sie die erste.
campaigns-failed-load-templates = Vorlagen konnten nicht geladen werden
# semantic i18n key (#2542)
dashboards-widget-kpi-card = KPI-Karte
dashboards-widget-map = Karte
dashboards-widget-embed = Einbetten
dashboards-widget-filter = Filter
dashboards-widget-date-range = Datumsbereich
# semantic i18n key (#2542)
sheet-formula-placeholder = Wert oder Formel eingeben

# semantic i18n key (#2542)
slides-files = Dateien

canvas-clear = Leinwand leeren

project-dependency-lag-days = Verzögerungstage
project-critical-task = Kritisch
project-dependency-lag = Verzögerung { $days }

project-more-actions = Weitere Aktionen
project-action-details = Details
project-view-label = Ansicht
project-view-gantt = Gantt
project-view-timeline = Zeitleiste
project-view-list = Liste
project-view-board = Tafel
project-view-resources = Ressourcen
project-mobile-actions = Projektaktionen

player-seek-back-10 = 10 s zurück
player-play-pause = Wiedergabe/Pause
player-seek-forward-10 = 10 s vor
player-loop = Wiederholen
viewer-zoom-in = Vergrößern
viewer-zoom-out = Verkleinern
code-line-numbers = Zeilennummern
code-word-wrap = Zeilenumbruch

# Artifact download (#2542)
artifact-drawing-not-started = Die Zeichnung wurde noch nicht begonnen.

# Shared app kit toasts (#2521)
app-kit-api-error = API-Fehler
app-kit-download-complete = Download abgeschlossen
app-kit-download-failed = Download fehlgeschlagen

# ============================================================================
# Tasks quick-intent result card strings (#2838)
# ============================================================================
tasks-intent-processing = Anfrage wird verarbeitet...
tasks-intent-done = Fertig!
tasks-intent-open-app = App öffnen →
tasks-intent-task-id = Aufgaben-ID:
tasks-intent-error = Etwas ist schiefgelaufen
tasks-intent-failed = Antwort konnte nicht verarbeitet werden

docs-export-degraded = Exportiert ohne Tabellen/Diagramme: Quelldaten nicht verfügbar ({count} übersprungen)

# 3073 campaign approval gate
campaigns-col-approval = Freigabe
campaigns-col-recipients = Empfänger
campaigns-approval-request = Prüfung anfordern
campaigns-approval-approve = Genehmigen
campaigns-approval-reject = Ablehnen
campaigns-approval-none = Nicht angefordert
campaigns-approval-pending = Prüfung ausstehend
campaigns-approval-approved = Genehmigt
campaigns-approval-rejected = Abgelehnt

# Campaign review actions (#3100)
campaigns-failed-request-review = Überprüfung konnte nicht angefordert werden: { $message }
campaigns-failed-record-approval = Genehmigung konnte nicht gespeichert werden: { $message }

slides-ai-stale-slide = Die Präsentation oder die Folie hat sich geändert. Prüfen Sie die Auswahl und versuchen Sie es erneut.
slides-deck-prompt-label = Deck beschreiben
slides-deck-prompt-placeholder = z. B. Hafenlogistik, 6 Folien
slides-deck-page-count-placeholder = Folien
slides-deck-audience-placeholder = z. B. der Vorstand
slides-deck-generate = Erzeugen
slides-deck-prompt-needed = Zuerst den Deck beschreiben.
slides-deck-generating = Deck und Poster werden erzeugt…
slides-deck-generated = {count} Folien erzeugt.
slides-deck-generated-poster = Ein Poster wurde ebenfalls erzeugt.
slides-deck-error = Der Deck konnte nicht erzeugt werden.
slides-deck-refine-label = Eine Folie bearbeiten
slides-deck-refine-placeholder = z. B. mach aus Folie 3 ein Diagramm
slides-deck-refine-apply = Anwenden
slides-deck-refine-needed = Zuerst den Bearbeitungsbefehl schreiben.
slides-deck-refining = Bearbeitung wird angewendet…
slides-deck-refined = Bearbeitung angewendet: {action}
slides-deck-refine-error = Die Bearbeitung wurde abgelehnt.

# Slides AI notes proposal (#3845)
slides-ai-notes-review = Notizen für Folie {n} prüfen
slides-ai-notes-preview = Vorgeschlagene Sprechernotizen
slides-ai-notes-current = Aktuelle Notizen
slides-ai-notes-empty = Keine aktuellen Notizen
slides-ai-notes-apply = Übernehmen
slides-ai-notes-discard = Verwerfen
slides-ai-notes-undo = Rückgängig
slides-ai-notes-applying = Die vorgeschlagenen Notizen werden übernommen…
slides-ai-notes-applied = Notizen auf Folie {n} übernommen.
slides-ai-notes-restoring = Die vorherigen Notizen werden wiederhergestellt…
slides-ai-notes-undone = Die vorherigen Notizen wurden wiederhergestellt.
slides-ai-notes-failed = Die Notizen konnten nicht gespeichert werden. Versuchen Sie es erneut.

# XRM quote/order approval (#3077)
xrm-approve = Genehmigen
xrm-approved = Genehmigt
xrm-approve-failed = Genehmigung fehlgeschlagen
xrm-recheck = Erneut prüfen
xrm-recheck-title = Genehmigt ohne Rechnung. Rechnung erneut prüfen.
xrm-quote-product = Produkt
xrm-quote-no-product = Kein Katalogprodukt
sheet-delete-workbook = Arbeitsmappe löschen
sheet-delete-confirm = Diese Arbeitsmappe für alle löschen, mit denen sie geteilt wird?
sheet-delete-done = Arbeitsmappe gelöscht
sheet-ai-close = Assistent schließen
sheet-ai-panel = Tabellen-Assistent

# Sheet co-editing version cursor (#3208)
sheet-conflict-title = Diese Zelle wurde während Ihrer Bearbeitung geändert
sheet-conflict-body = { $cell }: { $actor } hat „{ $value }“ gespeichert. Ihre Änderung wurde nicht übernommen.
sheet-conflict-empty = (leer)
sheet-conflict-someone = Ein anderer Autor
sheet-conflict-keep = Meine behalten
sheet-conflict-take = Seine übernehmen
sheet-conflict-merge = Beide zusammenführen
sheet-conflict-took-theirs = Der Wert des anderen Autors wurde behalten.
sheet-conflict-resolved = Gelöst — Ihre Änderung wurde gespeichert.
sheet-conflict-unavailable = Die Zelle wurde geändert; laden Sie neu, bevor Sie sie erneut bearbeiten.
sheet-conflict-peer-updated = Ein anderer Autor hat diese Zelle zuerst gespeichert — sein Wert wird angezeigt
sheet-collab-reconciled = { $count } verpasste Änderung(en) synchronisiert

# Sheet recalculation report (#3309)
sheet-recalc-warning-title = Neuberechnung vorzeitig beendet
sheet-recalc-warning-body = Vorheriger Wert in { $count } Zelle(n) beibehalten: { $cells }.
sheet-recalc-warning-more = und { $count } weitere
sheet-recalc-warning-cap = Die Obergrenze für die Neuberechnung wurde erreicht; erhöhen Sie BOTSHEET_MAX_RECALC_CELLS, um sie neu zu berechnen.
sheet-recalc-warning-cycle = { $count } davon liegen in einem Zirkelbezug und können nicht berechnet werden.
sheet-recalc-warning-dismiss = Ausblenden
slides-deck-no-deck = Öffne oder erstelle eine Präsentation, bevor du eine Folie verfeinerst.
slides-deck-prompt-refused = Die Verfeinerung wurde abgelehnt. Versuche eine andere Anweisung.
slides-deck-read-retry = Die Präsentation konnte nicht gelesen werden. Dein aktuelles Deck wurde nicht geändert — versuche es erneut.
slides-deck-open-from-drive-retry = Die Datei konnte nicht aus Drive geöffnet werden. Dein aktuelles Deck wurde nicht geändert — versuche es erneut.
slides-deck-rename-retry = Die Präsentation konnte nicht umbenannt werden. Deine Änderungen wurden behalten — versuche es erneut.
slides-retry-action = Erneut versuchen
slides-save-not-persisted = Nicht gespeichert — diese Präsentation hat noch keine Kopie auf dem Server. Ihre Änderungen bleiben erhalten; versuchen Sie es erneut.

# #3362 — audit fixes
project-load-failed = Das ausgewählte Projekt konnte nicht geladen werden.
project-tasks-load-failed = Die Aufgaben dieses Projekts konnten nicht geladen werden.
project-loading-tasks = Aufgaben werden geladen…
project-loading-resources = Ressourcen werden geladen…
project-not-loaded = Warten Sie, bis das Projekt geladen ist, und versuchen Sie es erneut.

# #3357 — mobile layouts, contextual draft and denied-action feedback
hr-candidates = Kandidaten
hr-position = Position
hr-queue-applications = Bewerbungsdatensätze
hr-queue-review = Zu prüfende Importe
hr-queue-description = Hier erscheinen nur ausdrückliche Bewerbungen. Prüfen Sie unklassifizierte Importe separat.
hr-queue-restricted = HR-Administratorzugriff erforderlich
hr-open-profile = Profil öffnen
hr-none = Keine passenden Datensätze

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
campaigns-service-unavailable = Kampagnen sind derzeit nicht verfügbar. Es wurde nichts gesendet.
# #4098 — monitor counts only measured activity; missing telemetry is explicit.
campaigns-metric-not-measured = Nicht gemessen
campaigns-totals-summary = { $count } Kampagnen
campaigns-totals-unmeasured = { $count } nicht gemessen — Summen unvollständig
campaigns-publish-failed = Veröffentlichung fehlgeschlagen: { $error }
dashboards-state-denied = Sie haben keinen Zugriff auf Dashboards.
dashboards-state-unavailable = Dashboards sind derzeit nicht verfügbar.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
templates-channel-bot = Bot
templates-new = Neue Vorlage

# #3444 — actionable candidate review queue
hr-candidate-queue-title = Warteschlange wählen
hr-review-keyboard-hint = Öffnen Sie das Prüfpanel eines Datensatzes, um ihn auf eine Stelle vorzurücken, zurückzuhalten, abzulehnen oder als nicht zugehörig zu markieren. Ein Grund ist erforderlich; die Entscheidung speichert Prüfer und Zeitpunkt.
hr-review-disposition = Entscheidung
hr-review-state-advance = Vorgerückt
hr-review-state-hold = Zurückgehalten
hr-review-state-reject = Abgelehnt
hr-review-state-unrelated = Nicht zugehörig
hr-review-state-none = Prüfung nötig
hr-review-state-application = Bewerbung
hr-review-open = Entscheidung prüfen
hr-review-change = Entscheidung ändern
hr-review-vacancy = Stelle
hr-review-reason = Grund
hr-review-reason-placeholder = Warum diese Entscheidung?
hr-review-save = Prüfung speichern
hr-review-none-vacancy = Keine Stelle
hr-review-unknown-actor = Unbekannter Prüfer
hr-review-restricted = Prüfstatus sind nicht verfügbar (HR-Zugriff erforderlich).
hr-review-reason-required = Fügen Sie vor dem Speichern einen Grund hinzu.
hr-review-vacancy-required = Wählen Sie eine Stelle, um diesen Kandidaten vorzurücken.
hr-review-saved = Prüfung gespeichert.
hr-review-failed = Prüfung konnte nicht gespeichert werden.

# #3376 — Message Templates moved into Campaigns.
templates-edit = Vorlage bearbeiten
templates-save-changes = Änderungen speichern
templates-use-in-campaign = In Kampagne verwenden
templates-loading = Vorlagen werden geladen…
templates-load-failed = Nachrichtenvorlagen konnten nicht geladen werden. Prüfen Sie die Verbindung und versuchen Sie es erneut.
templates-no-match = Keine Vorlagen entsprechen diesem Filter oder dieser Suche.
templates-clear-search-hint = Löschen Sie die Suche oder wählen Sie einen anderen Kanal.
templates-name-required = Vorlagenname ist erforderlich
templates-saving = Speichern…
templates-save-failed = Vorlage konnte nicht gespeichert werden: { $reason }
templates-delete-failed = Vorlage konnte nicht gelöscht werden: { $reason }
templates-delete-confirm = Diese Vorlage löschen?
templates-copy-suffix = (Kopie)
templates-duplicate-failed = Vorlage konnte nicht dupliziert werden: { $reason }
templates-invalid-json = Ungültige JSON-Datei
templates-import-failed = Datei konnte nicht importiert werden: { $reason }
templates-body-label = Inhalt
templates-variable-hint = Verwenden Sie {{variable}} zur Personalisierung
templates-unnamed = Unbenannt
templates-moved-to-campaigns = Nachrichtenvorlagen wurden in Kampagnen verschoben.
templates-open-in-campaigns = In Kampagnen öffnen
templates-channel-email = E-Mail
templates-channel-whatsapp = WhatsApp
templates-channel-social = Social
templates-empty-catalog = Noch keine Nachrichtenvorlagen — erstellen Sie Ihre erste.
templates-unknown-variable = [Variable]

# #3614 — Auswirkungsvorschau, bevor eine Vorlagenänderung geplante Nachrichten erreicht.
templates-impact-title = Betroffene geplante Nachrichten
templates-impact-summary = { $count } geplante Nachricht(en) verweisen noch auf diese Vorlage. Sie behalten ihren angehefteten Inhalt, bis Sie ihn erneut anheften.
templates-impact-checking = Betroffene geplante Nachrichten werden geprüft…
templates-impact-failed = Betroffene geplante Nachrichten konnten nicht geprüft werden: { $reason }
templates-impact-confirm = Speichern und { $count } Nachricht(en) erneut anheften
templates-impact-cancel = Weiter bearbeiten
templates-impact-unscheduled = Kein Sendedatum festgelegt
templates-impact-status = Status
templates-impact-channel = Kanal
templates-impact-scheduled-for = Geplant für
templates-impact-preview-note = Nur Vorschau — es wird nichts gesendet oder eingereiht.
templates-impact-old = Sendet derzeit
templates-impact-proposed = Vorgeschlagen
templates-impact-pinned = Angehefteter Inhalt { $version }
templates-impact-untracked = Kein angehefteter Inhalt
templates-impact-changed = Geänderte Variablen: { $vars }
templates-impact-missing = Nicht zugeordnete Variablen: { $vars }
templates-impact-approval = Die Freigabe wird nicht erneuert: Der vorgeschlagene Inhalt ist von der bestehenden Freigabe nicht abgedeckt.
templates-impact-back-to-campaign = Zurück zur Kampagne
campaigns-template-draft-kept = Zurück zu { $campaign }. Der Vorlagenentwurf bleibt erhalten.
campaigns-template-draft-restored = Nicht gespeicherter Entwurf der Vorlage { $template } wiederhergestellt.

# #3593 — Tabellennamen, Ergebnisanzahl und Sortierrichtung
table-result-count = { $count } Ergebnisse
table-result-count-one = 1 Ergebnis
table-no-results = Keine Ergebnisse
table-sort-ascending = Sortiert nach { $column }, aufsteigend
table-sort-descending = Sortiert nach { $column }, absteigend

# #3504-#3509 — paragraph preview, filmstrip, paper actions, task move, KR panel, project status
project-status-panel-title = Project status
project-blockers-none = No blocked tasks.
project-next-milestone = Next milestone
project-no-date = No date
project-no-milestone = No upcoming milestone.
project-linked-tasks = Linked tasks
project-no-linked-tasks = No tasks are linked by a dependency yet.
project-blockers = Blockers
project-status-counts = {open} open · {done} complete · {total} total
project-complete-preview-title = Open tasks before completing
project-complete-preview-hint = These tasks are still open. Completing the project does not close them.
project-complete-no-open = No open tasks.
project-complete-apply = Mark complete
project-status-cancelled = Status change cancelled. Nothing was saved.
project-status-saving = Saving the new status…
project-status-saved = Status saved. Reloading the project…
project-status-rejected = The status change was rejected: {error}. The project and its tasks are unchanged.
slides-delete-confirm = Diese Präsentation löschen?
slides-deleted = Präsentation gelöscht
slides-delete-failed = Löschen fehlgeschlagen: {error}

# #3474 — campaign audience, validation and contextual Chat.
campaigns-audience-title = Zielgruppe
campaigns-audience-all = Alle zulässigen Kontakte
campaigns-audience-all-source = Alle Kontakte
campaigns-audience-eligible = zulässig
campaigns-audience-suppressed = wegen Einwilligung ausgeschlossen
campaigns-audience-sample = Empfängervorschau
campaigns-audience-pick-list = Wählen Sie eine Liste, um Ausschlüsse exakt zu berechnen.
campaigns-audience-calculating = Zielgruppe wird berechnet…
campaigns-audience-ready = Berechtigung neu berechnet: {eligible} zulässig, {excluded} ausgeschlossen.
campaigns-audience-denied = Keine Berechtigung für diese Zielgruppenvorschau. Planung bleibt gesperrt.
campaigns-audience-unavailable = Zielgruppenvorschau nicht verfügbar. Planung bleibt bis zur Rückkehr gesperrt.
campaigns-audience-load-failed = Listen nicht verfügbar. Zielgruppenzahlen können nicht angezeigt werden.
campaigns-audience-no-matches = Keine zulässigen Empfänger für diese Zielgruppe.
campaigns-audience-ready-frequency = Eligibilität neu berechnet: {eligible} geeignet, {held} durch das Frequenzlimit zurückgehalten, {excluded} ausgeschlossen.
campaigns-frequency-title = Kontaktfrequenz
campaigns-frequency-hint = Zählt qualifizierende Zustellungen über Kampagnen im rollierenden Fenster. Die Vorschau reserviert keine Sendungen.
campaigns-frequency-enable = Ein rollierendes Kontaktlimit anwenden
campaigns-frequency-legend = Rollierende Richtlinie
campaigns-frequency-limit = Nachrichten pro Kontakt
campaigns-frequency-window = Rollierendes Fenster (Tage)
campaigns-frequency-eligible = geeignet
campaigns-frequency-held = durch Frequenz zurückgehalten
campaigns-frequency-suppressed = ausgeschlossen durch Einwilligung
campaigns-frequency-sample = Kontakte, die das Frequenzlimit zurückhält
campaigns-frequency-calculating = Aktuelle Zustellungen werden neu gezählt…
campaigns-frequency-stale = Die Frequenz-Eligibilität ist veraltet. Vor dem Planen neu berechnen.
campaigns-frequency-unavailable = Die Frequenzzahlen konnten nicht berechnet werden. Die Planung bleibt gesperrt, bis sie zurückkehren.
campaigns-frequency-ready = {eligible} geeignet, {held} durch das Frequenzlimit zurückgehalten, {suppressed} durch Einwilligung ausgeschlossen.
campaigns-frequency-next = Der nächste Kontakt wird um {time} geeignet.
campaigns-frequency-none-next = Kein zurückgehaltener Kontakt hat eine spätere Eligibilität.
campaigns-frequency-none-held = Alle passenden Kontakte liegen noch innerhalb des Limits.
campaigns-frequency-held-item = {name} — durch Frequenz zurückgehalten ({exposure} von {limit}), wieder geeignet um {time}.
campaigns-frequency-roster = {matched} passend, {eligible} nach dem Frequenzlimit geeignet.
campaigns-frequency-validation-stale = Die Frequenz-Eligibilität ist veraltet. Vor dem Planen neu berechnen.
campaigns-validation-content = Fügen Sie vor der Planung Nachrichteninhalt hinzu.
campaigns-validation-denied = Zielgruppenvorschau verweigert; Planung nicht erlaubt.
campaigns-validation-unavailable = Zielgruppenberechtigung nicht geprüft; Planung nicht erlaubt.
campaigns-validation-approval = Die Freigabe ist für diese Fassung veraltet.
campaigns-validation-name = Geben Sie der Kampagne vor dem Speichern einen Namen.
campaigns-approval-stale = Diese Fassung entspricht nicht mehr der erfassten Freigabe. Fordern Sie vor der Planung eine neue Prüfung an.
campaigns-approval-already = Diese Kampagne ist bereits freigegeben.
campaigns-approval-delivery = Der Versand hat begonnen. Die Freigabe lässt sich nicht mehr ändern.
campaigns-approval-draft = Nur Entwürfe können geprüft werden.
campaigns-approval-empty = Keine geeigneten Empfänger. Prüfen Sie die Zielgruppe, bevor Sie eine Prüfung anfordern.
campaigns-approval-ended = Die Prüfung ist nicht mehr offen. Prüfen Sie die letzte Entscheidung.
campaigns-approval-changed = Die Kampagne wurde geändert. Prüfen Sie die aktuelle Version vor einem erneuten Versuch.
campaigns-chat-question = Erklären Sie Ausschlüsse und schlagen Sie einen klareren Betreff vor.
campaigns-chat-save-first = Speichern Sie die Kampagne einmal, damit Chat eine Fassungsreferenz erhält.
campaigns-chat-campaign = Kampagne
campaigns-chat-audience = Zielgruppe {eligible} zulässig, {excluded} wegen Einwilligung ausgeschlossen.
campaigns-saving = Wird gespeichert…
campaigns-save-failed = Kampagne konnte nicht gespeichert werden: {message}. Ihr Entwurf bleibt erhalten.
campaigns-load-failed = Diese Kampagne konnte nicht geladen werden. Der Entwurf bleibt unverändert.
campaigns-run-confirm = Diese Kampagne jetzt ausführen?
campaigns-run-started = Die Kampagne läuft jetzt.
campaigns-run-failed = Kampagne konnte nicht gestartet werden: {message}.
campaigns-publish-desc = Verteilung von {name} ({channel}). Test- und Live-Versand bleiben getrennt.
campaigns-no-lists = Keine Listen
campaigns-lists-error = Listen nicht verfügbar
campaigns-pick-list = Wählen Sie eine Empfängerliste.
campaigns-pick-channel = Wählen Sie mindestens einen Kanal.
campaigns-live-ack = Dies ist ein Live-Versand, kein Testversand.
campaigns-live-note = Die Editor-Vorschau ist die einzige Testfläche; Veröffentlichen sendet an die ausgewählte Liste.
campaigns-live-ack-required = Bestätigen Sie vor dem Veröffentlichen den Live-Versand.
campaigns-review-requested = Prüfung angefordert.
campaigns-approval-recorded = Freigabeentscheidung erfasst.
campaigns-delete-confirm = Diese Kampagne dauerhaft löschen?
campaigns-deleted = Kampagne gelöscht.
campaigns-delete-failed = Kampagne konnte nicht gelöscht werden: {message}
campaigns-list-created = Liste erstellt.
campaigns-list-deleted = Liste gelöscht.
campaigns-delete-list-hint = Bestätigen Sie in der Desktop-Shell.
campaigns-preview-subject-empty = Betreff nicht gesetzt
campaigns-preview-message-empty = Ihre Nachricht erscheint hier
campaigns-preview-caption-empty = Ihre Bildunterschrift erscheint hier
campaigns-preview-post-empty = Ihr Beitrag erscheint hier
campaigns-preview-sms-empty = Ihre SMS erscheint hier
campaigns-preview-brand = @ihre.marke
campaigns-preview-page = Ihre Seite
campaigns-preview-generated-image = Generiertes Bild
campaigns-sms-chars = Zeichen
campaigns-sms-split = Zeichen — wird geteilt

# #3509 — project blockers contextual chat
project-blockers-chat = Summarize the blockers for this milestone
project-blockers-context = Project {project} · milestone {milestone}
project-blockers-question = Summarize the blockers for this milestone. Use only this project and its tasks.
project-blockers-placeholder = Ask about the blockers in this project
project-blockers-stale = The project changed. Select the milestone again; the draft was not created.
project-blockers-no-milestone = Select a milestone before summarizing its blockers.
campaigns-image-need-prompt = Beschreiben Sie zuerst das Bild.
campaigns-image-applied = Bild erstellt — es wird automatisch in die {channel}-Vorschau übernommen.
campaigns-image-regenerate-prompt = Neuer Prompt für dieses Bild (neu erzeugen)?
campaigns-ai-need-input = Beschreiben Sie zuerst Ziel und Zielgruppe.
campaigns-ai-draft-ready = KI-Entwurf bereit — prüfen Sie Betreff und Inhalt, dann speichern.
campaigns-instagram-scheduled = Instagram-Kampagne geplant (KI-Inhaltspipeline).
campaigns-instagram-failed = Instagram-Kampagne fehlgeschlagen: {message}

# #3480 — live variable preview in message templates.
templates-live-preview = Live-Vorschau
templates-sample-values = Synthetische Werte — nichts wird gesendet
templates-insert-at-caret = An der Einfügemarke einfügen
templates-ask = Warum fragen
templates-ask-question = Schlagen Sie eine kürzere Version vor, die alle Variablen beibehält.
templates-unresolved = Nicht aufgelöste Felder: {fields}
templates-missing-count = {count} nicht aufgelöst
templates-dirty = Nicht gespeicherte Änderungen
templates-revision = Revision {revision}
templates-preview-empty = Noch nichts zum Anzeigen.
templates-context-revision = Revision: {revision}
templates-context-unresolved = Nicht aufgelöste Felder: {fields}
templates-context-body = Aktueller Text: {body}
templates-access = Sie haben keinen Zugriff mehr auf diese Vorlage.
templates-import-title = Importieren

# Missing keys restored from the UI fallbacks (#i18n gate)
campaigns-delete-list-title = Delete list?
collab-undo-worksheet = Worksheet { $index }
collab-undo-cell = that cell
collab-undo-element = element
collab-undo-slide = Slide { $index }
collab-undo-present = present
collab-undo-deleted = deleted
collab-undo-element-change = Element change
sheet-open-failed-kept = Die vorherige Arbeitsmappe ist weiterhin geöffnet und unverändert. Versuchen Sie erneut, die angeforderte Datei zu öffnen.
sheet-pivot-table = Pivot-Tabelle
sheet-pivot-stale-sheet = Diese Pivot-Tabelle gehört zu einem anderen Arbeitsblatt. Schließen und öffnen Sie sie erneut.
sheet-ai-stale-workbook = Diese KI-Anfrage gehört zu einer anderen Arbeitsmappe. Schließen und öffnen Sie den Assistenten erneut.
sheet-ai-change-range = Bereich ändern
sheet-ai-range-use = Bereich übernehmen
sheet-ai-range-cancel = Auswahl abbrechen
sheet-ai-select-cells = Wählen Sie die Zellen…
sheet-ai-range-updated = KI-Ziel aktualisiert auf {range}
sheet-ai-range-invalid = Geben Sie einen gültigen Bereich ein, z. B. B2:D8.
sheet-ai-waiting = Warten auf den Assistenten…
sheet-ai-cancel-request = Anfrage abbrechen
sheet-ai-request-cancelled = Anfrage abgebrochen.
sheet-ai-offline = Der Assistent ist nicht erreichbar. Prüfen Sie die Verbindung und versuchen Sie es erneut.
sheet-ai-request-error = Der Assistent konnte nicht antworten. Versuchen Sie die Anfrage erneut.
sheet-ai-invalid-proposal = Der Vorschlag des Assistenten konnte nicht gelesen werden.
sheet-ai-unsupported = Der Assistent hat eine Änderung vorgeschlagen, die dieser Dialog nicht anwenden kann.
sheet-ai-discarded = Vorschlag verworfen.
sheet-ai-undone = Änderung rückgängig gemacht.
sheet-ai-undo-failed = Die Änderung konnte nicht rückgängig gemacht werden. Versuchen Sie es erneut.
sheet-ai-apply-failed = Die Änderung wurde nicht gespeichert. Versuchen Sie es erneut.
sheet-ai-applied = Änderung angewendet.
sheet-ai-applying = Vorgeschlagene Änderung wird angewendet…
sheet-ai-stale-preview = Die Zelle hat sich geändert, während der Vorschlag wartete. Aktualisieren Sie ihn vor dem Anwenden.
sheet-ai-empty-cell = (leer)
sheet-ai-refresh-proposal = Vorschlag aktualisieren
sheet-ai-discard = Verwerfen
sheet-ai-proposal = Vorgeschlagene Änderung

# Worksheet rename and cell-note dialogs (#3794)
sheet-tab-rename-title = Rename worksheet
sheet-tab-rename-prompt = Worksheet name
sheet-tab-rename-action = Rename
sheet-tab-rename-empty = Enter a worksheet name.
sheet-tab-rename-duplicate = A worksheet with that name already exists.
sheet-tab-rename-error = The worksheet could not be renamed. Try again.
sheet-tab-rename-offline = You are offline. The worksheet was not renamed.
sheet-note-add = Add note
sheet-note-edit = Edit note
sheet-note-clear = Clear note
sheet-note-clear-error = The note could not be cleared. Try again.
sheet-note-comment = Note
sheet-note-empty = No note on this cell.
sheet-note-error = The note could not be saved. Try again.
sheet-note-offline = You are offline. The note was not saved.
sheet-note-prompt = Note text
sheet-note-save = Save note
sheet-note-dialog-title = Note on { $ref }
sheet-panel-back = Zurück zum Blatt
docs-ai-prompt-required = Schreiben Sie eine Anweisung, bevor Sie die KI fragen.
sheet-cell-update-failed = {cell} konnte nicht aktualisiert werden. Der vorherige Wert wurde beibehalten.
sheet-cell-update-queued = {cell} wurde noch nicht gespeichert — die Änderung steht für die nächste Verbindung in der Warteschlange.
sheet-cell-update-stale = {cell} konnte nicht aktualisiert werden. Die Arbeitsmappe wurde zuerst geändert, daher blieb der vorherige Wert erhalten.

# #3745 — inclusive task duration and the computed schedule values
project-days-value = { $days } T
project-analysis-title = Terminanalyse
project-analysis-late-start = Spätester Start
project-analysis-late-finish = Spätestes Ende
project-analysis-total-float = Gesamtpuffer
project-analysis-free-float = Freier Puffer
project-analysis-elapsed-span = Gesamtdauer
open-chat = Chat öffnen
preview-recent-title = Letzte Vorschauen
entity-chat-suggestions-loading = Vorschläge werden vorbereitet…
entity-chat-suggestions-unavailable = Vorschläge nicht verfügbar – Chat öffnen verwenden oder eigene Frage schreiben.
entity-chat-suggestions-ready = Vorschläge
mail-inline-completion = Nächste Wörter vorschlagen
entity-chat-contextual-title = Fragen zu {app}
entity-chat-open-conversation = Chat öffnen
entity-chat-context-label = Für diese Frage verwendeter Kontext
entity-chat-suggestions = Vorschläge
mail-inline-insert = Vorschlag einfügen
vision-copied = In die Zwischenablage kopiert
vision-copy-all = Alle kopieren
vision-copy-empty = Zuerst Text auswählen
vision-copy-failed = Text konnte nicht kopiert werden
vision-copy-selection = Auswahl kopieren
vision-mode-unavailable = Dieser Modus ist noch nicht verfügbar; Text lesen verwenden.
vision-recognized-text = Erkannter Text
vision-revert-text = Zurücksetzen
vision-text-reverted = Text zurückgesetzt

vision-word-review-heading = Über unsichere Wörter prüfen
vision-word-review-threshold = Wörter unter {percent} % Konfidenz prüfen
vision-word-review-threshold-explanation = Nur Wörter, die das Modul unter diesem Schwellenwert bewertet hat, werden eingereiht. Ein fehlender Wert wird nie als null behandelt.
vision-word-review-remaining = {count} zu prüfen
vision-word-review-done = In diesem Lauf sind keine unsicheren Wörter mehr übrig.
vision-word-review-current = Aktueller Text
vision-word-review-original = Originaltext
vision-word-review-position = Wort {position} von {total}
vision-word-review-confidence = Modulwert: {percent} %
vision-word-review-location = Quellbereich: links {left} %, oben {top} %, Breite {width} %, Höhe {height} %
vision-word-review-no-region = Für dieses Wort wurde kein Quellbereich aufgezeichnet.
vision-word-review-next = Nächstes unsicheres Wort
vision-word-review-keep = Original behalten
vision-word-review-correct = Korrigieren
vision-word-review-undo = Rückgängig
vision-word-review-redo = Wiederholen
vision-word-review-unscored-heading = Wörter ohne Wert
vision-word-review-unscored-hint = Diese Wörter haben keinen Modulwert und werden daher nicht eingestuft. Wählen Sie eines aus und prüfen Sie es an der Quelle.
vision-word-review-no-score = Kein Wert
vision-word-review-trail-heading = Korrekturverlauf
vision-word-review-trail-count = {count} korrigiert
vision-word-review-select = Dieses Wort prüfen
video-image-to-video-check-status = Status prüfen
video-image-to-video-job-restored = Ein früherer Clip ist noch verfügbar. Status prüfen verwenden.
video-image-to-video-new-clip = Weiteren Clip erstellen
video-image-to-video-status-error = Dieser Clip konnte noch nicht geprüft werden. Erneut versuchen.
vibe-git-no-files-selected = Vor dem Commit mindestens eine Datei auswählen.
plugins-find-placeholder = Name oder Befehl
plugins-find-label = Plugin oder Befehl suchen
plugins-find-empty = Kein installiertes Plugin oder Befehl passt zu dieser Suche.
o365-empty-folder-title = Der Ordner ist leer
editor-save-verify-failed = Die neueste Dateiversion konnte nicht geprüft werden. Es wurden keine Änderungen geschrieben.
editor-save-ahead = Gespeichert. Neuere Änderungen bleiben ungespeichert.
editor-save-project-changed = Das aktive Projekt wurde während des Speicherns geändert. Ihr Entwurf bleibt erhalten.
editor-save-buffer-invalid = Diese Datei ist zum Speichern nicht mehr geöffnet. Ihr Entwurf bleibt erhalten.
vibe-deploy-start-failed = Bereitstellung konnte nicht gestartet werden für
vibe-deploy-error = Bereitstellungsfehler für
vibe-db-no-table = keine Tabelle ausgewählt
video-image-to-video-history-no-match = Kein fertiger Clip passt zu dieser Suche.
video-image-to-video-history-search = Fertigen Clip suchen
video-image-to-video-history-search-placeholder = Vorlage oder Prompt suchen
video-image-to-video-history-unknown = Bewegungsclip
video-image-to-video-selection-expired = Die vorherige Vorlage ist nicht mehr verfügbar. Neue Vorlage wählen.
video-image-to-video-history-empty = Es wurden noch keine Clips erstellt.
video-image-to-video-history-error = Letzte Clips konnten nicht geladen werden. Erneut versuchen.
video-image-to-video-history-failed = Dieser Clip ist nicht verfügbar.
video-image-to-video-history-loading = Letzte Clips werden geladen…

# #3799 — Sheet task dialogs: rename worksheet and cell note.
sheet-tab-rename-description = „{ $name }“ in „{ $sheet }“ umbenennen. Zellen, Notizen und Formatierung bleiben erhalten.
sheet-tab-rename-field = Blattname
sheet-tab-rename-hint = Bis zu 31 Zeichen. Namen müssen in dieser Arbeitsmappe eindeutig sein.
sheet-tab-rename-too-long = Verwenden Sie höchstens 31 Zeichen.
sheet-tab-rename-duplicate-name = Ein Blatt namens „{ $name }“ existiert bereits.
sheet-note-description = Die Notiz gehört zu { $ref } und ist für alle sichtbar, die diese Arbeitsmappe öffnen können.
sheet-note-field = Notiz
sheet-note-hint = Fassen Sie sich kurz. Über „Notiz löschen“ im Zellmenü entfernen Sie sie.
sheet-note-required = Geben Sie eine Notiz ein oder verwenden Sie „Notiz löschen“, um sie zu entfernen.

# #4109 — HR review progress: participant roster, private drafts and agreed follow-ups.

hr-review-progress-title = Fortschritt der Beurteilungen
hr-review-progress-hint = Öffnen Sie eine Person, um die datierten Belege zu lesen, Ihren Beitrag hinzuzufügen und Folgemaßnahmen zu vereinbaren.
hr-review-roster-title = Beurteilungsliste
hr-review-loading = Beurteilungen werden geladen…
hr-review-load-error = Beurteilungen konnten nicht geladen werden.
hr-review-retry = Erneut versuchen
hr-review-count = {done} von {total} Beurteilungen abgeschlossen
hr-review-empty-cycle = Kein aktiver Beurteilungszyklus. Starten Sie einen Zyklus, um die Liste zu öffnen.
hr-review-empty-roster = In diesem Zyklus sind noch keine Mitarbeitenden eingetragen.
hr-review-stage-self = Selbsteinschätzung
hr-review-stage-manager = Beurteilung durch die Führungskraft
hr-review-stage-revision = Überarbeitung angefordert
hr-review-stage-completed = Abgeschlossen
hr-review-pending-you = Ihr Beitrag fehlt
hr-review-employee-id = Mitarbeiter-ID
hr-review-reviewer = Beurteilende Person
hr-review-reviewer-change = Beurteilende Person ändern
hr-review-private-restricted = Private Notizen sehen nur die Mitarbeitenden und die zugewiesene beurteilende Person.
hr-review-dated-evidence = Datierte Belege
hr-review-evidence-empty = Noch keine Belege erfasst.
hr-review-employee-input = Beitrag der Mitarbeitenden
hr-review-employee-input-hint = Dieser Entwurf bleibt privat, bis Sie ihn teilen.
hr-review-manager-feedback = Rückmeldung der Führungskraft
hr-review-manager-feedback-hint = Teilen Sie die Rückmeldung, damit die Mitarbeitenden sie lesen können.
hr-review-private-draft = Privater Entwurf
hr-review-shared = Geteilt
hr-review-not-shared = Noch nicht geteilt
hr-review-share = Mit der beurteilenden Person teilen
hr-review-share-feedback = Rückmeldung mit den Mitarbeitenden teilen
hr-review-save-draft = Entwurf speichern
hr-review-save-feedback = Rückmeldung speichern
hr-review-acknowledge = Erhalt bestätigen
hr-review-agree = Zustimmen
hr-review-disagree = Ablehnen
hr-review-agreement-separate = Der Erhalt zu bestätigen bedeutet nicht zuzustimmen.
hr-review-acknowledged = Erhalt bestätigt am {date}
hr-review-followups = Vereinbarte Folgemaßnahmen
hr-review-followup-title = Folgemaßnahme
hr-review-followup-owner = Verantwortlich
hr-review-followup-due = Fällig am
hr-review-followup-add = Folgemaßnahme hinzufügen
hr-review-followup-empty = Noch keine Folgemaßnahmen vereinbart.
hr-review-followup-required = Eine Folgemaßnahme braucht ein Ziel, eine verantwortliche Person und ein Datum.
hr-review-followup-open = Offen
hr-review-followup-done = Erledigt
hr-review-followup-reopen = Wieder öffnen
hr-review-followup-owned-by = Verantwortlich: {owner}
hr-review-followup-due-on = Fällig: {date}
hr-review-request-revision = Überarbeitung anfordern
hr-review-finalize = Beurteilung abschließen
hr-review-stale = Diese Beurteilung wurde anderswo geändert. Ihr Text bleibt erhalten.
hr-review-interrupted = Speichern unterbrochen — Ihr Text ist noch da.
hr-review-resume = Speichern fortsetzen
hr-review-actions-error = Die Beurteilungsaktion konnte nicht gespeichert werden.

# CI i18n remediation
editor-background-conflict = This file has a pending version conflict
editor-recovery-title = RECOVERY
editor-compare-more = Show more
editor-compare-no-changes = No changes
editor-compare-page = Page
editor-conflict-postponed = Conflict postponed
editor-conflict-recheck = Recheck conflict
editor-draft-available = Draft available
editor-draft-base-revision = Base revision
editor-draft-discard = Discard draft
editor-draft-restore = Restore draft
editor-draft-restored = Draft restored
editor-draft-server-changed = The server file changed
editor-draft-unavailable = Draft unavailable

project-load-conflict = { $resource } am { $date }: Kapazität { $capacity }, zugewiesen { $allocated }, Überschuss { $excess }. Beteiligte Aufgaben: { $tasks }.
project-load-incomplete = Die Ressourcenauslastung ist unvollständig. Entscheidungen, die vollständige Daten erfordern, sind deaktiviert.
project-load-last-good = Letzte vollständige Ansicht: { $date }
project-import-unsaved = Der Import wurde nicht dauerhaft gespeichert. Der aktuelle Plan ist unverändert.
project-import-revision-title = Zeitplanimport
project-import-compare-help = Wählen Sie, ob ein neues Projekt erstellt oder diese Datei anhand von Planherkunft und Quell-UID mit dem aktuellen Projekt verglichen wird.
project-import-as-new = Als neu importieren
project-import-compare = Mit aktuellem Projekt vergleichen
project-import-preview-loading = Zeitplan wird verglichen…
project-import-preview-failed = Zeitplan konnte nicht verglichen werden: {error}
project-import-preview-new-title = Vorschau des neuen Projekts
project-import-preview-dates = Projektdaten: {start} – {finish}
project-import-preview-counts = {tasks} Aufgaben · {resources} Ressourcen · {assignments} Zuordnungen · {calendars} Kalender
project-import-preview-create = Projekt erstellen
project-import-preview-hierarchy-detail = Übergeordnete UID {parent} · Gliederungsebene {level}
project-import-preview-milestone-detail = Meilenstein
project-import-preview-unsupported = Nicht unterstützte Felder
project-import-lineage-verified = Planherkunft der Quelle verifiziert
project-import-lineage-uncertain = Planherkunft der Quelle konnte nicht verifiziert werden
project-import-lineage-mismatch = Anderer Quellplan — als neu importieren
project-import-changes-summary = Hinzugefügt {added} · verschoben {moved} · geändert {changed} · gelöscht {deleted} · konfliktbehaftet {conflicting}
project-import-already-applied = Diese Revision ist bereits angewendet; ein erneutes Anwenden erstellt keine weitere Revision.
project-import-duplicate-uids = Doppelte Quell-UIDs
project-import-unresolved-references = Unaufgelöste Verweise
project-import-entity = Entität
project-import-source-uid = Quell-UID
project-import-row = Zeile
project-import-details = Details
project-import-change-added = Hinzugefügt
project-import-change-moved = Verschoben
project-import-change-changed = Geändert
project-import-change-deleted = Gelöscht
project-import-change-conflicting = Konflikt
project-import-change-unchanged = Unverändert
project-import-pending-decisions = Erforderliche Entscheidungen
project-import-choose-decision = Entscheidung wählen…
project-import-apply-revision = Revision anwenden
project-import-decision-required = Wählen Sie vor dem Anwenden für jede konfliktbehaftete oder unaufgelöste Zeile eine Entscheidung.
project-import-applied = Revision {revision} als eine dauerhafte Änderung angewendet.
project-import-decision-accept-uncertain-lineage = Trotzdem nach Quell-UID vergleichen
project-import-decision-import-as-new = Als neues Projekt importieren
project-import-decision-skip-duplicates = Spätere doppelte UIDs überspringen
project-import-decision-keep-local = Lokale Istwerte behalten
project-import-decision-use-incoming = Eingehende Istwerte verwenden
project-import-decision-remove = Genehmigte Arbeit entfernen
project-import-decision-keep = Genehmigte Arbeit behalten

# #4278 / #4279 / #4281 — baselines, actuals, earned value and engineering views
project-view-variance = Variance
project-view-earned-value = Earned Value
project-command-bar = Project commands
project-presets-label = Engineering view
project-preset-entry = Entry
project-preset-tracking = Tracking Gantt
project-preset-variance = Variance
project-preset-resource-usage = Resource Usage
project-reset-default = Reset to default
project-task-commands = Task commands
project-cmd-insert = Insert
project-cmd-indent = Indent
project-cmd-outdent = Outdent
project-cmd-link = Link
project-cmd-unlink = Unlink
project-cmd-undo = Undo
project-cmd-redo = Redo
project-tracking-toolbar = Baseline and actuals
project-status-date = Status date
project-baseline-slot = Baseline slot
project-save-baseline = Save approved baseline
project-reschedule-remaining = Move remaining work
project-handover-report = Handover report
project-import-csv = Open
project-col-id = ID
project-col-indicators = Indicators
project-col-mode = Task mode
project-col-wbs = WBS
project-col-start = Start
project-col-finish = Finish
project-col-predecessors = Predecessors
project-col-resources = Resource names
project-select-to-view-variance = Select a project with an approved baseline to view variance
project-select-to-view-earned-value = Select a project to view earned value
project-task-mode-manual = Manual
project-task-mode-auto = Auto scheduled
project-expand-summary = Expand summary
project-collapse-summary = Collapse summary
project-physical-short = phys
project-work-short = work
project-indicator-milestone = Milestone
project-indicator-baseline = Baselined
project-indicator-actual = Actuals recorded
project-indicator-error = Cell error
project-predecessor-parse-error = Use expressions like 7FS+2d or 12SS-4h.
project-predecessor-row-missing = Predecessor row { $id } does not exist.
project-predecessor-duplicate = Predecessor { $id } is listed more than once.
project-predecessor-cycle = That dependency creates a cycle.
project-predecessor-self = A task cannot depend on itself.
project-impact-preview = Preview: finish { $before } → { $after }; { $changed } critical milestone(s) changed.
project-impact-span = Span { $before }d → { $after }d.
project-impact-saved = Saved — { $finish }.
project-duration-invalid = Duration must be a whole number of working days.
project-progress-invalid = Progress must be between 0 and 100.
project-date-invalid = Enter a date as YYYY-MM-DD.
project-date-order = Finish cannot be before start.
project-task-update-failed = Could not save the task change.
project-tasks-label = tasks
project-new-task-name = New task
project-task-inserted = Task inserted.
project-indent-first = The first row cannot be indented.
project-indent-done = Task indented.
project-outdent-done = Task outdented.
project-link-needs-predecessor = Select a task with a previous row to link.
project-undo-failed = Could not undo the change.
project-undo-done = Undo applied as one operation.
project-undo-empty = Nothing to undo.
project-redo-empty = Nothing to redo.
project-baseline-empty = empty
project-baseline-bar-label = Baseline { $slot } r{ $revision }: { $start } → { $end }
project-gantt-bar-aria = { $name }, { $start } to { $finish }, { $percent }% complete
project-status-line-label = Status date { $date }
project-loading-variance = Loading variance…
project-variance-unavailable = Approve a baseline before comparing variance.
project-tracking-variance-title = Tracking variance
project-baseline-summary = Approved baseline { $slot } ({ $name }) revision { $revision } · approved by { $approver } · status date { $status }
project-original-task-count = Original task count (baseline): { $count }
project-current-task-count = Current task count: { $count }
project-total-finish-variance = Finish variance
project-total-work-variance = Work variance
project-total-cost-variance = Cost variance
project-working-days = working days
project-overdue-milestones = Overdue milestones
project-baseline-start = Baseline start
project-baseline-finish = Baseline finish
project-working-day-delta = Working-day delta
project-work-delta = Work delta
project-cost-delta = Cost delta
project-accountable-owner = Accountable owner
project-variance-reason = Approval reason: { $reason }
project-metric-undefined = Undefined
project-evc-chart-label = Cumulative planned and actual cost by reporting period ({ $currency })
project-evc-legend = Planned value / earned value / actual cost
project-evc-revision = Project revision { $revision } · Reporting date { $date }
project-evc-measures-label = Performance measures for Goals
project-evc-goal-key-result = Goal key result ID
project-evc-export-snapshot = Export snapshot
project-evc-exporting = Exporting reporting snapshot…
project-evc-exported = Reporting snapshot exported.
project-evc-export-failed = Could not export the reporting snapshot: { $error }
project-evc-publish-goals = Publish selected to Goals
project-evc-publishing = Publishing selected measures…
project-evc-published = Published { $count } measure(s) at project revision { $revision }, reporting date { $date }.
project-evc-publish-failed = Could not publish measures.
project-evc-select-measure = Select at least one performance measure.
project-evc-published-title = Published measures
project-evc-no-publications = No measures have been published to Goals yet.
project-evc-missing-inputs = Missing inputs
project-evc-work-intervals = Work intervals
project-evc-published-measure = Measure
project-evc-published-value = Value
project-evc-published-unit = Unit
project-evc-published-revision = Project revision
project-evc-published-date = Reporting date
project-evc-published-baseline = Baseline revision
project-loading-earned-value = Loading earned value…
project-earned-value-unavailable = Earned value is unavailable for this project.
project-earned-value-title = Earned value report
project-evc-source = Status date { $status } · Approved baseline { $slot } r{ $revision } · Currency { $currency } · Method { $method }
project-evc-missing-baseline = No approved baseline is available; planned value and baseline-based figures are incomplete.
project-evc-bac = Budget at completion
project-evc-pv = Planned value
project-evc-ev = Earned value
project-evc-ac = Actual cost
project-evc-sv = Schedule variance (cost units)
project-evc-cv = Cost variance
project-evc-spi = Schedule performance index
project-evc-cpi = Cost performance index
project-evc-eac = Estimate at completion (constant CPI)
project-evc-etc = Estimate to complete
project-evc-vac = Variance at completion
project-calendar-delay = Calendar delay
project-source-completeness = Source completeness
project-report-warnings = Warnings
project-report-no-warnings = No warnings.
project-evc-packages-title = WBS packages (aggregate amounts)
project-package = Package
project-evc-detail-title = Task, resource and accrual drill-down
project-actual-work = Actual work
project-fixed-cost-accrual = Fixed cost accrual
project-resources-and-rates = Resources / rates
project-save-baseline-title = Save approved baseline: { $slot }
project-save-baseline-hint = Capturing a baseline records a dated, approved revision. Rescheduling later will not overwrite it.
project-baseline-author = Author
project-baseline-reason = Reason
project-baseline-approver = Approved by
project-save-baseline-confirm = Approve and save baseline
project-baseline-fields-required = Enter a reason and an approver to save the baseline.
project-baseline-saving = Saving approved baseline…
project-baseline-save-failed = Could not save the baseline.
project-baseline-saved = Baseline { $slot } revision { $revision } saved.
project-reschedule-title = Move remaining work
project-reschedule-hint = Incomplete work moves to the target working day. Actual work and approved baselines are preserved.
project-move-remaining-to = Move remaining work to
project-reschedule-confirm = Move remaining work
project-status-date-required = Set a status date first.
project-reschedule-saving = Moving remaining work…
project-reschedule-failed = Could not move remaining work.
project-reschedule-done = Moved remaining work on { $count } task(s).
project-handover-exported = Handover report exported for { $slot }.
project-handover-failed = Could not export the handover report: { $error }
project-reset-default-done = Default Entry split view restored.
project-status-date-failed = Could not set the status date.
project-status-date-saved = Status date set to { $date }.
project-edit-conflict = Das Projekt wurde anderswo geändert. Ihr Entwurf bleibt erhalten; laden Sie vor dem Speichern neu.
project-edit-conflict-revisions = Erwartete Revision { $expected }, aktuelle Revision { $current }.
project-predecessor-conflict = Die Abhängigkeit widerspricht einer Einschränkung oder Frist der Aufgabe.
project-row-label = Zeile { $row }
project-redo-done = Wiederherstellen angewendet.
project-paste-done = { $rows } Zeile(n) eingefügt.
project-zoom-day = Tag
project-gantt-week-label = KW { $date }
project-gantt-quarter-label = Q{ $quarter } { $year }
project-gantt-keyboard-hint = Alt+Links/Rechts verschiebt den Balken; Enter wählt die Aufgabe aus.

# #4287 — natürliche Projektplanung als Eingabe
project-intake-open = Zeitplan mit KI erstellen
project-intake-short = KI
project-intake-title = Zeitplan mit KI erstellen
project-intake-hint = Beschreiben Sie das Projekt in natürlicher Sprache. Der Planer erstellt einen bearbeitbaren Entwurf; bis Sie veröffentlichen, werden keine Projektzeilen, Zuweisungen oder Benachrichtigungen bestätigt.
project-intake-suggestions-label = Beispielanfragen
project-intake-example-schedule = Zeitplan erstellen
project-intake-example-schedule-prompt = Erstelle einen Entwicklungszeitplan für ein Verkehrsflugzeug mit 200 Ingenieuren in 36 Monaten.
project-intake-example-allocate = Team zuweisen
project-intake-example-allocate-prompt = Weise das Team nach Rolle zu und zeige, wer überlastet ist.
project-intake-example-delay = Verzögerung erklären
project-intake-example-delay-prompt = Erkläre die Projektverzögerung und was die Frist blockiert.
project-intake-example-compare = Überarbeitete Frist vergleichen
project-intake-example-compare-prompt = Vergleiche die überarbeitete Frist mit der aktuellen Prognose und zeige die Lücke.
project-intake-brief-label = Projektbeschreibung
project-intake-brief-placeholder = Beispiel: Erstelle einen Entwicklungszeitplan für ein Verkehrsflugzeug mit 200 Ingenieuren in 36 Monaten.
project-intake-submit = Entwurf erstellen
project-intake-manual = Mit dieser Beschreibung manuell fortfahren
project-intake-drafts = Entwürfe
project-intake-resume = Fortsetzen
project-intake-no-drafts = Noch keine Planungsentwürfe.
project-intake-nothing-committed = Die Eingabe erstellt keine Projektzeilen, Zuweisungen oder Benachrichtigungen.
project-intake-constraints = Bekannte Einschränkungen
project-intake-name = Entwurfsname
project-intake-start-date = Startdatum
project-intake-target-finish = Enddatum
project-intake-horizon = Horizont (Monate)
project-intake-headcount = Personalobergrenze
project-intake-budget = Budget
project-intake-currency = Währung
project-intake-calendar = Standortkalender
project-intake-calendar-none = Standardkalender
project-intake-calendar-site = Standortkalender
project-intake-save-constraints = Einschränkungen speichern
project-intake-roster = Team
project-intake-roster-count = { $count } Mitglied(er) im Team
project-intake-roster-missing = Kein Team angegeben: nach Rolle planen; namentliche Zuweisungen sind nicht verfügbar.
project-intake-missing-title = Was der Planer noch prüfen muss
project-intake-no-missing = Keine ergebnisändernden Lücken.
project-intake-assumptions = Annahmen und Grenzen
project-intake-tasks = Entwurfsaufgaben
project-intake-followup = Nachfrage oder Änderung
project-intake-followup-placeholder = Fügen Sie eine Einschränkung hinzu oder verfeinern Sie den Entwurf, ohne ihn zu bestätigen.
project-intake-send = Entwurf aktualisieren
project-intake-cancel = Entwurf abbrechen
project-intake-question-label = Fragen, ohne den Plan zu ändern
project-intake-question-placeholder = Wer ist überlastet?
project-intake-ask = Fragen
project-intake-status = Entwurfsstatus
project-intake-cancelled = Entwurf abgebrochen. Nichts wurde in Projekt bestätigt.
project-intake-loading = Entwurf wird geladen…
project-intake-saving = Entwurf wird aktualisiert…
project-intake-asking = Entwurf wird geprüft…
project-intake-error = Der Planungsentwurf konnte nicht aktualisiert werden.
project-intake-unavailable = Die Planung ist nicht verfügbar. Ihre Beschreibung bleibt erhalten; fahren Sie manuell fort.
project-intake-disabled = Die Automatisierung ist deaktiviert. Ihre Beschreibung bleibt erhalten; fahren Sie manuell fort.
project-intake-viewer = Betrachterrechte sind schreibgeschützt. Ihre Beschreibung bleibt erhalten; fahren Sie manuell fort.
project-intake-conflict = Projekt oder Entwurf wurden geändert. Laden Sie den Entwurf neu und versuchen Sie es erneut.
project-intake-question-readonly = Schreibgeschützte Antwort; der Plan wurde nicht geändert.
project-intake-suggest-schedule = Zeitplan mit KI erstellen
project-intake-suggest-allocate = Team zuweisen
project-intake-suggest-delay = Verzögerung erklären
project-intake-suggest-deadline = Überarbeitete Frist vergleichen
project-intake-suggest-overloaded = Wer ist überlastet?
project-intake-suggest-missing = Anzeigen, was vor der Veröffentlichung fehlt

# #4278 — actuals entry, baseline revision comparison and export loss decision
project-record-actuals = Ist-Werte erfassen
project-actuals-title = Ist-Werte erfassen: { $task }
project-actuals-hint = Geben Sie tatsächlichen Fortschritt, Restarbeit und zeitphasige Ist-Stunden ein. Widersprüchliche Werte werden vor dem Speichern gemeldet.
project-actuals-task = Aufgabe
project-actuals-status-date = Statusdatum
project-actuals-start = Tatsächlicher Beginn
project-actuals-finish = Tatsächliches Ende
project-actuals-remaining-duration = Restdauer (Tage)
project-actuals-remaining-work = Restarbeit (Stunden)
project-actuals-physical = Physischer Fertigstellungsgrad
project-actuals-percent-work = Fertigstellungsgrad der Arbeit
project-actuals-percent-complete = Fertigstellungsgrad
project-actuals-work = Zeitphasige Ist-Arbeit (eine Zeile: JJJJ-MM-TT=Stunden)
project-actuals-work-placeholder = 2026-03-02=8
project-actuals-work-invalid = Ist-Arbeitszeile { $line } muss im Format JJJJ-MM-TT=Stunden sein.
project-actuals-number-invalid = { $field } muss eine Zahl sein.
project-actuals-select-task = Wählen Sie zuerst ein Projekt mit einer Aufgabe.
project-actuals-saving = Ist-Werte werden gespeichert…
project-actuals-saved = Ist-Werte für { $task } gespeichert.
project-actuals-failed = Ist-Werte konnten nicht gespeichert werden.
project-actuals-confirm = Ist-Werte speichern
project-baseline-compare-title = Vergleich der Basisrevisionen
project-baseline-compare-summary = Vorherige r{ $previous } ({ $previousApprover }) → neueste r{ $latest } ({ $latestApprover })
project-baseline-compare-changed = { $count } Aufgabe(n) zwischen Revisionen geändert
project-baseline-compare-none = Zwischen den beiden Revisionen haben sich keine Aufgabenwerte geändert.
project-baseline-compare-work = Arbeit
project-baseline-compare-cost = Kosten
project-export-csv-loss = Dieses Format kann genehmigte Baselines oder Tracking-Felder nicht enthalten. Betroffene Zeilen: { $rows }
project-export-csv-ack = Reduzierte CSV trotzdem exportieren
project-total-baseline-work = Basisarbeit
project-total-forecast-work = Prognostizierte Arbeit

# #4276 — task scheduling, constraints and Task Inspector
project-schedule-direction = Planungsrichtung
project-schedule-direction-forward = Ab Projektstart
project-schedule-direction-backward = Ab Projektende
project-schedule-direction-failed = Planungsrichtung konnte nicht geändert werden: { $error }
project-task-inspector = Aufgabeninspektor
project-task-scheduling = Planung
project-task-constraint = Einschränkung
project-task-constraint-date = Einschränkungsdatum
project-task-deadline = Frist
project-task-scheduling-save = Planung speichern
project-task-scheduling-saving = Planung wird gespeichert…
project-task-scheduling-saved = Planung gespeichert.
project-task-scheduling-failed = Planung konnte nicht gespeichert werden: { $error }
project-schedule-rules-ack = Ich verstehe diese Planungsregeln
project-schedule-rules-confirm = Prüfen und bestätigen Sie die Planungsregeln, bevor Sie diese Änderung anwenden.
project-constraint-asap = So früh wie möglich
project-constraint-alap = So spät wie möglich
project-constraint-snet = Start nicht vor
project-constraint-snlt = Start nicht nach
project-constraint-fnet = Ende nicht vor
project-constraint-fnlt = Ende nicht nach
project-constraint-mso = Muss starten am
project-constraint-mfo = Muss enden am
project-link-fs = Ende → Start
project-link-ss = Start → Start
project-link-ff = Ende → Ende
project-link-sf = Start → Ende
project-dependency-state-upcoming = Bevorstehend
project-dependency-state-satisfied = Erfüllt
project-dependency-state-blocking = Blockierend
project-conflict-cycle = Abhängigkeitszyklus
project-conflict-constraint = Einschränkungskonflikt
project-conflict-start-no-later = Start überschreitet spätesten Start
project-conflict-finish-no-later = Ende überschreitet spätestes Ende
project-conflict-deadline = Frist verpasst
project-conflict-negative-float = Negativer Puffer
project-conflict-constraint-date-missing = Einschränkungsdatum fehlt
project-conflict-manual-constraint = Manuelle Aufgabe ignoriert Einschränkung
project-conflict-manual-link = Manuelle Aufgabe ignoriert Verknüpfung
project-conflict-project-finish = Projektende-Konflikt
project-conflict-generic = Planungskonflikt
project-analysis-negative-float = Negativer Puffer
project-inspector-no-conflicts = Keine Planungskonflikte.
project-inspector-none = Kein treibender Vorgänger
project-inspector-delays = Durch diese Aufgabe verzögert
project-inspector-no-milestones = Kein nachfolgender Meilenstein.
project-inspector-driving-predecessor = Treibender Vorgänger
project-inspector-restriction = Steuernde Einschränkung
project-inspector-calendar = Steuernder Kalender
project-inspector-remaining-float = Verbleibender Puffer
project-inspector-dates = Geplanter Start / Abschluss
project-inspector-conflicts = Konflikte
project-inspector-dependencies = Abhängigkeitsstatus
project-inspector-downstream-milestones = Auswirkung auf nachfolgende Meilensteine
project-task-calendar-task = Aufgabenkalender { $uid }
project-task-calendar-project = Projektkalender

project-accelerate-action = Simulate earlier delivery
project-accelerate-months = Months earlier
project-accelerate-title = Earlier delivery scenario
project-accelerate-select-project = Select a project to simulate earlier delivery.
project-accelerate-loading = Simulating earlier delivery…
project-accelerate-unavailable = Simulation unavailable: { $error }
project-accelerate-stale = The preview was discarded because the project changed.
project-accelerate-move-staff = { $task }: { $from } → { $to } ({ $hours }h)
project-accelerate-move-date = { $task }: { $from } → { $to }
project-accelerate-pin = Pin package
project-accelerate-pinned = Pinned: { $tasks }
project-accelerate-goal-line = { $title }: { $baseline } → { $projected }
project-accelerate-gap = Residual gap: { $days } working days (~{ $months } months)
project-accelerate-driving-path = Driving path
project-accelerate-bottleneck = Bottleneck
project-accelerate-peak-load = Peak load
project-accelerate-before = before
project-accelerate-cost-delta = Cost delta
project-accelerate-roster = Roster: { $count } existing people, no headcount increase
project-accelerate-moves = People moved / package changes
project-accelerate-risks = Residual risks
project-accelerate-assumptions = Evidence and assumptions
project-accelerate-goals = Linked Goals milestones
project-accelerate-compare = Compare in Tracking Gantt
project-accelerate-why = Why not earlier?
project-accelerate-approve = Approve selected revision
project-accelerate-reject-all = Reject all alternatives
project-accelerate-revision = Bound to revision { $revision }
project-accelerate-month-rule = Month-end rule: { $rule }
project-accelerate-original = Current finish
project-accelerate-requested = Requested finish
project-accelerate-feasible = Target feasible
project-accelerate-infeasible = Target infeasible
project-accelerate-baseline = Approved baseline
project-accelerate-earliest = Earliest legal finish: { $date }
project-accelerate-controlling = Controlling activities
project-accelerate-approve-required = Explicit approval is required before any change is saved.
project-accelerate-no-candidates = No legal alternative meets the requested date.
project-accelerate-compare-status = Showing { $candidate } against the unchanged plan in Tracking Gantt.
project-accelerate-no-gap = The requested date is already feasible within the existing roster.
project-accelerate-approve-confirm = Apply the selected alternative to the project? The original baseline and actuals are preserved.
project-accelerate-saving = Saving approved revision…
project-accelerate-approve-failed = Could not approve the selected alternative.
project-accelerate-approved = Approved and applied to revision { $revision }.
project-accelerate-rejected = All proposed alternatives rejected; the unchanged plan is kept.

# #4291 — generated Project plan review and exactly-once publication
project-planning-actions = Actions
project-planning-add-recipient = Add recipient
project-planning-approved-revision = Approving revision { $revision }
project-planning-approve-publish = Genehmigen und veröffentlichen
project-planning-assignments = Assignments
project-planning-assumptions = Assumptions
project-planning-before-after = Before { $beforeFinish } / { $beforeCost } → after { $afterFinish } / { $afterCost }
project-planning-binding = Bound to project { $project }, source revision { $source }, availability snapshot { $snapshot }
project-planning-booked = Booked (h)
project-planning-cancel = Cancel draft
project-planning-cancelled = Draft cancelled; nothing was published.
project-planning-capacity = Capacity (h)
project-planning-change-counts = +{ $added } added · -{ $removed } removed · ~{ $changed } changed
project-planning-change-summary = Change summary
project-planning-committed-ids = Committed tasks: { $tasks } · assignments: { $assignments } · resources: { $resources }
project-planning-committed-list = Committed IDs
project-planning-confirm-external = I have separate authorization to send external communications
project-planning-confirm-review = I reviewed the changed proposal and its conflicting rows.
project-planning-conflicts = The plan changed and needs review before publishing:
project-planning-cost-detail = Partial: { $unrated }h unrated, { $unstaffed }h unstaffed
project-planning-critical-path = Critical path
project-planning-dates = Dates
project-planning-dates-affected = Dates affected
project-planning-dates-value = { $start } → { $finish } (target { $target })
project-planning-downstream = Downstream actions
project-planning-draft-meta = Draft revision { $revision } · { $status }
project-planning-edit-failed = Could not update the row: { $error }
project-planning-edit-saved = Plan draft updated.
project-planning-effort = Effort range (h)
project-planning-empty = No generated plan drafts to review.
project-planning-empty-rows = No rows.
project-planning-estimate-cost = Estimated cost
project-planning-estimate-work = Estimated work
project-planning-existing-project = Existing project { $id }
project-planning-export = Export capabilities
project-planning-gantt = Gantt
project-planning-goal-id = Goal ID
project-planning-goal-link = Goal { $goal } (milestone { $milestone })
project-planning-goal-required = Enter a Goal ID for every selected milestone link.
project-planning-goals-links = Goals links
project-planning-goals-preview = Selected milestone links: { $count }. Publishing never accepts a gate, changes a KPI or replaces an approved target.
project-planning-hours = Hours
project-planning-load-failed = Could not load the plan draft.
project-planning-loading = Loading plan draft…
project-planning-locked = Locked
project-planning-milestones = Dated milestones
project-planning-missing = Missing evidence and invalid inputs
project-planning-mpp-label = Native MPP: { $state }
project-planning-new-project = New project
project-planning-no-assumptions = No assumptions recorded.
project-planning-no-overloads = No capacity overloads.
project-planning-notification-queued = Queued after publication.
project-planning-notifications = Optional notifications
project-planning-open = Review plan
project-planning-open-project = Open project
project-planning-overload = Overload (h)
project-planning-overloads = Overloads
project-planning-people = People
project-planning-picker-title = Generated plan drafts
project-planning-pinned = Pinned
project-planning-preview-only = Preview only; not queued.
project-planning-project = Project
project-planning-published = Published revision { $revision } to project { $project }.
project-planning-publish-failed = Could not publish the plan: { $error }
project-planning-publish-progress = Publishing plan…
project-planning-recipient-email = Email
project-planning-recipient-message = Message
project-planning-recipient-name = Name
project-planning-recipient-preview = Preview recipients and content
project-planning-reconciliation = Reconciliation: { $state }
project-planning-remaining = Remaining (h)
project-planning-rerun-done = Selected packages rerun.
project-planning-rerun-failed = Could not rerun packages: { $error }
project-planning-rerun-hint = Selected packages rerun; pinned decisions stay locked.
project-planning-rerun-selected = Rerun selected packages
project-planning-resource = Resource
project-planning-resource-usage = Resource Usage
project-planning-retry-done = Downstream work retried without recreating the project.
project-planning-retry-downstream = Retry failed downstream work
project-planning-role = Role
project-planning-row-error = Row { $row }: { $message }
project-planning-scope = Scope
project-planning-select-goal = Link milestone { $name } to Goal
project-planning-shortfall = Shortfall: { $days } working day(s)
project-planning-supported = supported
project-planning-title = Plan review
project-planning-unfilled = Unfilled roles
project-planning-units = Units
project-planning-unsupported = unsupported
project-planning-week = Week
project-planning-xml-label = Project XML (.xml): { $state }
project-link-filtered = Diese Aufgabe oder dieser Meilenstein ist durch die aktuellen Filter ausgeblendet.
project-link-archived = Diese Aufgabe oder dieser Meilenstein ist archiviert.
project-link-removed = Diese Aufgabe oder dieser Meilenstein gehört nicht mehr zu diesem Projekt.
project-link-inaccessible = Sie können diese Aufgabe oder diesen Meilenstein nicht öffnen.

# #4442 — Veröffentlichung von Stellen, Bewerbungsformular und Sitemap.

## HR-Veröffentlichungssteuerung
hr-vacancy-public-page = Öffentliche Seite
hr-vacancy-publish = Öffentliche Seite veröffentlichen
hr-vacancy-update-public = Öffentliche Seite aktualisieren
hr-vacancy-withdraw-public = Öffentliche Seite zurückziehen
hr-vacancy-publish-title = Öffentliche Stelle veröffentlichen
hr-vacancy-edit-public-title = Öffentliche Stelle bearbeiten
hr-vacancy-public-state = Öffentliche Seite
hr-vacancy-public-published = Öffentliche Seite veröffentlicht
hr-vacancy-public-closed = Von der öffentlichen Website zurückgezogen
hr-vacancy-public-internal = Nur intern — keine öffentliche Seite
hr-vacancy-public-create-hint = Veröffentlichen Sie diese Stelle erst, wenn sie auf der öffentlichen Karriereseite erscheinen soll.
hr-vacancy-public-url = Öffentliche URL
hr-vacancy-public-open = Öffentliche Seite öffnen
hr-vacancy-public-saved = Öffentliche Seite gespeichert.
hr-vacancy-public-save-failed = Öffentliche Seite konnte nicht gespeichert werden.
hr-vacancy-public-withdrawn = Öffentliche Seite zurückgezogen. Neue Bewerbungen sind geschlossen.
hr-vacancy-public-withdraw-failed = Öffentliche Seite konnte nicht zurückgezogen werden.
hr-vacancy-public-withdraw-confirm = Diese öffentliche Seite zurückziehen? Neue Bewerbungen werden sofort gestoppt.
hr-vacancy-employer-label = Arbeitgeber
hr-vacancy-description-label = Beschreibung
hr-vacancy-duties-label = Aufgaben
hr-vacancy-location-label = Ort
hr-vacancy-work-mode-label = Arbeitsmodell
hr-vacancy-work-mode-onsite = Vor Ort
hr-vacancy-work-mode-hybrid = Hybrid
hr-vacancy-work-mode-remote = Remote
hr-vacancy-employment-type-label = Anstellungsart
hr-vacancy-employment-temporary = Befristet
hr-vacancy-language-label = Sprache der öffentlichen Seite
hr-vacancy-deadline-label = Bewerbungsfrist
hr-vacancy-deadline-hint = Optional. Nach diesem Datum werden keine Bewerbungen mehr angenommen.
hr-vacancy-employer-required = Geben Sie den Namen des Arbeitgebers an.
hr-vacancy-description-required = Geben Sie eine Beschreibung an.
hr-vacancy-duties-required = Geben Sie die Aufgaben an.
hr-vacancy-location-required = Geben Sie einen Ort an oder wählen Sie Remote.
hr-vacancy-publish-note = Veröffentlichen erstellt eine öffentliche Seite. Interne HR-Notizen bleiben privat.
hr-vacancy-internal-note-public = Als interne Stelle gespeichert. Es wird keine öffentliche Seite erstellt, bis Sie sie ausdrücklich veröffentlichen.
hr-vacancy-applications-title = Bewerbungen
hr-vacancy-applications-count = { $count } Bewerbungen
hr-vacancy-applications-empty = Noch keine Bewerbungen erhalten.
hr-vacancy-applications-restricted = Bewerbungen erfordern HR-Administratorzugriff.
hr-vacancy-applications-load-failed = Bewerbungen konnten nicht geladen werden.
hr-vacancy-applications-derived-note = Die Zahlen stammen aus den für diese Stelle gespeicherten Bewerbungen. Phasen für Vorauswahl, Interview und Einstellung werden nicht gespeichert.
hr-vacancy-applications-col-name = Kandidat
hr-vacancy-applications-col-email = E-Mail
hr-vacancy-applications-col-date = Eingegangen

## Öffentliche Karriereseiten
hr-careers-open-positions = Offene Stellen
hr-careers-list-description = Offene Stellen in dieser Organisation.
hr-careers-list-empty-note = Für diese Organisation sind keine Stellen veröffentlicht.
hr-careers-no-openings = Derzeit keine offenen Stellen.
hr-careers-back = Alle offenen Stellen
hr-careers-employer = Arbeitgeber
hr-careers-department = Abteilung
hr-careers-location = Ort
hr-careers-location-remote = Remote
hr-careers-work-mode = Arbeitsmodell
hr-careers-work-mode-onsite = Vor Ort
hr-careers-work-mode-hybrid = Hybrid
hr-careers-work-mode-remote = Remote
hr-careers-employment-type = Anstellungsart
hr-careers-employment-full-time = Vollzeit
hr-careers-employment-part-time = Teilzeit
hr-careers-employment-contractor = Auftragnehmer
hr-careers-employment-intern = Praktikant
hr-careers-employment-temporary = Befristet
hr-careers-posted = Veröffentlicht am
hr-careers-deadline = Bewerbung bis
hr-careers-about = Über die Stelle
hr-careers-duties = Aufgaben
hr-careers-apply-title = Auf diese Stelle bewerben
hr-careers-contact-hint = Wir nutzen Ihre Kontaktdaten nur zur Prüfung und Beantwortung dieser Bewerbung.
hr-careers-privacy = Name, E-Mail, Telefon und Nachricht werden nur für diese Stelle gespeichert und sind nur autorisierten HR-Prüfern sichtbar.
hr-careers-label-name = Vollständiger Name
hr-careers-label-email = E-Mail
hr-careers-label-phone-optional = Telefon (optional)
hr-careers-label-message-optional = Anschreiben (optional)
hr-careers-form-errors = Bitte korrigieren Sie die markierten Felder.
hr-careers-submit = Bewerbung senden
hr-careers-confirmation = Danke — Ihre Bewerbung ist eingegangen.
hr-careers-confirmation-note = Sie können diese Seite schließen. Wir kontaktieren Sie über die angegebenen Daten.
hr-careers-closed-title = Stelle geschlossen
hr-careers-closed-message = Diese Stelle nimmt keine Bewerbungen mehr an.
hr-careers-not-found-title = Stelle nicht gefunden
hr-careers-not-found-message = Diese Stelle existiert nicht oder ist nicht verfügbar.
hr-careers-rate-limited-title = Zu viele Anfragen
hr-careers-rate-limited-message = Bitte warten Sie einen Moment, bevor Sie erneut senden.
hr-careers-unavailable-title = Vorübergehend nicht verfügbar
hr-careers-unavailable-message = Die Karriereseite konnte derzeit nicht geladen werden.
hr-careers-error-name = Geben Sie Ihren vollständigen Namen an.
hr-careers-error-email = Geben Sie eine gültige E-Mail-Adresse an.
hr-careers-error-phone = Geben Sie eine gültige Telefonnummer an.
hr-careers-error-message = Das Anschreiben ist zu lang.
hr-careers-error-long = Dieses Feld ist zu lang.

# Missing user-facing strings added for UI coverage
editor-shared-leave-recovery = Beenden Sie die gemeinsame Bearbeitung, bevor Sie einen lokalen Entwurf wiederherstellen.
project-intake-summary = { $tasks } Aufgabe(n), prognostiziertes Ende { $finish }, Revision { $revision }
slides-files-new = Neue Präsentation
slides-open-device = Vom Gerät öffnen
slides-open-drive = Aus Drive öffnen
slides-open-recent = Zuletzt verwendet
slides-files-actions = Präsentationsaktionen
slides-files-search-label = Präsentationen suchen
slides-files-search-placeholder = Präsentationen suchen
slides-files-empty-recent = Keine kürzlich geöffneten Präsentationen.
slides-files-browse = Durchsuchen
slides-files-empty = Noch keine Präsentationen. Erstellen Sie eine neue oder öffnen Sie eine PowerPoint-Datei von diesem Gerät oder Drive.
slides-files-permission = Melden Sie sich an, um Ihre Präsentationen zu sehen.
slides-files-unavailable = Präsentationen sind derzeit nicht verfügbar. Prüfen Sie Ihre Verbindung und versuchen Sie es erneut.
slides-files-read-failure = Die Präsentationsliste konnte nicht gelesen werden. Versuchen Sie es erneut.
slides-file-last-opened-unknown = unbekannt
slides-file-meta = Quelle: Drive · Zuletzt geöffnet: {when} · Ort: Mein Drive
slides-file-actions-menu = Dateiaktionen
slides-files-search-empty = Keine Präsentationen entsprechen Ihrer Suche.
slides-drive-loading = Dateien aus Drive werden geladen…
slides-drive-empty = Keine PowerPoint-Dateien in Drive.
slides-drive-file-meta = Drive · {location}
slides-zoom-reset = 100%
slides-filmstrip-save-order = Reihenfolge speichern
campaigns-action-pause = Pausieren
campaigns-action-download-eml = EML herunterladen
campaigns-eml-unavailable = Für diese Kampagne ist kein EML-Snapshot gespeichert.
campaigns-action-resume = Fortsetzen
campaigns-action-stop = Stoppen
campaigns-add-recipients = Empfänger hinzufügen
campaigns-add-recipients-prompt = Empfänger-E-Mails durch Kommas oder Zeilen getrennt hinzufügen
campaigns-add-recipients-empty = Geben Sie mindestens eine E-Mail-Adresse ein.
campaigns-recipients-added = {added} Empfänger hinzugefügt; {skipped} Duplikate übersprungen.
campaigns-add-recipients-failed = Empfänger konnten nicht hinzugefügt werden: {message}
campaigns-add-recipients-invalid = Diese E-Mail-Adressen sind ungültig: {list}
campaigns-control-failed = Kampagne konnte nicht aktualisiert werden: {message}
campaigns-paused = Kampagne pausiert.
campaigns-resumed = Kampagne fortgesetzt.
campaigns-stopped = Kampagne gestoppt.
campaigns-control-done = Kampagne aktualisiert.
project-import-preview-source-kind = Quelltyp
project-import-preview-schedule-precision = Zeitplangenauigkeit
project-import-preview-save-status = Interner Speicherstatus
project-import-preview-output-filename = Ausgabedateiname
project-import-preview-affected-tasks = Erwartete betroffene Aufgaben
project-import-preview-blocked = Diese Revision kann nicht angewendet werden
project-import-restore-action = Vorherige Revision wiederherstellen
project-import-restored = Vorherige Revision als Revision {revision} wiederhergestellt.
project-import-preview-stale = Die Vorschau ist veraltet. Vergleichen Sie die Revision erneut, bevor Sie sie anwenden.
project-import-approval-required = Vergleichen Sie die Revision erneut, um vor dem Anwenden eine aktuelle Freigabe zu erhalten.
docs-comment = Kommentar
docs-compare-failed = Vergleich fehlgeschlagen: {error}
docs-compare-ids-required = Beide Dokument-IDs sind erforderlich.
docs-compare-no-differences = Keine Unterschiede gefunden.
docs-compare-running = Wird verglichen…
docs-export-replacements = Ersetzungen angewendet: {count}
docs-open-from-drive-failed = Öffnen aus Drive fehlgeschlagen: {error}
docs-opened-from-drive = Aus Drive geöffnet
docs-page-count = {count} Seite(n)
docs-status-offline = offline
docs-status-online = online
docs-word-count = {count} Wort/Wörter
sheet-advanced-ranges = Erweiterte Aktionen
sheet-ai-assistant = KI-Assistent
sheet-array-formulas = Matrixformeln
sheet-bold = Fett
sheet-charts = Diagramme
sheet-comments = Kommentare
sheet-conditional-format = Bedingte Formatierung
sheet-custom-format = Benutzerdefiniertes Zahlenformat
sheet-data-validation = Datenvalidierung
sheet-external-links = Externe Links
sheet-find-replace = Suchen & Ersetzen
sheet-insert-chart = Diagramm einfügen
sheet-invalid-value = Ungültiger Wert
sheet-italic = Kursiv
sheet-loading = Wird geladen...
sheet-merge-cells = Zellen verbinden
sheet-merge-refresh-failed = Tabelle konnte nach dem Verbinden nicht aktualisiert werden
sheet-my-sheets = Meine Tabellen
sheet-named-ranges = Benannte Bereiche
sheet-new = + Neu
sheet-none = Noch keine Tabellen. Erstellen Sie eine, um zu beginnen.
sheet-panel-load-error = Fehler beim Laden des Bereichs.
sheet-print = Drucken
sheet-protection = Schutz
sheet-sheets-count = {count} Blatt/Blätter
sheet-sidebar-load-error = Fehler beim Laden der Tabellen.
sheet-sidebar-load-first = Laden Sie zuerst eine Tabelle.
sheet-strikethrough = Durchgestrichen
sheet-tab-add = Neues Arbeitsblatt
sheet-tab-confirm-delete = Arbeitsblatt {name} löschen?
sheet-tab-delete = Arbeitsblatt löschen
sheet-underline = Unterstrichen
sheet-untitled = Unbenannte Tabelle
sheet-validations = Validierungen
slides-save-failed = Speichern fehlgeschlagen: {error}
slides-saving = Wird gespeichert…
tasks-status-awaiting = Ausstehend
tasks-status-blocked = Blockiert
tasks-status-complete = Abgeschlossen
tasks-status-paused = Pausiert
tasks-status-running = Läuft
slides-ai-failed = Folien konnten nicht erstellt werden. Erneut versuchen.
slides-ai-generating = Folien werden erstellt…
slides-ai-prompt-required = Beschreiben Sie die Präsentation, bevor Sie fortfahren.
slides-input-destination = die Folienpräsentation
slides-default-title = Präsentation ohne Titel
slides-opened = Präsentation geöffnet
slides-deck-not-found = Präsentation nicht gefunden
slides-open-file = Die Datei
slides-open-permission = Melden Sie sich an, um { $file } zu öffnen. Ihr aktuelles Deck wurde nicht geändert.
slides-open-too-large = { $file } ist zu groß für den Import. Ihr aktuelles Deck wurde nicht geändert.
slides-open-drive-missing = { $file } wurde in Drive nicht gefunden. Ihr aktuelles Deck wurde nicht geändert.
slides-open-offline = Sie scheinen offline zu sein. { $file } wurde nicht geöffnet und Ihr aktuelles Deck wurde nicht geändert — versuchen Sie es erneut, sobald Sie verbunden sind.
slides-open-invalid = { $file } konnte nicht geöffnet werden. Die Datei ist möglicherweise beschädigt, passwortgeschützt oder kein unterstützter Präsentationsdateityp. Ihr aktuelles Deck wurde nicht geändert.
slides-open-temporary = { $file } konnte gerade nicht geöffnet werden. Ihr aktuelles Deck wurde nicht geändert — versuchen Sie es erneut.
slides-open-failed = { $file } konnte nicht geöffnet werden. Ihr aktuelles Deck wurde nicht geändert.
slides-open-unsupported = { $file } ist keine unterstützte Präsentationsdatei. Wählen Sie eine .pptx-Datei.
slides-open-cancelled = Öffnen abgebrochen — Ihr aktuelles Deck wurde beibehalten.
slides-open-importing = { $file } wird importiert…
slides-opened-from-drive = Aus Drive geöffnet

timeclock-overtime-request = Überstunden beantragen
timeclock-reason = Grund
timeclock-employee = Mitarbeiter
timeclock-requested = Überstundenantrag gesendet.
timeclock-send-failed = Der Antrag konnte nicht gesendet werden.
timeclock-network-error = Netzwerkfehler. Bitte erneut versuchen.
timeclock-refresh = Aktualisieren
timeclock-team = Team
timeclock-reports = Berichte
timeclock-timezone = Zeitzone
timeclock-service-unavailable = Dienst nicht verfügbar
timeclock-title = Elektronische Stempeluhr
timeclock-tab-records = Einträge
timeclock-tab-overtime = Überstunden
timeclock-tab-justifications = Begründungen
timeclock-tab-schedule = Dienstplan
timeclock-tab-holidays = Feiertage
timeclock-tab-audit = Prüfung
timeclock-date = Datum
timeclock-hours = Stunden
timeclock-loading-panel = Übersicht wird geladen…

# semantic i18n key (#2542)
timeclock-employee-placeholder = Mitarbeiter-UUID
timeclock-employee-selection-invalid = Wählen Sie einen Mitarbeiter aus oder geben Sie eine gültige Mitarbeiter-ID ein.

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
timeclock-state-empty-title = Noch keine Einträge
timeclock-state-empty-desc = Stempeln Sie ein; dieses Dashboard zeigt Tag, Überstunden und Genehmigungen.

# #3534 — next punch and reconciled workday timeline
timeclock-next-punch = Nächster Stempel
timeclock-punch-in = Einstempeln
timeclock-punch-out = Ausstempeln
timeclock-break-start = Pause starten
timeclock-break-end = Pause beenden
timeclock-worked-today = Heute gearbeitet
timeclock-break-today = Pausen heute
timeclock-day-state = Tagesstatus
timeclock-day-open = Im Dienst
timeclock-day-closed = Tag abgeschlossen
timeclock-timeline-title = Tagesverlauf
timeclock-timeline-empty = Heute noch keine Stempel.
timeclock-select-employee = Wählen Sie einen Mitarbeiter, um den nächsten Stempel zu sehen.
timeclock-overtime-close-pending = Ein Überstundenantrag wird noch gesendet. Das Schließen hat nur das Formular ausgeblendet.
timeclock-overtime-sent-for = Überstundenantrag für {employee} am {date} gesendet.
timeclock-overtime-refused-for = Der Überstundenantrag für {employee} am {date} wurde abgelehnt.
timeclock-overtime-unconfirmed-for = Die Zustellung für {employee} am {date} konnte nicht bestätigt werden. Prüfen Sie Überstunden.

# #4038 — a repeated submit reuses the pending overtime request
timeclock-overtime-sending = Die Überstundenanfrage wird gesendet. Beim Schließen dieses Dialogs bleibt sie ausstehend.
timeclock-overtime-unconfirmed = Die Zustellung konnte nicht bestätigt werden. Prüfen Sie Überstunden, bevor Sie erneut senden.

# #4782 — report generation and localized fragment surfaces
timeclock-tabs-label = Bereiche der Zeiterfassung
timeclock-report-generate = Bericht erstellen
timeclock-report-sending = Bericht wird erstellt…
timeclock-report-generated = Bericht für {period} erstellt.
timeclock-report-failed = Bericht konnte nicht erstellt werden: {error}
timeclock-records-empty = Keine Einträge in diesem Zeitraum.
timeclock-overtime-empty = Keine Überstunden beantragt.
timeclock-reports-empty = Noch keine Berichte erstellt.
timeclock-approve = Genehmigen
timeclock-col-status = Status
timeclock-col-actions = Aktionen
timeclock-col-period = Zeitraum
timeclock-col-total-hours = Gesamtstunden
timeclock-col-overtime-hours = Überstunden
timeclock-col-employees = Mitarbeiter
timeclock-col-generated-at = Erstellt am
timeclock-records-count = {count} Einträge
timeclock-status-open = Offen
timeclock-status-complete = Abgeschlossen
timeclock-status-pending = Ausstehend
timeclock-status-approved = Genehmigt
timeclock-status-rejected = Abgelehnt
timeclock-clock-in-recorded = Einstempeln erfasst
timeclock-clock-out-recorded = Ausstempeln erfasst
timeclock-break-start-recorded = Pausenbeginn erfasst
timeclock-break-end-recorded = Pausenende erfasst
timeclock-punch-failed = Stempeln fehlgeschlagen: {error}

# #4531 — reconciled task allocations, shifts, breaks and verified identity
timeclock-allocation-title = Aufgabenzeitkonten
timeclock-allocation-sign-in = Melden Sie sich an, um Aufgabenstunden zu erfassen.
timeclock-allocation-cross-branch = Dieser Mitarbeiter oder diese Aufgabe ist im aktuellen Arbeitsbereich nicht verfügbar.
timeclock-allocation-unlinked = Ihr Konto ist nicht für diesen Mitarbeiter verifiziert. Die Anwesenheit bleibt verfügbar, Aufgabenstunden können jedoch nicht gutgeschrieben werden.
timeclock-allocation-ambiguous = Mehr als ein Mitarbeitereintrag passt zu Ihrem Konto. Die Anwesenheit bleibt verfügbar; bitten Sie einen Administrator, die Verknüpfung vor der Zuweisung von Aufgabenstunden zu klären.
timeclock-allocation-delegated = Sie können für diesen Mitarbeiter stempeln, Aufgabenstunden bleiben jedoch beim Konto des Mitarbeiters.
timeclock-allocation-open = Offene Schicht (vorläufig)
timeclock-allocation-break = Pause (zählt nicht als Arbeit)
timeclock-allocation-confirmed = Bestätigt
timeclock-allocation-unassigned = Nicht zugewiesen
timeclock-allocation-pending = Nachgelagerte Aktualisierung ausstehend; Abgleich erneut versuchen.
timeclock-allocation-retry = Abgleich erneut versuchen
timeclock-allocation-switch = Aufgabe wechseln
timeclock-allocation-resume = Aufgabe fortsetzen
timeclock-allocation-none = Keine Aufgabe ausgewählt; die Zeit bleibt nicht zugewiesen, bis Sie eine Aufgabe wählen.
timeclock-allocation-error = Aufgabenstunden konnten nicht aktualisiert werden. Erneut versuchen.
timeclock-allocation-stale = Dieser Arbeitstag wurde in einem anderen Fenster geändert. Aktualisieren und erneut versuchen.
timeclock-allocation-on-break = Sie befinden sich in einer Pause. Wählen Sie nach der Pause eine Aufgabe zum Fortsetzen.
timeclock-allocation-not-clocked-in = Stempeln Sie ein, um Aufgabenstunden zu erfassen.
timeclock-allocation-task-unavailable = Diese Aufgabe ist nicht mehr verfügbar. Wählen Sie eine andere; die aktuelle Aufgabe können Sie weiterhin beenden.
timeclock-allocation-conflict = Diese Aufgabenaktualisierung steht im Konflikt mit einer früheren Anfrage. Aktualisieren und erneut versuchen.
timeclock-allocation-choose-task = Aufgabe wählen…
timeclock-allocation-start = Aufgabe starten
timeclock-allocation-stop = Aufgabe beenden
timeclock-allocation-assigned = Heute zugewiesen
timeclock-allocation-worked = Heute gearbeitet
timeclock-allocation-running = Laufende Aufgabe
timeclock-allocation-open-task = Aufgabe öffnen
timeclock-allocation-task = Aufgabe
timeclock-allocation-minutes = Minuten
timeclock-allocation-state = Status
timeclock-allocation-refresh = Aktualisieren
timeclock-allocation-saving = Aufgabenstunden werden gespeichert…
timeclock-allocation-unconfirmed = Die Zustellung konnte nicht bestätigt werden. Erneut versuchen, um dieselbe Aktualisierung zu wiederholen.
timeclock-allocation-reconciled = Aufgabenstunden abgeglichen.

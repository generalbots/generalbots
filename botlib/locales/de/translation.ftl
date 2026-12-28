# =============================================================================
# General Bots — de — Übersetzungswerkstatt (#3096)
#
# English is the source of truth: botlib/locales/en/translation.ftl owns the
# keys; this file only translates them, never invents one.
# =============================================================================

# -----------------------------------------------------------------------------
# Aufbau
# -----------------------------------------------------------------------------
translation-title = Übersetzung
translation-subtitle = Übersetzen Sie ein Dokument, prüfen Sie jedes Segment und geben Sie eine Version frei.
translation-refresh = Aktualisieren
translation-new-draft = Neuer Entwurf
translation-review = Prüfung
translation-drafts = Entwürfe
translation-drafts-empty = Noch kein Entwurf.
translation-segments = Segmente
translation-segments-empty = Dieser Entwurf hat keine Segmente.
translation-segments-count = Segmente: { $count }
translation-review-empty = Starten Sie einen Entwurf oder wählen Sie einen aus der Liste.
translation-versions = Versionen
translation-versions-empty = Noch keine freigegebene Version.
translation-export-empty = Noch nichts zu exportieren.

# -----------------------------------------------------------------------------
# Eingabebereich
# -----------------------------------------------------------------------------
translation-field-title = Titel
translation-field-title-placeholder = Entwurf ohne Titel
translation-field-source = Ausgangstext
translation-field-source-placeholder = Fügen Sie den zu übersetzenden Text ein
translation-field-source-language = Ausgangssprache
translation-field-target-language = Zielsprache
translation-field-strategy = Strategie
translation-field-mode = Modus
translation-field-glossaries = Glossare
translation-field-glossary-name = Name des Glossars
translation-field-glossary-terms = Begriffe
translation-field-glossary-terms-placeholder = Ein Begriff pro Zeile: Quelle = Ziel
translation-mode-fast = Schnell
translation-mode-faithful = Genau
translation-mode-hint = Schnell übersetzt in einem Durchgang. Genau erzwingt das Glossar in jedem Segment.
translation-glossary-new = Terminologie hinzufügen
translation-glossary-none = Noch kein Glossar.
translation-glossary-required = Der genaue Modus braucht ein Glossar oder mindestens einen Begriff.
translation-glossary-skipped = Übersprungene Zeilen: { $count }
translation-source-lang-auto = Automatisch erkennen

# -----------------------------------------------------------------------------
# Aktionen
# -----------------------------------------------------------------------------
translation-action-detect = Sprache erkennen
translation-action-start = Entwurf anlegen
translation-action-translate = Übersetzen
translation-action-cancel = Lauf abbrechen
translation-action-approve = Version freigeben
translation-action-save = Speichern
translation-action-restore = Wiederherstellen
translation-action-create-glossary = Glossar speichern
translation-action-export-csv = Als CSV exportieren
translation-action-export-text = Text exportieren

# -----------------------------------------------------------------------------
# Prüfung
# -----------------------------------------------------------------------------
translation-col-position = Position
translation-col-source = Quelle
translation-col-target = Ziel
translation-col-status = Status
translation-detected = Erkannt: { $language } ({ $confidence }%)
translation-detected-none = Sprache noch nicht erkannt.
translation-approve-note = Freigabenotiz
translation-approve-note-placeholder = Was sich geändert hat, für den Verlauf
translation-meta-pair = { $source } nach { $target }
translation-meta-version = Version { $version }
translation-meta-cost = Kosten: { $cost } { $unit }
translation-unit-usd = USD

# -----------------------------------------------------------------------------
# Budget
# -----------------------------------------------------------------------------
translation-budget-unlimited = Budget: unbegrenzt
translation-budget-left = Verbleibendes Budget: { $amount }
translation-budget-reached = Budget erreicht

# -----------------------------------------------------------------------------
# Segment- und Laufstatus
# -----------------------------------------------------------------------------
translation-status-pending = Ausstehend
translation-status-translated = Übersetzt
translation-status-edited = Bearbeitet
translation-status-draft = Entwurf
translation-status-approved = Freigegeben
translation-run-queued = In der Warteschlange
translation-run-running = Läuft
translation-run-done = Fertig
translation-run-failed = Fehlgeschlagen
translation-run-cancelled = Abgebrochen

# -----------------------------------------------------------------------------
# Hinweise und Ablehnungen
# -----------------------------------------------------------------------------
translation-notice-started = Entwurf angelegt.
translation-notice-translating = Übersetzung läuft. Jedes Segment erscheint, sobald es fertig ist.
translation-notice-translated = Übersetzung abgeschlossen.
translation-notice-approved = Version freigegeben.
translation-notice-restored = Version wiederhergestellt.
translation-notice-saved = Segment gespeichert.
translation-notice-glossary = Glossar gespeichert.
translation-empty-source = Fügen Sie zuerst einen Text zum Übersetzen ein.
translation-empty-glossary = Aus diesem Text konnte kein Begriffspaar gelesen werden.
translation-error-generic = Die Werkstatt konnte diese Anfrage nicht abschließen.
translation-error-access-denied = Sie haben keinen Zugriff auf diesen Übersetzungsarbeitsbereich.
translation-error-no-provider = Für diesen Bot ist kein Übersetzungsanbieter eingerichtet.
translation-error-budget = Das Übersetzungsbudget für diesen Lauf ist erschöpft.
translation-error-nothing-pending = Alle Segmente dieses Entwurfs sind bereits übersetzt.

# -----------------------------------------------------------------------------
# Glossarprüfung (#3544)
# -----------------------------------------------------------------------------
translation-glossary-differences = Glossarabweichungen
translation-glossary-difference = { $source } sollte { $target } lauten
translation-action-resolve = Begriff anwenden
translation-notice-resolved = Glossarbegriff angewendet.
translation-error-difference = Diese Glossarabweichung gilt nicht mehr.

# ---------------------------------------------------------------------------
# #3533-#3547 utility app interaction improvements
# ---------------------------------------------------------------------------
translation-next-unreviewed = Nächster ungeprüfter
translation-direction = { $source } → { $target }
translation-estimate-done = Keine kostenpflichtige Operation ausstehend.
translation-estimate-usage = Geschätzter Verbrauch: ~{ $tokens } Token für { $count } Segment(e)
translation-review-complete = Prüfung abgeschlossen. Es bleiben keine ungeprüften Segmente übrig.
translation-review-wrap = Ende der Prüfung erreicht. Zurück zum ersten ungeprüften Segment.

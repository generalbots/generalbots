# #4001 — Vision: mehrseitigen Scan über Job-ID wieder öffnen

vision-scan-heading = Dokument scannen
vision-scan-subtitle = Öffnen Sie einen mehrseitigen Scan über die Job-ID, ohne ihn erneut hochzuladen.
vision-scan-choose = Dokument scannen
vision-scan-new = Neuer Scan…
vision-scan-new-hint = Lädt die Datei erneut hoch und startet einen neuen Server-Job.
vision-scan-hint = PDF, PNG, JPEG, GIF, WEBP oder TIFF bis 32 MB. Mehrseitige Scans laufen auf dem Server; öffnen Sie einen über die Job-ID, ohne ihn erneut hochzuladen.
vision-scan-reopen-label = Job über ID öffnen
vision-scan-reopen-placeholder = Job-ID einfügen
vision-scan-reopen = Öffnen
vision-scan-retry-status = Status erneut prüfen
vision-scan-recent-heading = Aktuelle Dokument-Jobs
vision-scan-status-queued = In Warteschlange
vision-scan-status-running = Seiten werden gescannt
vision-scan-status-completed = Scan abgeschlossen
vision-scan-complete-with-failures = Abgeschlossen mit fehlgeschlagenen Seiten
vision-scan-status-failed = Scan fehlgeschlagen
vision-scan-status-expired = Nicht mehr verfügbar
vision-scan-status-read-failed = Status nicht verfügbar
vision-scan-status-unknown = Nicht erfasst
vision-scan-status-waiting = Warte auf den Job
vision-scan-status-submitting = Wird gesendet…
vision-scan-status-submit-failed = Senden fehlgeschlagen
vision-scan-status-submit-unknown = Senden nicht bestätigt
vision-scan-status-invalid-id = Ungültige Job-ID
vision-scan-page-status-completed = Textebene
vision-scan-page-status-ocr-completed = OCR
vision-scan-page-status-failed = Fehlgeschlagen
vision-scan-output-text = Text
vision-scan-output-markdown = Markdown
vision-scan-output-json = JSON
vision-scan-pages = {reported} von {total} Seiten
vision-scan-pages-heading = Seiten
vision-scan-page = Seite {page}
vision-scan-page-blocks = {count} Block/Blöcke
vision-scan-failed-pages = Fehlgeschlagene Seiten: {pages}
vision-scan-total-pages = {count} Seite(n)
vision-scan-failed-count = {count} fehlgeschlagen
vision-scan-no-outputs = Für diesen Job wurden noch kein Text, Markdown oder JSON zurückgegeben.
vision-scan-copy = Kopieren
vision-scan-copied = In die Zwischenablage kopiert
vision-scan-copy-failed = Ausgabe konnte nicht kopiert werden
vision-scan-job-id = Job {id}
vision-scan-untitled = Dokument
vision-scan-partial = Einige Seiten sind fehlgeschlagen. Die folgenden Ausgaben umfassen nur die erfolgreichen Seiten; dieses Dokument ist nicht vollständig.
vision-scan-expired = Job {id} ist nicht mehr verfügbar.
vision-scan-expired-hint = Der Server hält eine begrenzte Anzahl Dokument-Jobs im Speicher und verwirft sie beim Neustart oder wenn die Warteschlange voll ist. Es wurde nichts automatisch neu verarbeitet; wählen Sie Neuer Scan, um das Dokument erneut hochzuladen.
vision-scan-read-failed = Der Job-Status konnte nicht gelesen werden. Es wurde nichts neu gesendet.
vision-scan-waiting-hint = Das Senden wird noch bestätigt. Diese Seite prüft weiterhin die Job-Liste, ohne die Datei erneut hochzuladen.
vision-scan-submit-unknown-hint = Die Verbindung brach ab, bevor der Server den Job bestätigte. Er läuft möglicherweise noch; Status erneut prüfen liest die aktuellen Jobs, ohne erneut hochzuladen.
vision-scan-recent-failed = Aktuelle Dokument-Jobs konnten nicht geladen werden.
vision-scan-empty = Keine Dokument-Scans erfasst.
vision-scan-file-type = Wählen Sie ein PDF oder ein Bild (PNG, JPEG, GIF, WEBP, TIFF).
vision-scan-file-size = Datei zu groß (max. 32 MB).
vision-scan-file-read-failed = Die Datei konnte nicht gelesen werden.
vision-scan-reading = Datei wird gelesen…
vision-scan-invalid-id = Ungültige Job-ID

# CI i18n remediation
vision-tab-barcodes = Read codes

# #4788 — Vision MVP: explicit unsupported modes and honest permission/error states
vision-mode-notice-unsupported = Die Erkennung für diesen Modus ist auf diesem Server noch nicht verfügbar. Laden Sie ein Bild hoch, um prüfbare Belege und ein ausdrücklich nicht unterstütztes Ergebnis zu speichern.
vision-analysis-sign-in = Melden Sie sich an, um Bilder zu analysieren.
vision-analysis-forbidden = Sie haben keine Berechtigung, Bilder zu analysieren.
vision-analysis-invalid-image = Der Server konnte diese Datei nicht als unterstütztes Bild lesen.
vision-analysis-rate-limited = Zu viele Anfragen. Warten Sie einen Augenblick und versuchen Sie es erneut.
vision-history-sign-in = Melden Sie sich an, um Ihren Analyseverlauf zu sehen.
vision-history-forbidden = Sie haben keine Berechtigung, diesen Analyseverlauf zu sehen.
vision-review-sign-in = Melden Sie sich an, um diese Analyse erneut zu öffnen.
vision-review-forbidden = Sie haben keine Berechtigung, diese Analyse erneut zu öffnen.
vision-review-not-found = Dieser Analyselauf ist nicht mehr verfügbar.
vision-review-load-failed = Diese Analyse konnte nicht erneut geöffnet werden. Prüfen Sie Ihre Verbindung und versuchen Sie es erneut.

# Barcode list labels (#4788)
vision-barcode-list-label = Erkannte Codes
vision-barcode-empty = Kein Barcode im Bild gefunden

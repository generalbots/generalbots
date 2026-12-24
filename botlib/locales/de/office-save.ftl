# =============================================================================
# General Bots — de — Ergebnis von Speichern/Export in der Office-Suite (#3270)
# Platzhalter ({path}, {count}, {reason}, {code}, {fidelity}) bleiben erhalten.
# =============================================================================

office-save-title-saved = Gespeichert
office-save-title-degraded = Mit einer Warnung gespeichert
office-save-title-failed = Speichern fehlgeschlagen
office-save-title-exported = Exportiert
office-save-title-export-degraded = Mit einer Warnung exportiert

office-save-target-in-place = In der Datei selbst gespeichert: {path}
office-save-target-copy = Als Kopie gespeichert: {path} (die geöffnete Datei bleibt unverändert)
office-save-target-model-only = Nur in General Bots gespeichert — für dieses Element gibt es keine Drive-Datei zu aktualisieren.
office-save-target-unknown = Der Server hat nicht angegeben, welche Datei geschrieben wurde.
office-save-export-file = Datei: {path}

office-save-fidelity-preserved = Treue: erhalten — das Originalpaket blieb bestehen
office-save-fidelity-regenerated = Treue: neu erzeugt — aus dem Editor-Modell neu aufgebaut
office-save-fidelity-regenerated-theme = Treue: neu erzeugt — neu aufgebaut, Originaldesign beibehalten
office-save-fidelity-in-place = Treue: in der Datei — die geöffnete Datei wurde geändert
office-save-fidelity-html = Treue: HTML-Kopie — kein Office-Paket
office-save-fidelity-model-only = Treue: nur das Editor-Modell
office-save-fidelity-not-written = Treue: nicht in Drive geschrieben
office-save-fidelity-unknown = Treue: {fidelity}

office-save-reason = Grund: {reason}
office-save-reason-structural-change = die Folienstruktur hat sich geändert
office-save-reason-text-patch-failed = das Originalpaket konnte nicht geändert werden
office-save-reason-source-unreadable = das Originalpaket konnte nicht gelesen werden
office-save-reason-no-source-package = es wurde kein Originalpaket aufbewahrt
office-save-reason-write-failed = die Drive-Datei konnte nicht geschrieben werden
office-save-reason-export-failed = der Export konnte nicht erzeugt werden
office-save-reason-bucket-not-writable = der Quell-Bucket ist nicht beschreibbar
office-save-reason-no-snapshot = es wurde keine Quellarbeitsmappe aufbewahrt
office-save-reason-non-ooxml-source = die Quelldatei ist kein OOXML-Paket

office-save-cells-preserved = Byte-identisch erhaltene Zellen: {count}
office-save-cells-reemitted = Neu ausgegebene Zellen: {count}

office-save-warning-degraded = Einige Formatierungen der Quelle können verloren gehen.
office-save-warning-not-written = Der Editor-Inhalt wurde gespeichert, aber die Drive-Datei nicht aktualisiert.
office-save-warning-html-only = Die geöffnete Office-Datei wurde nicht aktualisiert; nur die General-Bots-Kopie wurde geändert.
office-save-warning-rich-text-flattened = Rich Text wurde zu reinem Text reduziert.
office-save-warning-formula-structure-lost = Die gemeinsame/Matrix-Struktur der Formel ging verloren.
office-save-warning-worksheet-not-patched = Ein Arbeitsblattteil blieb unverändert; seine Zellen können vom Editor abweichen.
# #3301 — a refused write-back: the untouched file, the reason and the
# change that could not be preserved.
office-save-target-untouched = Die geöffnete Datei wurde nicht verändert: {path}
office-save-reason-doc-save-fidelity-refused = die Datei konnte nicht neu geschrieben werden, ohne die Formatierung zu verlieren
office-save-reason-package-not-refreshed = das gespeicherte Word-Paket konnte nicht aktualisiert werden
office-save-reason-not-representable = Docs kann nur .docx- und .html-Dateien zurückschreiben
office-save-reason-regenerate-failed = das Dokument konnte nicht aus dem Text neu aufgebaut werden
office-save-patch-not-preserved = Änderungen, die nicht erhalten werden konnten:
office-save-patch-paragraph-count-drift = Die Datei hat {source} Absatz/Absätze und der Editor {model}: ein Abgleich nach Position würde die Datei beschädigen.
office-save-patch-unpatchable-paragraph = Absatz {paragraph} enthält keinen Text, der ohne Zerstörung seiner Formatierung neu geschrieben werden kann.
office-save-patch-package-unreadable = Das gespeicherte Paket konnte nicht gelesen werden ({detail}).
office-save-patch-table-style-change = Tabelle {table} hat ihren Stil oder ihre Formatierung geändert; das kann nicht sicher zurückgeschrieben werden.
office-save-patch-table-structure-change = Tabelle {table} hat ihre Zeilen, Spalten, Verbindungen oder Zellen (einschließlich leerer Zeilen) geändert; das kann nicht sicher zurückgeschrieben werden.
office-save-patch-docx-source-read-failed = Das gespeicherte Word-Paket konnte nicht gelesen werden ({detail}).
office-save-patch-docx-source-missing = Das gespeicherte Word-Paket fehlt ({detail}).
office-save-patch-docx-preservation-conflict = Die Änderung würde geschützte Inhalte abtrennen; das gespeicherte Word-Paket wurde daher nicht verändert ({detail}).
office-save-rebuild-copy-action = Neu aufgebaute Kopie speichern
office-save-rebuild-copy-detail = Die geöffnete Drive-Datei wird aus dem Editor-Text neu aufgebaut; nicht unterstützte Tabellenformatierung bleibt nicht erhalten.
office-save-warning-unknown = Warnung: {code}
office-save-more-warnings = und {count} weitere Warnung(en)

office-save-dismiss = Speicherhinweis schließen
office-save-no-report = Der Server hat kein Speicherergebnis gemeldet.

office-save-classification-export = Klassifizierung: {label}
office-save-classification-downgrade = Klassifizierung: {label} — das Wasserzeichen wurde auf diesen Export nicht angewendet.
office-save-reason-source-conflict = die geöffnete Datei hat sich seit dem Öffnen auf Drive geändert

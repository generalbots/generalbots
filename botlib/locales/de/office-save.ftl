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
# #4690/#4691/#4693 — Sheets typed refusal reasons, next steps and localized failure.
office-save-reason-write-denied = die geöffnete Datei ist schreibgeschützt oder kann von diesem Konto nicht überschrieben werden
office-save-reason-derived-reference = die Arbeitsmappe konnte nicht sicher neu geschrieben werden, weil eine geänderte Formel eine abgeleitete oder nicht nachverfolgbare Referenz erreicht (definierter Name, strukturierte Tabelle, Spill-/Arraybereich, Zyklus, externe Arbeitsmappe oder fehlendes Blatt)
office-save-reason-untraceable-reference = ein definierter Name oder eine Referenz auf eine strukturierte Tabelle kann offline nicht nachverfolgt werden
office-save-reason-link-revoke-failed = die Freigabelinks der Datei konnten vor der Aktualisierung nicht widerrufen werden
office-save-reason-storage-unavailable = der Arbeitsmappenspeicher ist vorübergehend nicht verfügbar
office-save-reason-access-denied = dieses Konto hat keine Berechtigung für diese Aktion
office-save-reason-not-found = die Arbeitsmappe wurde nicht gefunden
office-save-reason-preview-incomplete = die Arbeitsmappe ist noch eine Vorschau des ersten Fensters und nicht vollständig geladen
office-save-reason-resource-limit = die Anforderung überschreitet ein Speicher-, Größen- oder Bereichslimit der Tabellenkalkulation
office-save-reason-server-busy = der Server ist mit einem anderen Office-Export beschäftigt
office-save-reason-destination-exists = das Kopierziel existiert bereits
office-save-reason-destination-mismatch = das Kopierziel ist nicht der kanonische Geschwisterpfad
office-save-reason-destination-unsafe = das Kopierziel ist kein sicherer Geschwisterpfad
office-save-reason-copy-unavailable = Kopie speichern ist für diesen Zustand der Arbeitsmappe nicht verfügbar
office-save-reason-copy-invalid = die erzeugte Kopie war keine gültige OOXML-Arbeitsmappe
office-save-reason-worksheet-protected = das Blatt oder der Bereich ist gegen diese Änderung geschützt
office-save-reason-calculation-not-checked = die Berechnungsaktualität wurde für die gespeicherte Arbeitsmappe nicht geprüft
office-save-failure-keeps-edits = Die Drive-Datei wurde nicht aktualisiert; Ihre Änderungen bleiben im Arbeitsmodell.
office-save-next-step = Nächster Schritt: {step}
office-save-next-step-write-denied = Verwenden Sie „Kopie speichern“, um die Geschwisterarbeitsmappe zu schreiben, oder bitten Sie den Eigentümer um Bearbeitungszugriff.
office-save-next-step-derived-reference = Entfernen oder vereinfachen Sie die betroffene Formel oder Referenz und versuchen Sie es erneut; Ihre Änderungen bleiben im Arbeitsmodell.
office-save-next-step-link-revoke-failed = Versuchen Sie das Speichern erneut; wenn es weiter fehlschlägt, bitten Sie einen Administrator, die Freigabelinks der Datei zu prüfen.
office-save-next-step-source-conflict = Laden Sie die neueste Drive-Datei neu oder verwenden Sie „Kopie speichern“, bevor Sie erneut speichern; Ihre Änderungen bleiben im Arbeitsmodell.
office-save-next-step-write-failed = Warten Sie auf die automatische Wiederholung oder speichern Sie erneut, sobald die Verbindung wiederhergestellt ist; Ihre Änderungen bleiben im Arbeitsmodell.
office-save-next-step-storage-unavailable = Versuchen Sie es erneut, sobald die Verbindung wiederhergestellt ist; Ihre Änderungen bleiben im Arbeitsmodell.
office-save-next-step-access-denied = Bitten Sie den Eigentümer der Arbeitsmappe um Bearbeitungszugriff oder melden Sie sich mit dem richtigen Konto an und versuchen Sie es erneut.
office-save-next-step-not-found = Laden Sie die Arbeitsmappenliste neu oder speichern Sie die Arbeitsmappe erneut, bevor Sie es noch einmal versuchen.
office-save-next-step-preview-incomplete = Warten Sie, bis die gesamte Arbeitsmappe geladen ist, und speichern Sie dann erneut.
office-save-next-step-resource-limit = Verkleinern Sie die Arbeitsmappe, die Zellenzahl oder den angeforderten Bereich und versuchen Sie es erneut.
office-save-next-step-server-busy = Warten Sie einige Sekunden und versuchen Sie es erneut; Ihre Änderungen bleiben im Arbeitsmodell.
office-save-next-step-destination-exists = Wählen Sie ein anderes Ziel oder löschen Sie die vorhandene Datei und versuchen Sie es erneut.
office-save-next-step-destination-mismatch = Verwenden Sie das kanonische Geschwisterziel .gbsheet.xlsx, das der Speicherstatus anbietet.
office-save-next-step-destination-unsafe = Verwenden Sie das kanonische Geschwisterziel .gbsheet.xlsx, das der Speicherstatus anbietet.
office-save-next-step-copy-unavailable = Speichern Sie die Arbeitsmappe erneut und verwenden Sie die Kopieraktion, die nach einer Schreibschutzverweigerung angeboten wird.
office-save-next-step-copy-invalid = Versuchen Sie die Kopie erneut; wenn sie weiter fehlschlägt, vereinfachen Sie die Arbeitsmappe oder wenden Sie sich an den Support.
office-save-next-step-worksheet-protected = Entsperren Sie das geschützte Blatt oder den Bereich im Eigentümerkonto und versuchen Sie es erneut.
office-save-next-step-generic = Prüfen Sie den Fehler, laden Sie bei Bedarf die neueste Version neu und versuchen Sie es erneut; Ihre Änderungen bleiben im Arbeitsmodell.
# #4721 Q05 — localized release-gate refusal reasons and explicit next steps.
office-save-reason-release-rollback = der neue Rust-Office-Schreibpfad wird durch den Release-Rollback-Schalter angehalten
office-save-reason-release-config-invalid = die Office-Release-Konfiguration ist ungültig und neue Rust-Schreibvorgänge schlagen geschlossen fehl
office-save-reason-release-feature-disabled = der Rust-Office-Feature-Schalter für diesen Vorgang ist nicht aktiviert
office-save-reason-release-tenant-not-opted-in = dieser Arbeitsbereich ist nicht für den neuen Rust-Office-Schreibpfad angemeldet
office-save-reason-release-shadow-read-only = der Schattenmodus vergleicht die Ausgabe schreibgeschützt und kann keine Änderungen speichern
office-save-reason-release-capability-unavailable = dieser neue Rust-Office-Schreibvorgang ist für das ausgewählte Format oder den Vorgang nicht verfügbar
office-save-reason-mpp-native-write-disabled = das native Schreiben von Microsoft Project (.mpp) ist deaktiviert
office-save-next-step-release-rollback = Ihre Bearbeitung wurde behalten. Verwenden Sie den bestehenden Speicherweg oder bitten Sie einen Administrator, den neuen Schreibpfad wieder zu aktivieren; er wird nicht automatisch wiederholt.
office-save-next-step-release-config-invalid = Ihre Bearbeitung wurde behalten. Bitten Sie einen Administrator, die Release-Konfiguration zu korrigieren; der neue Schreibpfad wurde nicht verwendet.
office-save-next-step-release-feature-disabled = Ihre Bearbeitung wurde behalten. Verwenden Sie den bestehenden Speicherweg oder bitten Sie einen Administrator, das Feature für Testarbeitsbereiche zu aktivieren.
office-save-next-step-release-tenant-not-opted-in = Ihre Bearbeitung wurde behalten. Verwenden Sie den bestehenden Speicherweg oder bitten Sie einen Administrator, diesen Testarbeitsbereich anzumelden.
office-save-next-step-release-shadow-read-only = Ihre Bearbeitung wurde behalten. Verwenden Sie den bestehenden Speicherweg; der Schattenmodus schreibt nie.
office-save-next-step-release-capability-unavailable = Ihre Bearbeitung wurde behalten. Verwenden Sie den bestehenden Speicherweg; der abgelehnte neue Schreibpfad wird nicht automatisch wiederholt.
office-save-next-step-mpp-native-write-disabled = Exportieren Sie stattdessen Microsoft Project XML; Ihre Bearbeitung wurde behalten und es wurde keine .mpp-Datei geschrieben.
office-save-reason-block-patch-invalid = die kompakte Blockbearbeitung passt nicht zur gespeicherten Dokumentrevision
office-save-next-step-block-patch-invalid = Laden Sie die neueste Revision neu und versuchen Sie die Bearbeitung erneut; Ihre lokalen Änderungen bleiben im Editor.
office-save-reason-timing-change = Animations- und Übergangs-Timing wurde geändert

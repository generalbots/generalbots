# =============================================================================
# General Bots — de — Drive and files
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Drive / Files
# -----------------------------------------------------------------------------
drive-title = Fahren
drive-upload = Hochladen
drive-new-folder = Neuer Ordner
drive-empty = Noch keine Dateien. Lade etwas hoch!
drive-search = Dateien durchsuchen...
drive-sort-name = Name
drive-sort-date = Datum
drive-sort-size = Größe
drive-sort-type = Typ
drive-view-grid = Rasteransicht
drive-view-list = Listenansicht
drive-selected = { $count ->
    [one] { $count } item selected
   *[other] { $count } items selected
}
drive-file-size = { $size ->
    [bytes] { $value } B
    [kb] { $value } KB
    [mb] { $value } MB
    [gb] { $value } GB
   *[other] { $value } bytes
}
drive-drop-files = Legen Sie Dateien hier ab, um sie hochzuladen

# Drive translations
drive-my-drive = Mein Laufwerk
drive-shared = Mit mir geteilt
drive-recent = Neu
drive-starred = Mit einem Stern versehen
drive-trash = Müll
drive-loading-storage = Speicher wird geladen...
drive-storage-used = { $used } von { $total } verwendet
drive-empty-folder = Dieser Ordner ist leer

# Drive → Use in chat (#2568)
drive-use-in-chat = In Unterhaltung verwenden
drive-use-in-chat-preparing = %n wird vorbereitet…
drive-use-in-chat-attached = An die Unterhaltung angehängt: %n
drive-use-in-chat-failed = Die Datei konnte nicht an die Unterhaltung angehängt werden.
drive-use-in-chat-timeout = Öffnen Sie die Unterhaltung, um die Datei anzuhängen.
# Freigabe-Eingang (PWA-Freigabeziel)
drive-share-intake-title = Geteilte Dateien in Drive speichern
drive-share-intake-intro = Überprüfen Sie die unten geteilten Elemente und speichern Sie sie in Ihrem Drive. Möglicherweise müssen Sie sich vor dem Speichern anmelden.
drive-share-intake-heading = Geteilte Elemente
drive-share-intake-loading = Geteilte Elemente werden geladen…
drive-share-intake-auth-hint = Wenn das Speichern fehlschlägt, melden Sie sich bei General Bots an und versuchen Sie es erneut. Geteilte Dateien werden in diesem Browser vorübergehend gespeichert, bis sie gespeichert oder gelöscht werden.
drive-share-intake-save = In Drive speichern
drive-share-intake-open-drive = Drive öffnen
drive-share-intake-no-shared = Keine geteilten Dateien gefunden. Sie können Drive trotzdem öffnen und manuell hochladen.
drive-share-intake-no-files = Es wurden keine Dateien geteilt.
drive-share-intake-text-shown = Geteilter Text/Link oben angezeigt.
drive-share-intake-unavailable = nicht verfügbar
drive-share-intake-read-error = Geteilte Elemente konnten nicht gelesen werden.
drive-share-intake-read-failed = Geteilte Dateien konnten nicht gelesen werden. Öffnen Sie Drive, um manuell hochzuladen.
drive-share-intake-sign-in-required = Anmeldung erforderlich, um Dateien in Drive zu speichern.
drive-share-intake-uploading = Wird hochgeladen
drive-share-intake-saved = Dateien in Drive gespeichert.
drive-share-intake-saved-partial = Einige Dateien konnten nicht gespeichert werden. Sie können es erneut versuchen.

# semantic i18n key (#2542)
drive-my-files = Meine Dateien
drive-root-tab = Wurzel

# semantic i18n key (#2542)
drive-loading-files = Dateien werden geladen...

# semantic i18n key (#2542)
drive-drop-hint = Dateien oder Ordner hier ablegen, um sie hochzuladen

# semantic i18n key (#2542)
drive-search-all-placeholder = Alle Dateien durchsuchen…
drive-search-all-aria-label = Alle Dateien nach Name und Inhalt durchsuchen

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
drive-starred-empty-title = Keine markierten Dateien
drive-starred-empty-desc = Markieren Sie eine Datei oder nutzen Sie ihr ⋮-Menü, um sie mit einem Klick zu erreichen.
drive-shared-empty-title = Keine freigegebenen Dateien
drive-shared-empty-desc = Mit Ihnen geteilte Dateien erscheinen hier. Teilen Sie eine eigene, um eine Prüfung zu starten.
drive-list-error-title = Diese Liste konnte nicht geladen werden
drive-list-error-desc = Drive hat nicht rechtzeitig geantwortet. Prüfen Sie die Verbindung und versuchen Sie es erneut.
drive-file-too-big = exceeds the 75 MB per-file Drive limit
drive-upload-summary-failed = {done} uploaded, {failed} failed
drive-upload-not-completed = Upload not completed
drive-upload-target-fixed = Der Upload wird nach { $path } fortgesetzt. Ein Ordnerwechsel ändert das Ziel nicht.
drive-close = Close

# Shared folder grant (#3033, #3100)
drive-recipient-email = E-Mail des Empfängers
drive-permission = Berechtigung
drive-shared-with = Freigegeben für { $recipient } als { $role }.

# Shared folder grant roles (#3033, #3100)
drive-can-edit = Kann bearbeiten
drive-can-view = Kann ansehen

# Attach from Drive in the composer (#3290)
assistant-attach-from-drive = Aus Drive anhängen
drive-picker-title = Aus Drive anhängen
drive-picker-search = In diesem Ordner suchen
drive-picker-loading = Wird geladen…
drive-picker-empty = Dieser Ordner ist leer.
drive-picker-no-match = Keine Datei entspricht der Suche.
drive-picker-list-error = Drive konnte nicht aufgelistet werden
drive-picker-attaching = Wird angehängt
drive-picker-attach-error = Anhängen fehlgeschlagen
drive-picker-folder = Ordner
drive-picker-too-big = Datei zu groß (50 MB pro Datei)
drive-picker-no-target = Das Nachrichtenfeld ist nicht verfügbar.

# #3291 — inline version history and share links in the Drive views
drive-versions-failed = Der Versionsverlauf konnte nicht geladen werden.
drive-versions-restore-failed = Diese Version konnte nicht wiederhergestellt werden.
drive-version-restored = Version wiederhergestellt
drive-link-copied = Link in die Zwischenablage kopiert
drive-copy-failed = Der Link konnte nicht in die Zwischenablage kopiert werden.
drive-link-failed = Der Freigabelink konnte nicht erstellt werden.
drive-share-link-title = Freigabelink

# #3730 — next bounded page of immediate children
drive-load-more = Mehr laden

# #3718 — derived Office artifact classification
artifact-classification-downgrade = Label angezeigt; das vollständige Wasserzeichen gilt für Vorschau und Export.
artifact-classification-missing = Das Quelldokument hat keine Klassifizierung; die Vorschau ist nicht verfügbar.
artifact-classification-expired = Diese gehostete Vorschau ist abgelaufen. Öffnen Sie das Quelldokument erneut für eine neue Vorschau.
artifact-classification-level-public = Öffentlich
artifact-classification-level-internal = Intern
artifact-classification-level-confidential = Vertraulich
artifact-classification-level-restricted = Eingeschränkt
artifact-classification-unknown = Die Quellklassifizierung ist nicht erkannt; das Artefakt wurde nicht erzeugt.
artifact-classification-view-denied = Sie haben keine Berechtigung, dieses Dokument anzuzeigen.
artifact-classification-expiry-missing = Ein temporärer Export benötigt eine Ablaufrichtlinie, bevor er erzeugt werden kann.
artifact-classification-label-missing = Die Klassifizierungsbezeichnung der Quelle fehlt; das Artefakt wurde nicht erzeugt.
artifact-classification-label-missing-alt = Bitten Sie den Dokumenteigentümer, die Klassifizierungsbezeichnung festzulegen, und versuchen Sie es erneut.
artifact-classification-search-excerpt = Ein Suchauszug würde die erforderliche Bezeichnung und das Wasserzeichen entfernen.
artifact-classification-search-excerpt-alt = Öffnen Sie die gekennzeichnete Vorschau, statt einen Auszug zu indexieren.
artifact-classification-reshare-policy = Die Quellrichtlinie erlaubt kein erneutes Teilen dieses Derivats.
artifact-classification-reshare-audience = Die Quellrichtlinie verzeichnet kein genehmigtes Publikum für dieses Derivat.
artifact-classification-print-denied = Drucken ist eine separate Berechtigung vom Anzeigen oder Exportieren.
artifact-classification-download-denied = Eine dauerhafte Kopie erfordert eine ausdrückliche Download-Berechtigung.
artifact-classification-export-denied = Exportieren ist eine separate Berechtigung vom Anzeigen, Drucken oder erneuten Teilen.
artifact-classification-export-policy = Die Quellklassifizierungsrichtlinie autorisiert keinen Export.
artifact-classification-export-policy-alt = Bitten Sie den Dokumenteigentümer um eine exportgenehmigte Kopie.

# #4661 — Drive format registry and metadata/preview cards
drive-format-metadata = Metadaten
drive-format-open = Öffnen
drive-format-open-new-tab = In neuem Tab öffnen
drive-format-retry = Metadaten erneut laden
drive-format-unknown-format = Format nicht katalogisiert
drive-format-spoofed = Die Dateiendung passt nicht zum Dateiinhalt.
drive-format-encrypted-title = Verschlüsselte Datei
drive-format-encrypted-detail = Diese Datei ist verschlüsselt oder passwortgeschützt. Eine Inhaltsvorschau ist nicht verfügbar.
drive-format-truncated-title = Datei ist abgeschnitten
drive-format-truncated = Die Datei ist abgeschnitten oder beschädigt; die Metadaten sind unvollständig.
drive-format-corrupt-title = Datei ist möglicherweise beschädigt
drive-format-corrupt = Die Datei scheint beschädigt zu sein; die Metadaten sind möglicherweise unvollständig.
drive-format-empty-detail = Diese Datei hat keinen Inhalt zur Vorschau.
drive-format-no-preview-title = Vorschau für dieses Format nicht verfügbar
drive-format-no-preview-detail = Dieser Dateityp ist katalogisiert, aber der Browser kann den Inhalt nicht darstellen. Laden Sie die Datei herunter oder öffnen Sie sie mit der passenden Anwendung.
drive-format-uncatalogued-title = Format nicht katalogisiert
drive-format-uncatalogued-detail = Dieses Format ist nicht im Drive-Formatregister enthalten. Es werden allgemeine Dateiangaben angezeigt.
drive-format-partial-detail = Einige Metadaten konnten innerhalb der Metadatengrenzen nicht gelesen werden.
drive-format-metadata-failed = Metadaten konnten nicht gelesen werden. Allgemeine Angaben werden angezeigt; laden Sie die Datei herunter oder versuchen Sie es erneut.
drive-format-archive-title = Archivmetadaten
drive-format-archive-no-listing = Für dieses Archivformat ist keine Auflistung verfügbar; stattdessen werden Metadaten angezeigt.
drive-format-archive-contents = Archivinhalt
drive-format-entries-label = Einträge
drive-format-archive-name = Name
drive-format-archive-size = Größe
drive-format-archive-compressed = Komprimiert
drive-format-archive-modified = Geändert
drive-preview-reading = Datei wird gelesen...
drive-preview-reading-metadata = Dateimetadaten werden gelesen...
drive-format-status-ok = OK
drive-format-status-partial = Teilweise
drive-format-status-encrypted = Verschlüsselt
drive-format-status-truncated = Abgeschnitten
drive-format-status-corrupt = Beschädigt
drive-format-status-empty = Leer
drive-format-status-not-catalogued = Nicht katalogisiert
drive-format-status-failed = Metadatenfehler
drive-format-category-archive = Archiv
drive-format-category-document = Dokument
drive-format-category-spreadsheet = Tabellen
drive-format-category-presentation = Präsentation
drive-format-category-image = Bild
drive-format-category-audio = Audio
drive-format-category-video = Video
drive-format-category-code = Code
drive-format-category-data = Daten
drive-format-category-config = Konfiguration
drive-format-category-font = Schriftart
drive-format-category-email = E-Mail
drive-format-category-calendar = Kalender
drive-format-category-contact = Kontakt
drive-format-category-disk-image = Datenträgerabbild
drive-format-category-installer = Installationsprogramm
drive-format-category-executable = Ausführbare Datei
drive-format-category-database = Datenbank
drive-format-category-3d = 3D-Modell
drive-format-category-cad = CAD
drive-format-category-text = Text
drive-format-category-unknown = Unbekannt
drive-format-fact-format = Format
drive-format-fact-category = Kategorie
drive-format-fact-mime = MIME-Typ
drive-format-fact-extension = Erweiterung
drive-format-fact-size = Größe
drive-format-fact-sha256 = SHA-256
drive-format-fact-detection = Erkennung
drive-format-fact-confidence = Zuverlässigkeit
drive-format-fact-spoofed = Endungsabweichung
drive-format-fact-entry-count = Einträge
drive-format-fact-total-uncompressed = Unkomprimierte Größe
drive-format-fact-total-compressed = Komprimierte Größe
drive-format-fact-ratio = Kompressionsverhältnis
drive-format-fact-encrypted = Verschlüsselt
drive-format-fact-original-name = Ursprünglicher Name
drive-format-fact-top-level-names = Oberste Einträge
drive-format-fact-dimensions = Abmessungen
drive-format-fact-color-space = Farbraum
drive-format-fact-depth = Bittiefe
drive-format-fact-animated = Animiert
drive-format-fact-pages = Seiten
drive-format-fact-sheets = Blätter
drive-format-fact-slides = Folien
drive-format-fact-title = Titel
drive-format-fact-author = Autor
drive-format-fact-duration = Dauer
drive-format-fact-codec = Codec
drive-format-fact-sample-rate = Abtastrate
drive-format-fact-channels = Kanäle
drive-format-fact-encoding = Kodierung
drive-format-fact-line-count = Zeilen
drive-format-fact-valid = Gültig
drive-format-fact-format-version = Formatversion
drive-format-fact-tables = Tabellen
drive-format-fact-family = Familie
drive-format-fact-style = Stil
drive-format-fact-architecture = Architektur
drive-format-fact-bits = Bits
drive-format-fact-page-size = Seitengröße
drive-format-fact-triangles = Dreiecke
drive-format-fact-vertices = Eckpunkte
drive-format-fact-subject = Betreff
drive-format-fact-from = Von
drive-format-fact-date = Datum

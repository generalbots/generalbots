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

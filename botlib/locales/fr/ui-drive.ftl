# =============================================================================
# General Bots — fr — Drive and files
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Drive / Files
# -----------------------------------------------------------------------------
drive-title = Conduire
drive-upload = Télécharger
drive-new-folder = Nouveau dossier
drive-empty = Aucun fichier pour l'instant. Téléchargez quelque chose !
drive-search = Rechercher des fichiers...
drive-sort-name = Nom
drive-sort-date = Date
drive-sort-size = Taille
drive-sort-type = Tapez
drive-view-grid = Vue Grille
drive-view-list = Vue en liste
drive-selected = { $compte ->
    [one] { $count } item selected
   *[other] { $count } items selected
}
drive-file-size = { $taille ->
    [bytes] { $value } B
    [kb] { $value } KB
    [mb] { $value } MB
    [gb] { $value } GB
   *[other] { $value } bytes
}
drive-drop-files = Déposez les fichiers ici pour les télécharger

# Drive translations
drive-my-drive = Mon disque
drive-shared = Partagé avec moi
drive-recent = Récent
drive-starred = Favoris
drive-trash = Corbeille
drive-loading-storage = Chargement du stockage...
drive-storage-used = { $used } sur { $total } utilisés
drive-empty-folder = Ce dossier est vide

# Drive → Use in chat (#2568)
drive-use-in-chat = Utiliser dans la conversation
drive-use-in-chat-preparing = Préparation de %n…
drive-use-in-chat-attached = Fichier joint à la conversation : %n
drive-use-in-chat-failed = Impossible de joindre le fichier à la conversation.
drive-use-in-chat-timeout = Ouvrez la conversation pour joindre le fichier.
# Réception de partage (cible de partage PWA)
drive-share-intake-title = Enregistrer les fichiers partagés dans Drive
drive-share-intake-intro = Vérifiez les éléments partagés ci-dessous, puis enregistrez-les dans votre Drive. Vous devrez peut-être vous connecter avant d’enregistrer.
drive-share-intake-heading = Éléments partagés
drive-share-intake-loading = Chargement des éléments partagés…
drive-share-intake-auth-hint = Si l’enregistrement échoue, connectez-vous à General Bots et réessayez. Les fichiers partagés sont stockés temporairement dans ce navigateur jusqu’à leur enregistrement ou leur suppression.
drive-share-intake-save = Enregistrer dans Drive
drive-share-intake-open-drive = Ouvrir Drive
drive-share-intake-no-shared = Aucun fichier partagé trouvé. Vous pouvez toujours ouvrir Drive et importer manuellement.
drive-share-intake-no-files = Aucun fichier n’a été partagé.
drive-share-intake-text-shown = Texte/lien partagé affiché ci-dessus.
drive-share-intake-unavailable = indisponible
drive-share-intake-read-error = Impossible de lire les éléments partagés.
drive-share-intake-read-failed = Impossible de lire les fichiers partagés. Ouvrez Drive pour importer manuellement.
drive-share-intake-sign-in-required = Connexion requise pour enregistrer des fichiers dans Drive.
drive-share-intake-uploading = Téléversement
drive-share-intake-saved = Fichiers enregistrés dans Drive.
drive-share-intake-saved-partial = Certains fichiers n’ont pas pu être enregistrés. Vous pouvez réessayer.

# semantic i18n key (#2542)
drive-my-files = Mes fichiers
drive-root-tab = Racine

# semantic i18n key (#2542)
drive-loading-files = Chargement des fichiers...

# semantic i18n key (#2542)
drive-drop-hint = Déposez des fichiers ou dossiers ici pour les téléverser

# semantic i18n key (#2542)
drive-search-all-placeholder = Rechercher dans tous les fichiers…
drive-search-all-aria-label = Rechercher tous les fichiers par nom et contenu

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
drive-starred-empty-title = Aucun fichier favori
drive-starred-empty-desc = Mettez un fichier en favori, ou utilisez son menu ⋮, pour l'avoir à portée de clic.
drive-shared-empty-title = Aucun fichier partagé
drive-shared-empty-desc = Les fichiers partagés avec vous apparaissent ici. Partagez le vôtre pour lancer une relecture.
drive-list-error-title = Impossible de charger cette liste
drive-list-error-desc = Drive n'a pas répondu à temps. Vérifiez votre connexion et réessayez.
drive-file-too-big = exceeds the 75 MB per-file Drive limit
drive-upload-summary-failed = {done} uploaded, {failed} failed
drive-upload-not-completed = Upload not completed
drive-upload-target-fixed = L'envoi continue vers { $path }. Changer de dossier ne change pas la destination.
drive-close = Close

# Shared folder grant (#3033, #3100)
drive-recipient-email = E-mail du destinataire
drive-permission = Autorisation
drive-shared-with = Partagé avec { $recipient } en tant que { $role }.

# Shared folder grant roles (#3033, #3100)
drive-can-edit = Peut modifier
drive-can-view = Peut consulter

# Attach from Drive in the composer (#3290)
assistant-attach-from-drive = Joindre depuis Drive
drive-picker-title = Joindre depuis Drive
drive-picker-search = Rechercher dans ce dossier
drive-picker-loading = Chargement…
drive-picker-empty = Ce dossier est vide.
drive-picker-no-match = Aucun fichier ne correspond à la recherche.
drive-picker-list-error = Impossible de lister Drive
drive-picker-attaching = Ajout en cours
drive-picker-attach-error = Impossible de joindre
drive-picker-folder = dossier
drive-picker-too-big = Fichier trop volumineux (limite de 50 Mo par fichier)
drive-picker-no-target = La zone de message n’est pas disponible.

# #3291 — inline version history and share links in the Drive views
drive-versions-failed = Impossible de charger l'historique des versions.
drive-versions-restore-failed = Impossible de restaurer cette version.
drive-version-restored = Version restaurée
drive-link-copied = Lien copié dans le presse-papiers
drive-copy-failed = Impossible de copier le lien dans le presse-papiers.
drive-link-failed = Impossible de créer le lien de partage.
drive-share-link-title = Lien de partage

# #3730 — next bounded page of immediate children
drive-load-more = Charger plus

# #3718 — derived Office artifact classification
artifact-classification-downgrade = Libellé affiché ; le filigrane complet s'applique à l'aperçu et à l'exportation.
artifact-classification-missing = Le document source n'a pas de classification ; l'aperçu n'est pas disponible.
artifact-classification-expired = Cet aperçu hébergé a expiré. Rouvrez le document source pour un nouvel aperçu.
artifact-classification-level-public = Public
artifact-classification-level-internal = Interne
artifact-classification-level-confidential = Confidentiel
artifact-classification-level-restricted = Restreint
artifact-classification-unknown = La classification source n'est pas reconnue ; l'artefact n'a pas été produit.
artifact-classification-view-denied = Vous n'avez pas l'autorisation de consulter ce document.
artifact-classification-expiry-missing = Une exportation temporaire nécessite une politique d'expiration avant d'être produite.
artifact-classification-label-missing = Le libellé de classification source est absent ; l'artefact n'a pas été produit.
artifact-classification-label-missing-alt = Demandez au propriétaire du document de définir le libellé de classification, puis réessayez.
artifact-classification-search-excerpt = Un extrait de recherche supprimerait le libellé et le filigrane requis.
artifact-classification-search-excerpt-alt = Ouvrez l'aperçu étiqueté au lieu d'indexer un extrait.
artifact-classification-reshare-policy = La politique source n'autorise pas le repartage de ce dérivé.
artifact-classification-reshare-audience = La politique source ne consigne aucun public approuvé pour ce dérivé.
artifact-classification-print-denied = L'impression est une autorisation distincte de la consultation ou de l'exportation.
artifact-classification-download-denied = Une copie durable nécessite une autorisation de téléchargement explicite.
artifact-classification-export-denied = L'exportation est une autorisation distincte de la consultation, de l'impression ou du repartage.
artifact-classification-export-policy = La politique de classification source n'autorise pas l'exportation.
artifact-classification-export-policy-alt = Demandez au propriétaire du document une copie approuvée pour l'exportation.

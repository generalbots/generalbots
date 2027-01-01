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

# #4661 — Drive format registry and metadata/preview cards
drive-format-metadata = Métadonnées
drive-format-open = Ouvrir
drive-format-open-new-tab = Ouvrir dans un nouvel onglet
drive-format-retry = Réessayer les métadonnées
drive-format-unknown-format = Format non catalogué
drive-format-spoofed = L’extension ne correspond pas au contenu du fichier.
drive-format-encrypted-title = Fichier chiffré
drive-format-encrypted-detail = Ce fichier est chiffré ou protégé par mot de passe. L’aperçu du contenu n’est pas disponible.
drive-format-truncated-title = Le fichier est tronqué
drive-format-truncated = Le fichier est tronqué ou endommagé ; les métadonnées sont partielles.
drive-format-corrupt-title = Le fichier est peut-être corrompu
drive-format-corrupt = Le fichier semble corrompu ; les métadonnées peuvent être incomplètes.
drive-format-empty-detail = Ce fichier n’a aucun contenu à afficher.
drive-format-no-preview-title = Aperçu indisponible pour ce format
drive-format-no-preview-detail = Ce type de fichier est catalogué, mais le navigateur ne peut pas afficher son contenu. Téléchargez-le ou ouvrez-le avec son application.
drive-format-uncatalogued-title = Format non catalogué
drive-format-uncatalogued-detail = Ce format ne figure pas dans le registre de formats de Drive. Les informations génériques du fichier sont affichées.
drive-format-partial-detail = Certaines métadonnées n’ont pas pu être lues dans les limites définies.
drive-format-metadata-failed = Les métadonnées n’ont pas pu être lues. Les informations génériques sont affichées ; réessayez ou téléchargez le fichier.
drive-format-archive-title = Métadonnées de l’archive
drive-format-archive-no-listing = La liste n’est pas disponible pour ce format d’archive ; les métadonnées sont affichées à la place.
drive-format-archive-contents = Contenu de l’archive
drive-format-entries-label = entrées
drive-format-archive-name = Nom
drive-format-archive-size = Taille
drive-format-archive-compressed = Compressé
drive-format-archive-modified = Modifié
drive-preview-reading = Lecture du fichier...
drive-preview-reading-metadata = Lecture des métadonnées du fichier...
drive-format-status-ok = OK
drive-format-status-partial = Partiel
drive-format-status-encrypted = Chiffré
drive-format-status-truncated = Tronqué
drive-format-status-corrupt = Corrompu
drive-format-status-empty = Vide
drive-format-status-not-catalogued = Non catalogué
drive-format-status-failed = Erreur de métadonnées
drive-format-category-archive = Archive
drive-format-category-document = Document
drive-format-category-spreadsheet = Feuille de calcul
drive-format-category-presentation = Présentation
drive-format-category-image = Image
drive-format-category-audio = Audio
drive-format-category-video = Vidéo
drive-format-category-code = Code
drive-format-category-data = Données
drive-format-category-config = Configuration
drive-format-category-font = Police
drive-format-category-email = E-mail
drive-format-category-calendar = Calendrier
drive-format-category-contact = Contact
drive-format-category-disk-image = Image disque
drive-format-category-installer = Programme d’installation
drive-format-category-executable = Exécutable
drive-format-category-database = Base de données
drive-format-category-3d = Modèle 3D
drive-format-category-cad = CAO
drive-format-category-text = Texte
drive-format-category-unknown = Inconnu
drive-format-fact-format = Format
drive-format-fact-category = Catégorie
drive-format-fact-mime = Type MIME
drive-format-fact-extension = Extension
drive-format-fact-size = Taille
drive-format-fact-sha256 = SHA-256
drive-format-fact-detection = Détection
drive-format-fact-confidence = Confiance
drive-format-fact-spoofed = Extension incohérente
drive-format-fact-entry-count = Entrées
drive-format-fact-total-uncompressed = Taille non compressée
drive-format-fact-total-compressed = Taille compressée
drive-format-fact-ratio = Taux de compression
drive-format-fact-encrypted = Chiffré
drive-format-fact-original-name = Nom d’origine
drive-format-fact-top-level-names = Entrées de premier niveau
drive-format-fact-dimensions = Dimensions
drive-format-fact-color-space = Espace colorimétrique
drive-format-fact-depth = Profondeur de bits
drive-format-fact-animated = Animé
drive-format-fact-pages = Pages
drive-format-fact-sheets = Feuilles
drive-format-fact-slides = Diapositives
drive-format-fact-title = Titre
drive-format-fact-author = Auteur
drive-format-fact-duration = Durée
drive-format-fact-codec = Codec
drive-format-fact-sample-rate = Fréquence d’échantillonnage
drive-format-fact-channels = Canaux
drive-format-fact-encoding = Encodage
drive-format-fact-line-count = Lignes
drive-format-fact-valid = Valide
drive-format-fact-format-version = Version du format
drive-format-fact-tables = Tables
drive-format-fact-family = Famille
drive-format-fact-style = Style
drive-format-fact-architecture = Architecture
drive-format-fact-bits = Bits
drive-format-fact-page-size = Taille de page
drive-format-fact-triangles = Triangles
drive-format-fact-vertices = Sommets
drive-format-fact-subject = Objet
drive-format-fact-from = De
drive-format-fact-date = Date
drive-format-fact-modified = Modifié
drive-format-preview-of = Aperçu de { $name }
drive-format-fact-blocks = Blocs
drive-format-fact-stream-check = Contrôle d'intégrité
drive-format-fact-compression-level = Niveau de compression
drive-format-fact-container = Conteneur
drive-format-fact-volume-id = ID de volume
drive-format-fact-system-id = ID système
drive-format-fact-volume-set-id = ID du jeu de volumes
drive-format-fact-publisher = Éditeur
drive-format-fact-preparer = Préparateur de données
drive-format-fact-application = Application
drive-format-fact-block-count = Nombre de blocs
drive-format-fact-block-size = Taille de bloc
drive-format-fact-volume-set-size = Taille du jeu de volumes
drive-format-fact-volume-sequence = Séquence de volume
drive-format-method-magic = Octets magiques
drive-format-method-text-extension = Texte + extension
drive-format-method-sniff = Analyse du contenu
drive-format-method-text = Contenu texte
drive-format-method-extension = Extension seule
drive-format-method-none = Aucun
drive-format-confidence-high = Élevée
drive-format-confidence-medium = Moyenne
drive-format-confidence-low = Faible
drive-format-value-yes = Oui
drive-format-value-no = Non

# #4740 — Drive MVP fixture, archive preview/compression and localized states
drive-add-starred = Ajouter aux favoris
drive-archive-compress-prompt = Nom de l’archive :
drive-archive-compressed = Créé { $name }
drive-archive-compressed-col = Compressé
drive-archive-downloaded = Archive téléchargée
drive-archive-empty = Cette archive est vide.
drive-archive-loading = Chargement de l’archive...
drive-archive-name-col = Nom
drive-archive-preview-unavailable = L’aperçu d’archive n’est pas disponible pour cet emplacement.
drive-archive-size-col = Taille
drive-archive-truncated = Affichage des { $count } premières entrées.
drive-archive-unreadable = Cette archive n’a pas pu être lue.
drive-ask-ai-action = Demander à l’IA
drive-back-to-files = Retour aux fichiers
drive-building-archive = Création de l’archive...
drive-building-archive-for = Création de l’archive pour { $name }...
drive-cached-offline = Affichage des fichiers en cache (hors ligne)
drive-clipboard-copied = { $count } élément(s) copié(s)
drive-clipboard-cut = { $count } élément(s) coupé(s)
drive-clipboard-moved = { $count } élément(s) déplacé(s)
drive-clipboard-paste-failed = { $count } élément(s) ont échoué et sont conservés pour réessayer
drive-comments-action = Commentaires
drive-confirm-title = Confirmer
drive-copied-to-clipboard = Copié dans le presse-papiers
drive-copy-path = Copier le chemin
drive-copy-path-failed = Échec de la copie du chemin : { $error }
drive-create-link = Créer un lien
drive-cut = Couper
drive-cut-to-clipboard = Coupé dans le presse-papiers
drive-delete-failed = Échec de la suppression : { $error }
drive-downloaded-name = Téléchargé { $name }
drive-duplicate-failed = Échec de la duplication : { $error }
drive-duplicated-as = Dupliqué sous "{ $name }"
drive-empty-folder-desc = Téléversez des fichiers ou créez un nouveau dossier pour commencer.
drive-empty-trash = Vider la corbeille
drive-empty-trash-failed = Échec du vidage de la corbeille : { $error }
drive-export-failed = Échec de l’exportation pour { $errors }
drive-folder-created = Dossier "{ $name }" créé
drive-item-restored = Élément restauré
drive-link-revoked = Lien révoqué
drive-moved-to-trash = Déplacé vers la corbeille
drive-new-folder-prompt = Saisissez le nom du dossier :
drive-open = Ouvrir
drive-open-failed = Impossible d’ouvrir le fichier
drive-open-folder = Ouvrir le dossier
drive-paste-into-folder = Coller dans le dossier
drive-path-copied = Chemin copié
drive-preview-action = Aperçu
drive-recent-empty-desc = Les fichiers que vous ouvrez ou téléversez apparaissent ici, depuis tous les emplacements de Drive.
drive-remove-starred = Retirer des favoris
drive-rename-failed = Échec du renommage : { $error }
drive-rename-prompt = Saisissez le nouveau nom :
drive-renamed-to = Renommé en "{ $name }"
drive-restore-failed = Échec de la restauration : { $error }
drive-revoke = Révoquer
drive-revoke-failed = Échec de la révocation : { $error }
drive-root-requires-org = L’onglet Racine nécessite un compartiment d’organisation (.gborg)
drive-search-found = { $count } résultat(s) trouvé(s)
drive-search-hint = La recherche couvre les noms de fichiers et le texte dans les fichiers texte, PDF, DOCX et XLSX.
drive-search-no-matches = Aucune correspondance pour "{ $query }"
drive-select-download-first = Sélectionnez des fichiers ou un dossier à télécharger
drive-share-email-to-placeholder = name@example.com, other@example.com
drive-share-expires = Expiration du lien
drive-share-expiry-1 = Dans 1 jour
drive-share-expiry-30 = Dans 30 jours
drive-share-expiry-7 = Dans 7 jours
drive-share-expiry-never = Jamais (non recommandé)
drive-share-failed-generic = Impossible de partager le dossier.
drive-share-folder = Partager le dossier
drive-share-folder-title = Partager le dossier "{ $name }"
drive-share-link-action = Partager le lien
drive-share-modal-title = Partager "{ $name }"
drive-share-optional-message = Message facultatif
drive-share-reach-host = Toute personne pouvant joindre { $host } peut ouvrir ce lien.
drive-share-reach-local = Seule cette machine peut ouvrir ce lien.
drive-share-recipient-placeholder = E-mail ou nom d’utilisateur
drive-share-send-email-heading = Envoyer le lien par e-mail
drive-share-send-link = Envoyer le lien
drive-share-with-person = Partager avec une personne
drive-shared-actions-heading = Actions
drive-shared-owner-heading = Propriétaire
drive-shared-path-heading = Chemin
drive-shared-permissions-heading = Autorisations
drive-sharing = Partage…
drive-star-action = Ajouter aux favoris
drive-star-added = Ajouté aux favoris
drive-star-failed = Échec de l’ajout aux favoris : { $error }
drive-star-removed = Retiré des favoris
drive-storage-available = { $size } disponibles
drive-storage-of = { $used } sur { $total }
drive-trash-confirm-file = Déplacer "{ $name }" vers la corbeille ? Il peut être restauré pendant 30 jours.
drive-trash-confirm-many = Déplacer { $count } élément(s) vers la corbeille ? Ils peuvent être restaurés pendant 30 jours.
drive-trash-days-left = { $count } jour(s) restant(s)
drive-trash-deleted = Supprimé { $date }
drive-trash-emptied = Corbeille vidée
drive-trash-folder-tag = (dossier)
drive-trash-moved-summary = { $moved } sur { $total } élément(s) déplacé(s) vers la corbeille
drive-trash-purge-due = suppression échue
drive-unstar-action = Retirer des favoris
drive-upload-failed-for = Échec du téléversement de { $name } : { $error }
drive-uploaded-name = Téléversé { $name }
drive-uploading-pasted = Téléversement de { $count } fichier(s) collé(s)...

# #4740 — localized Drive error states
drive-error-generic = Un problème est survenu. Veuillez réessayer.
drive-error-network = Impossible de joindre le serveur. Vérifiez votre connexion.
drive-error-unauthorized = Vous devez vous connecter pour y accéder.
drive-error-forbidden = Vous n’avez pas la permission pour cette action.
drive-error-not-found = Le fichier ou le dossier est introuvable.
drive-error-unavailable = Le serveur est temporairement occupé. Réessayez dans un instant.
drive-error-server = Un problème est survenu sur le serveur.

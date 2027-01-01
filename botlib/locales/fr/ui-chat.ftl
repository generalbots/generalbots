# =============================================================================
# General Bots — fr — Chat
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Chat
# -----------------------------------------------------------------------------
chat-title = Discuter
chat-placeholder = Tapez votre message...
chat-send = Envoyer
chat-new-conversation = Nouvelle conversation
chat-history = Historique des discussions
chat-clear = Effacer le chat
chat-export = Exporter la discussion
chat-typing = { $name } est en train d'écrire...
chat-online = En ligne
chat-offline = Hors ligne
chat-last-seen = Vu pour la dernière fois { $time }
chat-mention-title = Entité de référence
chat-mention-placeholder = Message... (tapez @ pour mentionner)
chat-mention-search = Rechercher des entités...
chat-mention-no-results = Aucun résultat trouvé
chat-mention-type-hint = Tapez : pour rechercher

# Additional Chat translations
chat-camera = Caméra
chat-camera-title = Prendre une photo
chat-camera-capture = Prendre la photo
chat-camera-cancel = Annuler
chat-camera-sent = Photo envoyée.
chat-camera-denied = L'autorisation de la caméra a été refusée. Autorisez l'accès à la caméra pour l'application de bureau dans les paramètres système pour prendre des photos.
chat-camera-missing = Aucune caméra n'a été trouvée sur cet appareil.
chat-camera-error = Impossible de démarrer la caméra.
chat-camera-unsupported = Cette application de bureau ne fournit pas l'accès à la caméra.
voice-mode-title = Conversation vocale
voice-mode-listening = Écoute… parlez naturellement
voice-mode-thinking = Réflexion…
voice-mode-speaking = Parle…
voice-mode-idle = Conversation vocale
voice-mode-end = Terminer la conversation vocale
chat-message-placeholder = Message...

# Chat message controls and notices
chat-copy-message = Copier le message
chat-copied = Copié
chat-message-copied = Message copié
chat-copy-failed = Échec de la copie
chat-listen-tts = Écouter (TTS)
chat-listen-message = Écouter ce message
chat-image-unavailable = image indisponible
chat-open = Ouvrir
chat-expand = Développer
chat-collapse = Réduire
chat-preview = Aperçu
chat-consent-affected-count = Enregistrements concernés
chat-consent-project = Projet
chat-consent-scope = Portée
chat-consent-operation = Opération
chat-consent-intent = Intention
chat-consent-vibe-declined = Refusé — aucune exécution n'a été lancée pour ce projet.
chat-consent-vibe-expired = Cette demande de consentement a expiré, aucune exécution n'a donc été lancée. Demandez à nouveau pour réessayer.
chat-consent-vibe-not-approved = Cette demande n'a pas pu être approuvée (elle a peut-être expiré). Aucune exécution n'a été lancée.
chat-consent-vibe-project-changed = Le projet sélectionné a changé après la revue, aucune exécution n'a donc été lancée.
chat-consent-vibe-missing-intent = La demande revue ne contient pas d'intention, aucune exécution n'a donc été lancée.
chat-consent-vibe-chat-unavailable = Chat n'est pas disponible pour confirmer l'exécution, aucune exécution n'a donc été lancée.
chat-consent-vibe-run-checking = Exécution #{ $id } — vérification du statut…
chat-consent-vibe-run-queued = Exécution #{ $id } — en file d'attente
chat-consent-vibe-run-waiting = Exécution #{ $id } — en attente de consentement
chat-consent-vibe-run-running = Exécution #{ $id } — en cours
chat-consent-vibe-run-completed = Exécution #{ $id } — terminée
chat-consent-vibe-run-failed = Exécution #{ $id } — échouée
chat-consent-vibe-run-cancelled = Exécution #{ $id } — annulée
chat-consent-vibe-run-unknown = Exécution #{ $id } — statut indisponible, ouvrez Run Logger
chat-consent-vibe-run-stale = Exécution #{ $id } — statut indisponible, ouvrez Run Logger
chat-consent-open-run-logger = Ouvrir Run Logger
chat-close-preview = Fermer l'aperçu
chat-preview-load-failed = Impossible de charger l'aperçu.
chat-attachment-owner-unrecorded = Ce fichier a été téléversé avant l’enregistrement du propriétaire de la pièce jointe ; il ne peut donc être ni prévisualisé ni téléchargé. Téléversez-le à nouveau pour l’ouvrir.
chat-show-more = Afficher plus
chat-show-less = Afficher moins
chat-tool = outil
chat-param = paramètre
chat-params = paramètres
chat-tool-result = Résultat de l'outil
chat-retry = Réessayer
chat-open-as-document = Ouvrir comme document
chat-show-more-history = afficher plus…
chat-disconnected-reconnecting = Discussion déconnectée. Reconnexion...
chat-connect-retrying = Impossible d'atteindre le serveur de discussion. Nouvelle tentative...
chat-connection-lost = Connexion perdue. Tentative de reconnexion...
chat-attachment-sent = Pièce jointe envoyée : 
chat-attachments-sent = Pièces jointes envoyées : 
chat-message-not-delivered = Message non livré — reconnexion
chat-attachment-read-failed = Impossible de lire une pièce jointe. Joignez-la de nouveau.
chat-attachment-queued = La connexion revient bientôt — pièce jointe en file d'attente
chat-reconnecting-queued = Reconnexion — votre message sera envoyé lorsque la connexion sera rétablie.
chat-bot-private-signin = Ce bot est privé — connectez-vous pour continuer
chat-approved-plan = Plan approuvé : 
chat-retrying-attachment = Nouvelle tentative de pièce jointe
chat-expanded-preview = Aperçu agrandi

# #2362 — chat code/artifact control labels
chat-code-show-all = Show all
chat-code-lines = lines
chat-artifact-save-drive = Save to Drive
chat-artifact-download-svg = Download SVG
chat-artifact-download-png = Download PNG
chat-artifact-open-canvas = Open in Canvas
chat-artifact-folder = Folder (optional)
chat-artifact-kind-markdown = Markdown document
chat-artifact-kind-html = HTML page
chat-artifact-kind-code = Code
chat-artifact-words = words

# #2362 — attachment action label
chat-open-in-app = Open in app
# Assistant-look chat: transcript export and answer feedback
chat-export-actions = Actions de la conversation
chat-export-md = Exporter la conversation en Markdown
chat-export-print = Imprimer ou enregistrer en PDF
chat-export-done = Conversation exportée
chat-export-empty = Rien à exporter pour l'instant
chat-export-untitled = Conversation
chat-export-user = Vous
chat-export-assistant = Assistant
chat-feedback-label = Avis sur la réponse
chat-feedback-good = Bonne réponse
chat-feedback-bad = Mauvaise réponse
chat-feedback-comment = Que pourrait-on améliorer ?
chat-feedback-send = Envoyer
chat-staged-files = Fichiers joints
chat-staged-close = Fermer l'aperçu
chat-camera-waiting = Waiting for the camera to start…
chat-camera-waiting-frames = Permission granted; waiting for video frames
chat-camera-ready = Camera ready. Take the photo or cancel.
chat-camera-started = Camera started — tap Take photo.
chat-camera-no-device = no video device
chat-camera-device = video device
chat-camera-no-frames = The camera preview did not start. Choose a photo from the system picker instead.
chat-camera-timeout = The camera did not answer. Choose a photo from the system picker instead.

# Chat engineer status strip (#2342)
chat-status-bot = Bot
chat-status-session = Session
chat-status-model = Modèle
chat-status-state = État
chat-status-no-session = —
chat-status-copy-session = Copier l’ID de session
chat-status-copied = Copié
chat-status-idle = Inactif
chat-status-streaming = Diffusion
chat-status-thinking = Réflexion
chat-status-error = Erreur
chat-status-stopped = Arrêté

chat-response-ready = Réponse prête
chat-response-started = L'assistant répond
chat-tool-result-ready = Résultat de l'outil disponible

# semantic i18n key (#2542)
chat-no-suggestions-available = Aucune suggestion disponible

# #4734 — deterministic sample chat fixture suggestions (no external model)
chat-fixture-suggestion-notes = Résumez les notes d'exemple
chat-fixture-suggestion-tool = Exécutez l'outil de l'espace d'exemple
chat-fixture-tool-description = Vérifie que l'outil déterministe de l'espace d'exemple répond localement sans modèle externe.

# semantic i18n key (#2542)
chat-start-conversation = Démarrer une conversation

# semantic i18n key (#2542)
chat-empty-hint = Saisissez un message ci-dessous ou utilisez la saisie vocale

# semantic i18n key (#2542)
chat-no-conversations-yet = Aucune conversation pour l'instant

# semantic i18n key (#2542)
chat-context-label = Contexte :

# semantic i18n key (#2542)
chat-select-context = Sélectionner un contexte...

# semantic i18n key (#2542)
chat-no-contexts-configured = Aucun contexte configuré

# semantic i18n key (#2542)
projector-title = Visionneuse de contenu

# semantic i18n key (#2542)
projector-loading-content = Chargement du contenu...

# semantic i18n key (#2542)
projector-slide-info = Diapositive 1 sur 1

# semantic i18n key (#2542)
projector-code-info = code.rs

# Projector viewer control (#2542)
chat-projector-rotate = Tourner
projector-input-destination = la visionneuse de contenu

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
chat-empty-title = Commencez la conversation
chat-empty-desc = Saisissez un message ci-dessous ou choisissez une suggestion proposée par le bot.
chat-empty-action = Écrire le premier message

chat-empty-plan = Planifier un objectif
chat-plan-goal-title = Planifier un objectif
chat-plan-goal-context = Planification d'objectif
chat-plan-goal-prompt = Aidez-moi à décomposer un objectif
chat-plan-goal-question = Quel objectif devons-nous décomposer ?
chat-plan-goal-open = Planifier dans Chat
chat-plan-goal-unavailable = La planification d'objectif n'est pas disponible dans Chat pour le moment. Votre brouillon a été conservé.

# -----------------------------------------------------------------------------
# #2342 — chat engineer UX: slash commands, help, inspect/copy-markdown
# -----------------------------------------------------------------------------
chat-cmd-menu-title = Commands
chat-cmd-help = Show keyboard shortcuts
chat-cmd-new = Start a new conversation
chat-cmd-clear = Clear this conversation
chat-cmd-stop = Stop generating
chat-stop = Arrêter
chat-cmd-failed = Command failed
chat-help = Keyboard shortcuts
chat-inspect = Inspect
chat-inspect-title = Message details
chat-inspect-sender = Sender
chat-inspect-id = Message id
chat-inspect-no-id = none
chat-inspect-length = Characters
chat-copy-markdown = Copy as Markdown
chat-copied-markdown = Copied as Markdown

# Model attribution on each bot answer
chat-model-written-by = Réponse écrite par

# Assistant parity in chat
assistant-parity-block-allow = Autoriser
assistant-parity-block-allowed = Autorisé
assistant-parity-block-api-command = Commande API
assistant-parity-block-attachment-read = Pièce jointe lue
assistant-parity-block-chars = caractères
assistant-parity-block-command = Commande
assistant-parity-block-decision-failed = Impossible d'enregistrer la décision
assistant-parity-block-denied = Refusé
assistant-parity-block-deny = Refuser
assistant-parity-block-detail = Détail
assistant-parity-block-drive-list = Listage du Drive
assistant-parity-block-drive-read = Fichier Drive lu
assistant-parity-block-drive-search = Recherche Drive
assistant-parity-block-elapsed = Écoulé
assistant-parity-block-error = Erreur
assistant-parity-block-file = Fichier
assistant-parity-block-kb-search = Recherche dans la base de connaissances
assistant-parity-block-notice = Avis
assistant-parity-block-path = Chemin
assistant-parity-block-permission = Autorisation demandée
assistant-parity-block-query = Requête
assistant-parity-block-read = Lire
assistant-parity-block-reason = Raison
assistant-parity-block-result = Résultat
assistant-parity-block-retry = Réessayer
assistant-parity-block-seconds = s
assistant-parity-block-size = Taille
assistant-parity-block-status-done = Terminé
assistant-parity-block-status-failed = Échoué
assistant-parity-block-status-needs-you = Nécessite votre intervention
assistant-parity-block-status-running = En cours
assistant-parity-block-step = Étape
assistant-parity-block-thinking = Réflexion
assistant-parity-block-tool = Outil
assistant-parity-block-tool-run = Exécution d'outil
assistant-parity-block-total = Total
assistant-parity-block-truncated = tronqué
assistant-parity-block-type = Type
assistant-parity-block-yes = Oui
chat-parity-attach-title = Aperçu de la pièce jointe
chat-parity-attach-unavailable = Contenu indisponible - utilisez Télécharger pour ouvrir ce fichier.
chat-parity-attach-download-failed = Impossible de télécharger la pièce jointe.
chat-parity-model-tiers = Auto et niveaux
chat-parity-model-accounts = Comptes des fournisseurs
chat-parity-model-local = Local et gratuit
chat-drive-parity-attaching = Ajout...
chat-drive-parity-cancel = Annuler
chat-drive-parity-close = Fermer
chat-drive-parity-copy-failed = Impossible de copier le lien dans le presse-papiers.
chat-drive-parity-delete = Supprimer
chat-drive-parity-deleted = Supprimé
chat-drive-parity-delete-failed = Impossible de supprimer le fichier.
chat-drive-parity-delete-question = Supprimer ce fichier ?
chat-drive-parity-delete-title = Supprimer le fichier
chat-drive-parity-deleting = Suppression...
chat-drive-parity-download = Télécharger
chat-drive-parity-download-failed = Impossible de télécharger le fichier.
chat-drive-parity-downloading = Téléchargement...
chat-drive-parity-link-copied = Lien copié dans le presse-papiers
chat-drive-parity-link-creating = Création du lien...
chat-drive-parity-link-denied = Vous n'avez pas l'autorisation de partager ce fichier.
chat-drive-parity-link-failed = Impossible de créer le lien de partage.
chat-drive-parity-more = Plus d'actions
chat-drive-parity-new-name = Nouveau nom
chat-drive-parity-preview = Aperçu
chat-drive-parity-preview-failed = Impossible d'afficher l'aperçu du fichier.
chat-drive-parity-previewing = Ouverture de l'aperçu...
chat-drive-parity-rename = Renommer
chat-drive-parity-renamed = Renommé
chat-drive-parity-rename-failed = Impossible de renommer le fichier.
chat-drive-parity-rename-title = Renommer le fichier
chat-drive-parity-renaming = Renommage...
chat-drive-parity-share-link = Copier le lien de partage
chat-drive-parity-unavailable = Cette action n'est pas disponible dans ce déploiement.
chat-drive-parity-use-in-chat = Utiliser dans la conversation
chat-drive-parity-versions = Historique des versions
chat-drive-parity-versions-denied = Vous n'avez pas l'autorisation de consulter l'historique de ce fichier.
chat-drive-parity-versions-empty = Aucune version précédente enregistrée. Les versions sont enregistrées lorsque vous écrasez un fichier.
chat-drive-parity-versions-failed = Impossible de charger l'historique des versions.
chat-drive-parity-versions-loading = Chargement des versions...
chat-drive-parity-versions-restore = Restaurer
chat-drive-parity-versions-restore-denied = Vous n'avez pas l'autorisation de restaurer cette version.
chat-drive-parity-versions-restore-failed = Impossible de restaurer cette version.
chat-drive-parity-versions-restored = Version restaurée
chat-drive-upload = Envoyer
chat-drive-upload-done = { $count } fichier(s) envoyés vers Drive.
chat-drive-upload-error-forbidden = Vous ne pouvez pas écrire dans ce dossier. Demandez l'accès en modification à son propriétaire.
chat-drive-upload-error-network = Impossible de joindre le serveur. Vérifiez la connexion et réessayez.
chat-drive-upload-error-read = Cet ordinateur n'a pas pu lire le fichier.
chat-drive-upload-error-rejected = Le serveur a refusé le fichier : { $detail }
chat-drive-upload-error-server = Le serveur n'a pas pu enregistrer le fichier. Réessayez dans un instant.
chat-drive-upload-error-too-large = Le serveur a refusé le fichier : il dépasse la limite d'envoi de Drive.
chat-drive-upload-error-unauthorized = Votre session a expiré. Reconnectez-vous pour envoyer des fichiers.
chat-drive-upload-failed = Impossible d'envoyer { $count } fichier(s) :
chat-drive-upload-partial = { $done } sur { $total } envoyés. Non envoyés :
chat-drive-upload-progress = Envoi de { $done } sur { $total } : { $name }
chat-drive-upload-rejected = { $name } fait { $size } ; la limite de Drive est de { $max } Mo par fichier.
chat-parity-agent-does = L'agent s'en charge
chat-parity-back = Retour
chat-parity-checked-now = Vérifié à l'instant
chat-parity-close = Fermer
chat-parity-coming-soon = Bientôt disponible
chat-parity-cost-contract = Selon votre contrat
chat-parity-cost-free = Gratuit
chat-parity-cost-free-limit = Gratuit, avec limites d'usage
chat-parity-cost-sub = Votre abonnement
chat-parity-cuda-no = Aucun GPU adapté détecté
chat-parity-cuda-yes = Carte graphique détectée
chat-parity-depends-agent = Dépend de l'agent
chat-parity-driver = Pilote
chat-parity-engine = Moteur utilisé
chat-parity-feature-docs = Documents
chat-parity-feature-ocr = Texte dans les images
chat-parity-feature-photos = Photos et graphiques
chat-parity-feature-web = Recherche web
chat-parity-features = Fonctionnalités actives
chat-parity-gains = Vos avantages
chat-parity-go-agent = Va chez le fournisseur de l'agent
chat-parity-go-ext = Va à un fournisseur externe
chat-parity-go-net = Reste dans le réseau de votre organisation
chat-parity-go-server = Va vers le serveur que vous avez défini
chat-parity-guide = Vous ne savez pas lequel choisir ?
chat-parity-guide-sub = Répondez à deux questions.
chat-parity-in-use = En cours d'utilisation
chat-parity-load-failed = Impossible de charger ces informations.
chat-parity-loading = Chargement...
chat-parity-machine = Cet ordinateur
chat-parity-machine-ok = Cet ordinateur dispose de : %d, %v Go
chat-parity-machine-slow = Cet ordinateur n'a pas de carte graphique adaptée : ce serait lent
chat-parity-need-acp = Installez l'agent et connectez-vous à votre compte
chat-parity-need-free = Rien
chat-parity-need-local = Une carte graphique de 6 Go ou plus et un téléchargement de 4 à 6 Go
chat-parity-need-own = L'adresse du serveur et une clé
chat-parity-no-read = Ne lit pas
chat-parity-no-work = Ne fonctionne pas
chat-parity-none-found = Aucun trouvé
chat-parity-not-yet = Pas encore
chat-parity-only-net = Uniquement avec un serveur sur votre réseau
chat-parity-optional = Optionnel, vous l'activez
chat-parity-pick = Choisissez une option
chat-parity-priv-ext = Vos conversations sont envoyées à un hôte externe (%h).
chat-parity-priv-local = Vos conversations restent sur cet ordinateur.
chat-parity-priv-net = Vos conversations sont envoyées au serveur de votre organisation (%h).
chat-parity-privacy = Confidentialité
chat-parity-q1 = Ce que vous écrivez peut-il quitter cet ordinateur ?
chat-parity-q1-help = Pensez aux informations confidentielles ou personnelles.
chat-parity-q1-no = Non, doit rester ici
chat-parity-q1-no-desc = Seul le traitement local est acceptable.
chat-parity-q1-yes = Oui, peut quitter
chat-parity-q1-yes-desc = Un service externe peut la traiter.
chat-parity-q2-no = Non, ou je ne sais pas
chat-parity-q2-no-desc = Pas de serveur ni de clé d'entreprise.
chat-parity-q2-open = Votre organisation propose-t-elle un serveur ou une clé IA ?
chat-parity-q2-open-help = En cas de doute, renseignez-vous auprès de l'IT.
chat-parity-q2-secret = Votre organisation autorise-t-elle l'IA externe ?
chat-parity-q2-secret-help = Certaines politiques interdisent les services externes.
chat-parity-q2-secret-no-desc = L'IA externe n'est pas autorisée.
chat-parity-q2-secret-yes-desc = L'IA externe est autorisée.
chat-parity-q2-yes = Oui
chat-parity-q2-yes-desc = Un serveur ou une clé d'entreprise est disponible.
chat-parity-reads = Lit
chat-parity-ready = Prêt
chat-parity-rec-free = Commencez par le modèle gratuit : aucune configuration. Pour les sujets confidentiels, préférez cet ordinateur.
chat-parity-rec-local = Utilisez cet ordinateur : rien ne sort et la carte graphique est adaptée.
chat-parity-rec-local-slow = Cet ordinateur n'a pas de carte graphique adaptée à un modèle local. Utilisez le serveur de votre organisation sur son réseau.
chat-parity-rec-local-tight = Un modèle local fonctionnera, mais pourrait être lent avec cette carte graphique.
chat-parity-rec-own = Utilisez le serveur ou la clé de votre organisation : le contrat définit le coût et les limites.
chat-parity-rec-own-net = Utilisez le serveur de votre organisation sur son réseau pour garder les données privées.
chat-parity-restart = Recommencer
chat-parity-retry = Réessayer
chat-parity-row-cost = Coût
chat-parity-row-docs = Documents
chat-parity-row-needs = Vous avez besoin de
chat-parity-row-ocr = Texte dans les images
chat-parity-row-offline = Sans internet
chat-parity-row-photos = Photos et graphiques
chat-parity-row-privacy = Vos textes
chat-parity-row-web = Recherche web
chat-parity-rule = Règle
chat-parity-show-me = Voir comment l'activer
chat-parity-stay-here = Reste sur cet ordinateur
chat-parity-step = Question %n sur 2
chat-parity-sub-acp = Votre abonnement d'agent
chat-parity-sub-free = Prêt à l'emploi
chat-parity-sub-local = Privé et hors ligne
chat-parity-sub-own = De votre organisation
chat-parity-suggested = Suggéré
chat-parity-system-memory = Mémoire système
chat-parity-verdict-bad-gpu = Aucune carte graphique adaptée
chat-parity-verdict-bad-gpu-long = Aucune carte NVIDIA avec CUDA n'a été trouvée. Les modèles locaux tourneraient sur le processeur, beaucoup plus lentement : une réponse peut prendre des minutes. Pour garder vos textes dans le réseau, préférez le serveur de votre organisation.
chat-parity-verdict-capacity = Cette carte exécute des modèles nécessitant jusqu'à %v de mémoire vidéo.
chat-parity-verdict-good = Confortable
chat-parity-verdict-low-vram = Carte avec trop peu de mémoire (%v)
chat-parity-verdict-low-vram-long = La carte dispose de %v de mémoire vidéo ; le plus petit modèle local demande %m.
chat-parity-verdict-mid = Juste mais utilisable
chat-parity-verdict-none = Cet ordinateur n'a pas pu être examiné
chat-parity-video-memory = Mémoire vidéo
chat-parity-where = Choisissez le moteur
chat-parity-where-acp = Agent (ACP)
chat-parity-where-free = Modèle gratuit
chat-parity-where-local = Sur cet ordinateur
chat-parity-where-own = Serveur ou clé propre
chat-parity-where-sub = Comparez les quatre façons d'utiliser l'assistant. Cliquez sur l'une pour voir les détails et l'activer.
chat-parity-works = Fonctionne
chat-parity-workshop = Atelier de l'assistant
chat-parity-workshop-lead = Réglez où et comment votre assistant réfléchit.
chat-parity-workshop-title = Atelier de l'assistant
chat-parity-graphics-card = Carte graphique

# --- #2921 missing keys added to every locale catalogue ---
chat-confirm-title = Confirmer l'action
chat-confirm-unavailable = Confirmation indisponible
chat-copy = Copier
chat-delete = Supprimer
chat-delete-message-confirm = Supprimer ce message de la conversation ?
chat-delete-title = Supprimer le message
chat-edit = Modifier
chat-edit-answer = Modifier le message
chat-edit-cancel = Annuler
chat-edit-save = Enregistrer
chat-edit-saved = Réponse mise à jour
chat-edit-undo = Rétablir
chat-edit-unavailable = La modification n’est pas disponible ici
chat-message-actions = Actions du message
chat-regenerate = Régénérer
chat-regenerate-no-source = Aucun message utilisateur précédent à régénérer
chat-regenerate-unavailable = Impossible de régénérer ce tour
chat-voice-capture-silent = Aucun audio capturé
chat-voice-duplex-audio = Audio
chat-voice-duplex-closed = Session vocale fermée
chat-voice-duplex-connect = Connecter la voix
chat-voice-duplex-connected = Voix connectée
chat-voice-duplex-disabled = Voix désactivée
chat-voice-duplex-error = Erreur vocale
chat-voice-duplex-fallback = Retour au texte
chat-voice-duplex-live = Voix en direct
chat-voice-duplex-lost = Connexion perdue
chat-voice-duplex-timeout = La session vocale a expiré
chat-voice-duplex-unavailable = Voix indisponible
chat-voice-mic-failed = Microphone indisponible
chat-web-title = Recherche web
voice-mode-connecting = Connexion...
voice-mode-fallback-idle = Inactif
voice-mode-fallback-listening = Écoute
voice-mode-fallback-speaking = Parole
voice-mode-fallback-thinking = Réflexion
voice-mode-live-listening = Écoute
voice-mode-live-ready = Prêt
voice-mode-live-speaking = Parole

# gbgov assistant parity: busy-send and actionable engine refusals (#2563)
chat-busy-send-head = La réponse est encore en cours de rédaction
chat-busy-send-text = Attendez la fin de la réponse, ou arrêtez-la et envoyez votre message maintenant.
chat-busy-send-wait = Continuer à attendre
chat-busy-send-stop = Arrêter et envoyer
chat-engine-error-not-linked = Votre compte %label n'est pas connecté. Choisissez un autre modèle ou connectez le compte dans les paramètres.
chat-engine-error-switch-off = %label nécessite l'interrupteur Agent activé dans cette conversation.
chat-engine-error-unavailable = Les agents par abonnement ne sont pas disponibles sur cet ordinateur. Choisissez un autre modèle.
chat-engine-error-model-unavailable = Le modèle %model n'est pas disponible sur %label. Choisissez un autre modèle.
chat-engine-error-workspace-failed = La machine virtuelle de l'agent n'a pas pu démarrer. Vérifiez son état et réessayez.
chat-engine-error-account-model-off = Le modèle %model n'est pas activé pour %label. Choisissez un autre modèle.
chat-engine-error-free-unavailable = Le modèle gratuit est indisponible pour le moment. Réessayez plus tard ou choisissez un autre modèle.
chat-engine-error-limit-reached = Vous avez atteint la limite d'utilisation de votre forfait sur %label. %when Choisissez un autre modèle.
chat-engine-error-unsafe-version = Cette version de %label (%version) a été bloquée car elle n'a pas demandé d'autorisation avant d'agir. Choisissez un autre modèle.
chat-engine-error-choose-model = Choisir un autre modèle
chat-engine-error-back-at = Revient %when.

# #3007 — region name for the chat composer
chat-message-composer = Zone de saisie

# -----------------------------------------------------------------------------
# Connect a provider from the conversation (#3289)
# -----------------------------------------------------------------------------
chat-connect-title = Connecter une intégration
chat-connect-title-name = Connecter { $name }
chat-connect-loading = Chargement des champs du fournisseur…
chat-connect-unsupported = Ce fournisseur ne peut pas encore être connecté depuis le chat. Ouvrez l'application Intégrations pour le configurer.
chat-connect-no-workspace = Il n'existe pas encore d'espace de travail avec un bot actif : l'identifiant n'a nulle part où aller.
chat-connect-unavailable = Le catalogue d'intégrations n'a pas répondu. Ouvrez l'application Intégrations pour continuer.
chat-connect-invalid = Les valeurs ont été refusées. Vérifiez les champs et réessayez.
chat-connect-expired = Votre session a expiré. Reconnectez-vous et réessayez.
chat-connect-forbidden = Cet espace de travail ne vous autorise pas à connecter ce fournisseur.
chat-connect-exists = Ce fournisseur est déjà connecté.
chat-connect-vault = Le coffre d'identifiants est indisponible. Rien n'a été enregistré ; réessayez dans un instant.
chat-connect-missing = Remplissez : { $list }
chat-connect-storing = Enregistrement de l'identifiant…
chat-connect-display-name = Connexion { $name }
chat-connect-failed = La connexion n'a pas pu être créée. Réessayez.
chat-connect-submit = Connecter en toute sécurité
chat-connect-submit-done = Connecté
chat-connect-done = Connecté. La connexion { $id } est prête.
chat-connect-done-plain = Connecté et prêt.
chat-connect-oauth = Ce fournisseur se connecte via son propre écran de consentement ; aucune clé n'est saisie ici.
chat-connect-authorize = Autoriser { $name }
chat-connect-cancel = Annuler
chat-connect-cancelled = Configuration de la connexion annulée. Rien n'a été enregistré.
chat-connect-forbidden-role = Votre rôle ({ $role }) ne peut pas connecter d'intégrations dans cet espace de travail. Demandez à un administrateur.
chat-connect-verifying = Vérification de la connexion…
chat-connect-verified = Connexion créée. Dernier statut du test : { $status }.
chat-connect-verify-failed = La vérification a échoué ({ $status }). Rien n'a été conservé ; réessayez.
chat-connect-verify-unavailable = Connexion créée, mais la vérification n'a pas pu s'exécuter. Continuez dans le chat.
chat-connect-unverified = non vérifié
chat-connect-continue = La connexion { $name } est prête (vérification : { $status }). Continuez ma demande d'origine : { $request }
chat-connect-continue-plain = La connexion { $name } est prête (vérification : { $status }). Continuez avec l'étape suivante.
chat-connected-status = connecté

# #3228 — conversational AutoTask draft consent card (chat-goals.js).
chat-autotask-draft-title = Brouillon d'AutoTask
chat-autotask-draft-goal = Lié à
chat-autotask-draft-program = Source du programme
chat-autotask-draft-actions = Actions du brouillon
chat-autotask-draft-approve = Approuver
chat-autotask-draft-edit = Modifier
chat-autotask-draft-discard = Rejeter
chat-autotask-draft-save = Mettre à jour le brouillon
chat-autotask-draft-cancel-edit = Annuler la modification
chat-autotask-draft-editor-hint = Modifiez le programme ; enregistrer crée un nouveau brouillon.
chat-autotask-draft-edit-hint = Nouveau brouillon. Approuvez à nouveau pour le lier.
chat-autotask-draft-approved = Programme approuvé et lié. Le premier point de contrôle est planifié.
chat-autotask-draft-saved = Programme approuvé et enregistré.
chat-autotask-draft-discarded = Brouillon rejeté. Rien n'a été enregistré.
chat-autotask-draft-expired = Ce brouillon a expiré. Demandez un nouveau brouillon avant d'approuver.
chat-autotask-draft-bound = Ce résultat clé a déjà un AutoTask en cours d'exécution.
chat-autotask-draft-refused = Le programme a été refusé : il ne peut pas être interprété.
chat-autotask-draft-forbidden = Vous n'êtes pas autorisé à lier un programme à ce résultat clé.
chat-autotask-draft-repo-required = Ce bot n'a pas de dépôt, le programme ne peut donc pas être enregistré.
chat-autotask-draft-failed = L'approbation n'a pas pu être envoyée. Réessayez.
chat-autotask-draft-open-runs = Ouvrir l'onglet Exécutions
chat-drive-parity-share-link-title = Lien de partage
chat-drive-parity-copy-link = Copier le lien

# -----------------------------------------------------------------------------
# OAuth return banner (#3289): provider connection outcome
# -----------------------------------------------------------------------------
chat-oauth-connected = Fournisseur connecté avec succès.
chat-oauth-not-completed = La connexion au fournisseur n'a pas été terminée.
chat-oauth-retry = Réessayer

# #3465 — sélection active transmise au chat sans envoi ni perte du brouillon
selection-context-label = { $app } · { $type } · { $title }
selection-context-remove = Retirer le contexte
selection-context-announce = Contexte ajouté : { $title }. Votre brouillon est conservé.
selection-context-cleared = Contexte retiré.
selection-prefill-line = [Contexte : { $app } · { $type } · { $title } · #{ $id }]
selection-type-text = texte
selection-type-item = élément

# #3490 — ask about a message without losing the draft
chat-ask-about = Demander à propos
chat-ask-about-context = À propos de {author} : « {excerpt} »
chat-ask-about-unavailable = Ce message n’est plus disponible.
chat-ask-about-audience = Audience : {audience}
chat-ask-about-jump = Revenir au message
chat-ask-about-remove = Retirer la citation
chat-ask-about-insert = Insérer la question
chat-ask-about-removed = Citation retirée.
chat-ask-about-added = Citation ajoutée. Votre brouillon a été conservé.
chat-ask-about-reply = Citation de réponse ajoutée. Votre brouillon a été conservé.
chat-ask-about-question = Que signifie ce message ?

chat-ask-about-notes-included = Speaker notes included
chat-ask-about-notes-remove = Remove speaker notes
chat-ask-about-notes-remove-short = Remove
chat-ask-about-notes-removed = Speaker notes removed.
chat-ask-about-notes-added = Speaker notes added to the draft. Nothing is sent.
chat-reply = Répondre
chat-you = Vous
chat-assistant = Assistant
chat-this-conversation = Cette conversation
chat-message = message
chat-ask-about-notes-label = Speaker notes (private draft):
chat-controls-web-hint = Utiliser le web/la recherche pour des informations à jour

# #3707 — options de réponse du chat
chat-controls-options = Options
chat-controls-summary-web = Web
chat-controls-summary-agent = Agent
chat-controls-summary-live = Direct
chat-controls-summary-fast = Rapide
chat-controls-model-section = Modèle et destination
chat-controls-model-change = Changer de modèle
chat-controls-model-unknown = Modèle non chargé
chat-controls-response-section = Réglages de réponse
chat-controls-web-label = Recherche web
chat-controls-agent-label = Agent (VM)
chat-controls-agent-hint = Autoriser l’exécution dans l’espace de travail/VM
chat-controls-live-label = Génération directe
chat-controls-live-hint = Générer dans les apps (documents/canevas) via les indications de l’UI
chat-controls-media-label = Type de média
chat-controls-media-hint = Sortie/artefact souhaité
chat-controls-usage-section = Usage et vitesse
chat-controls-tools-section = Plus d’outils

# Chat header / app chrome (#3987)
chat-conversation-untitled = Conversation sans titre
chat-conversation-active = Conversation active : { $title }
chat-conversation-clear = Effacer le contexte
chat-conversation-cleared = Contexte de la conversation effacé
chat-conversation-copy-link = Copier le lien
chat-conversation-delete = Supprimer
chat-conversation-delete-confirm = Supprimer cette conversation ?
chat-conversation-delete-failed = Impossible de supprimer la conversation
chat-conversation-delete-title = Supprimer la conversation
chat-conversation-delete-unavailable = Boîte de confirmation indisponible
chat-conversation-deleted = Conversation supprimée
chat-conversation-export-json = Exporter la transcription (.json)
chat-conversation-export-md = Exporter la transcription (.md)
chat-conversation-exported = Conversation exportée
chat-conversation-link-copied = Lien de la conversation copié
chat-conversation-link-copy-failed = Impossible de copier le lien
chat-conversation-menu = Menu de la conversation
chat-conversation-rename = Renommer
chat-conversation-rename-failed = Impossible de renommer la conversation
chat-conversation-renamed = Conversation renommée
chat-conversation-title = Titre de la conversation
chat-parity-where-browser = Extension du navigateur · IA gratuite
chat-parity-sub-browser = Extension du navigateur associée
chat-parity-browser-title = Extension du navigateur · IA gratuite
chat-parity-browser-desc = L’extension du navigateur connecte vos fournisseurs gratuits ; les identifiants restent dans le navigateur et les invites ne vont qu’au fournisseur choisi.
chat-parity-browser-connected = Extension du navigateur connectée.
chat-parity-browser-unpaired = L’extension du navigateur n’est pas connectée pour ce compte.
chat-parity-browser-connect = Ouvrir Paramètres → Comptes IA
chat-parity-browser-no-models = Aucun fournisseur ou modèle activé n’a été annoncé par l’extension du navigateur.
chat-parity-browser-use = Utiliser dans le chat
chat-parity-browser-used = Le chat utilise maintenant le modèle de l’extension {model}.
chat-parity-browser-error = Impossible de vérifier l’extension du navigateur : {error}
chat-parity-browser-auto = Automatique (l’extension choisit)
chat-parity-need-browser = L’extension General Bots associée avec un fournisseur activé
chat-parity-go-browser = Va au fournisseur activé dans l’extension du navigateur

# #4302 — deterministic Tasks deadline chat turns.
tasks-chat-no-date = No deadline
tasks-chat-read-only = Read-only: 0 sends, 0 writes, 0 AutoTask executions.
tasks-chat-status-title = Overdue tasks ({count}) — {scope}
tasks-chat-status-empty = No matching tasks.
tasks-chat-open-task = Open task
tasks-chat-has-more = More tasks exist; narrow the scope to see the rest.
tasks-chat-ambiguous-project = More than one project matches ({names}). Which project should I use? No change was made.
tasks-chat-scope-required = Select a task, project or owner before listing deadlines. I will not default to the whole branch. No change was made.
tasks-chat-scope-mine = my tasks
tasks-chat-scope-project = project tasks
tasks-chat-ambiguous-task = Several tasks match that title ({count}). Select or name the task by ID; nothing was changed.
tasks-chat-select-task = Select a task first (or include its task ID). No follow-up policy or transfer was created.
tasks-chat-preview-title = Follow-up preview — no message sent yet
tasks-chat-preview-owner = Affected owner: {owner}
tasks-chat-unassigned = unassigned
tasks-chat-preview-mode = Mode: {mode} (no transfer)
tasks-chat-preview-timezone = Time zone: {timezone}
tasks-chat-preview-grace = Grace period: {minutes} minutes
tasks-chat-preview-escalation = Escalation path: {path}
tasks-chat-preview-no-escalation = owner, then lead review
tasks-chat-preview-stop = Stop date: {stop}
tasks-chat-preview-no-expiry = until paused or cancelled
tasks-chat-preview-stats = Preview writes: {writes}; sends: {sends}
tasks-chat-preview-actions = Reply "aprovar" to approve this preview, "cancelar" to discard it, or "pausar" to pause later. Approval schedules at most one follow-up for this preview.
tasks-chat-redistribute-title = Redistribution preview — nothing transferred
tasks-chat-redistribute-questions = Unresolved conditions: which task/scope, the backup candidate, and whether a transfer is allowed. Default rule: follow up the current owner first; no automatic transfer without explicit approval.
tasks-chat-redistribute-rule = Proposed rule: trigger {trigger}; grace {grace} business day(s); transfer mode {mode}.
tasks-chat-redistribute-result = Proposed owner: {owner}; eligible backups: {count}; requires approval: {approval}; capacity before → after: {before} → {after}; writes: {writes}; transfers: {transfers}
tasks-chat-none = none
tasks-chat-yes = yes
tasks-chat-no = no
tasks-chat-paused = Follow-up paused. Pending sends are suppressed and the pause is visible in Tasks. No transfer was executed.
tasks-chat-no-preview = No follow-up preview is waiting for approval. No change was made.
tasks-chat-already-approved = This preview is already approved with the same request ID; no duplicate follow-up was scheduled.
tasks-chat-approved = Follow-up policy approved (status: {status}, mode: {mode}). Only this one follow-up rule is bound to request {request}. Confirmed by the service; no transfer was executed.
tasks-chat-cancelled-preview = Preview cancelled. No policy was approved, no message was sent and no transfer was made.
tasks-chat-not-handled = I can list overdue/due-soon tasks read-only, preview a follow-up, or preview redistribution. No change was made.
tasks-chat-failed = The task service did not confirm the operation ({detail}). No success is claimed and nothing was changed.
tasks-chat-working = Checking Tasks…

# #3680 work item / narrow / review strings
chat-conversation-search-label = Rechercher des conversations
chat-conversation-search-placeholder = Rechercher des conversations…
chat-conversation-search-loading = Recherche des conversations…
chat-conversation-search-empty = Aucune conversation ne correspond à « {query} »
chat-conversation-search-failed = La recherche de conversations a échoué
chat-conversation-search-open = Ouvrir la conversation : {title}

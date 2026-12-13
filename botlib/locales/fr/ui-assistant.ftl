# Assistant shell — chrome, chat, consent, Drive and Sources (#3293)
#
# French. The shell rewrites `.` to `-` before reading the catalogue
# (modules/01_state.js, A.t), so these ids are the dashed form of the
# `assistant.x` / `settings.x` keys the modules call.

# ─── Sidebar, chat header, composer

assistant-new-chat = Nouvelle conversation
assistant-search = Rechercher…
assistant-drive = Drive
assistant-settings = Paramètres
assistant-placeholder = Comment puis-je vous aider ?
assistant-good-morning = Bonjour
assistant-good-afternoon = Bon après-midi
assistant-good-evening = Bonsoir
assistant-today = Aujourd'hui
assistant-yesterday = Hier
assistant-earlier = Plus tôt
assistant-untitled = Sans titre
assistant-user = Utilisateur
assistant-copy = Copier
assistant-copied = Copié
assistant-wrap = Retour à la ligne
assistant-code-lang = Code
assistant-text-lang = Texte
assistant-nowrap = Pas de retour à la ligne
assistant-rename = Renommer
assistant-delete = Supprimer
assistant-delete-confirm = Supprimer cette conversation ?
assistant-connected = Connecté
assistant-connecting = Connexion…
assistant-disconnected = Déconnecté
assistant-on-this-computer = sur cet ordinateur
assistant-on-your-network = sur votre réseau
assistant-external = externe
assistant-send = Envoyer
assistant-stop = Arrêter la génération
assistant-attach = Joindre un fichier
assistant-sign-out = Se déconnecter
assistant-drive-error = Impossible de charger Drive.
assistant-reasoning = Raisonnement
assistant-thinking = Réflexion…
assistant-thought-for = Réflexion de
assistant-reconnecting = Reconnexion…
assistant-reconnected = Connexion rétablie
assistant-scroll-bottom = Aller à la fin
assistant-sources = Sources
assistant-details = Détails
assistant-tool-unavailable = Outil indisponible dans cette édition
assistant-save-send = Enregistrer et envoyer
assistant-wait-response = Attendez la fin de la réponse
assistant-cancel = Annuler
assistant-confirm-continue = Continuer
assistant-export = Exporter
assistant-export-md = Exporter en Markdown
assistant-export-error = Impossible d'exporter la conversation
assistant-print = Imprimer / PDF

# ─── Errors

assistant-error-generic = Une erreur est survenue. Veuillez réessayer.
assistant-error-model-unreachable = Impossible de joindre le modèle de langage.
assistant-error-model-auth = Les identifiants du modèle ont été refusés.
assistant-error-model-rate-limited = Le modèle limite les requêtes. Patientez un instant.
assistant-error-model-error = Le modèle a renvoyé une erreur.
assistant-error-timeout = La requête a expiré.
assistant-error-context-exceeded = Cette conversation est plus longue que ce que le modèle peut lire d'un coup. Démarrez une nouvelle conversation ou envoyez un fichier plus petit.
assistant-open-model-settings = Ouvrir les paramètres du modèle
assistant-retry = Réessayer
assistant-load-error = Impossible de charger cette conversation.

# ─── Consent and the Virtual Machine permission cards

assistant-consent-title = Demande d'autorisation
assistant-consent-allow = Autoriser une fois
assistant-consent-deny = Refuser
assistant-consent-granted = Autorisé
assistant-consent-denied = Refusé
assistant-consent-failed = Impossible d'enregistrer la décision
assistant-consent-expired = Cette demande a expiré.
assistant-consent-forbidden = Cette décision n'a pas pu être enregistrée ici.
assistant-consent-open-row = Demande en cours
assistant-vm-agent-chat = Assistant
assistant-vm-wants-file-read = { $agent } veut lire un fichier dans la machine virtuelle
assistant-vm-wants-file-write = { $agent } veut modifier un fichier dans la machine virtuelle
assistant-vm-wants-file-delete = { $agent } veut supprimer un fichier dans la machine virtuelle
assistant-vm-wants-browser = { $agent } veut accéder à internet depuis la machine virtuelle
assistant-vm-wants-network = { $agent } veut installer des paquets depuis internet dans la machine virtuelle
assistant-vm-wants-drive-save = { $agent } veut enregistrer des fichiers de la machine virtuelle dans votre Drive
assistant-vm-wants-external-save = { $agent } veut envoyer des fichiers de la machine virtuelle vers un lecteur externe ({ $provider })
assistant-vm-repair = Version corrigée du programme
assistant-vm-background = S'exécute en arrière-plan
assistant-vm-language = Langue :
assistant-vm-packages = Installations depuis internet :
assistant-vm-from = De :
assistant-vm-protected = Cette demande touche aux identifiants de l'agent : elle ne peut être autorisée qu'une seule fois.
assistant-vm-allow-once = Autoriser une fois
assistant-vm-allow-conversation = Autoriser dans cette conversation
assistant-vm-allow-all = Tout autoriser
assistant-vm-deny = Refuser
assistant-vm-allowed-once = Autorisé une fois
assistant-vm-allowed-conversation = Autorisé dans cette conversation
assistant-vm-allowed-all = Autorisation complète dans cette conversation
assistant-vm-chip = Autorisation complète : { $agent }
assistant-vm-revoke = Révoquer
assistant-vm-revoked = Autorisation complète révoquée
assistant-vm-agent-chat-subject = L'assistant
assistant-vm-agent-subject = { $name }
assistant-vm-send-head = Confirmation
assistant-vm-send-confirm = Envoyer maintenant annule la demande d'autorisation en cours. Envoyer quand même ?
assistant-vm-send-go = Envoyer
assistant-vm-send-back = Revenir à la demande
assistant-vm-kicker = Nécessite votre autorisation
assistant-vm-where = Où :
assistant-vm-where-vm = Machine virtuelle
assistant-vm-dest = Destination :
assistant-vm-where-drive = votre Drive
assistant-vm-where-external = lecteur externe ({ $provider })
assistant-vm-all-note = Tout autoriser : chaque action de cet agent dans cette conversation, uniquement dans la machine virtuelle.
assistant-vm-outside-note = Quitte la machine virtuelle : « Tout autoriser » ne couvre pas cette action.
assistant-vm-denied = Refusé par vous : rien n'a été exécuté
assistant-vm-shown-typing = { $title }. Appuyez sur Alt+P pour répondre.
assistant-vm-still-open = La demande d'autorisation est toujours ouverte.
assistant-vm-esc-open = Une demande d'autorisation est ouverte. Choisissez une option ; « Refuser » n'exécute rien.
assistant-vm-waiting-row = En attente de votre autorisation
assistant-vm-all-scope = uniquement dans la machine virtuelle

# ─── Settings chrome

settings-back = Retour à la conversation
settings-model = Modèle
settings-agent-runtime = Mode Agent
settings-current-model = Modèle actuel
settings-bg-opacity = Opacité
settings-bg-scale = Échelle
settings-frost = Couche de givre (flou)
settings-slider-reset = Par défaut
settings-retry = Réessayer
settings-text-small = Petit
settings-text-default = Par défaut
settings-text-large = Grand
settings-text-xlarge = Très grand
settings-preview-windowed = Suite en fenêtres
settings-preview-windowed-title = Suite en fenêtres (aperçu)
settings-preview-windowed-desc = Ouvre le gestionnaire de fenêtres classique de la suite, avec le Chat dans une fenêtre et toutes les applications disponibles. L'assistant reste votre vue par défaut.
settings-preview-windowed-open = Ouvrir la suite en fenêtres
assistant-agent-label = Agent
assistant-agent-on-tip = Agent activé : l'assistant peut exécuter des commandes sur cet ordinateur
assistant-agent-off-tip = Agent désactivé : l'assistant répond uniquement en texte
assistant-agent-unavailable = Le mode Agent n'est pas disponible sur cet ordinateur. Voir ce qui est nécessaire dans Paramètres › Modèle › Agent par abonnement.

# ─── Drive

drive-name = Nom
drive-size = Taille
drive-modified = Modifié
drive-root = Drive
drive-loading = Chargement...
drive-empty-title = Aucun fichier pour l'instant
drive-empty-desc = Importez des fichiers avec le bouton ci-dessus ou déposez-les ici.
drive-empty-search-title = Rien trouvé
drive-empty-search-desc = Aucun fichier dont le nom contient « { $query } ».
drive-empty-inbox-desc = Les fichiers que vous joignez dans une conversation apparaissent ici.
drive-empty-desc-long = Importez des fichiers avec le bouton ci-dessus ou déposez-les ici. Utilisez-les ensuite dans une conversation.
drive-empty-limit = PDF · WORD · EXCEL · IMAGES · JUSQU'À
drive-error-title = Échec du chargement
drive-error-desc = Vérifiez la connexion et réessayez.
drive-uploading = Importation...
drive-upload-done = Importation terminée
drive-replaced = remplacé
drive-upload-failed = échoué
drive-upload-failed-title = Importation non terminée
drive-search-empty = Aucun résultat
drive-folder-prompt = Nom du nouveau dossier :
drive-folder-error = Impossible de créer le dossier
drive-folder-exists = Un élément portant ce nom existe déjà
drive-delete-confirm = Supprimer
drive-rename-exists = Un élément portant ce nom existe déjà
drive-rename-error = Échec du renommage
drive-download-error = Échec du téléchargement
drive-preview-error = Échec de l'aperçu
drive-fetching = Chargement du fichier...
drive-attached = Fichier joint à la conversation
drive-chat-attachments = Pièces jointes du chat
drive-conversation-files = Fichiers de la conversation
drive-storage-unavailable = Le stockage est momentanément indisponible.
drive-version-history = Historique des versions
drive-share-link = Copier le lien de partage
drive-copy-link = Copier le lien
drive-versions-loading = Chargement des versions...
drive-versions-empty = Aucune version antérieure enregistrée. Les versions sont enregistrées automatiquement lorsque vous écrasez un fichier.
drive-versions-restore = Restaurer
drive-versions-restored = Version restaurée
drive-versions-denied = Vous n'avez pas l'autorisation de voir l'historique de ce fichier.
drive-versions-restore-denied = Vous n'avez pas l'autorisation de restaurer cette version.
drive-link-creating = Création du lien...
drive-link-denied = Vous n'avez pas l'autorisation de partager ce fichier.
attach-pdf-no-preview = L'aperçu PDF n'est pas disponible dans ce navigateur.
attach-pasted-text = texte-collé
attach-unavailable = Contenu indisponible
panel-close = Fermer le panneau
suggestion-remove = Retirer la suggestion
key-models-empty = Le fournisseur n'a renvoyé aucun modèle.
key-models-no-match = Aucun modèle de ce nom.

# ─── Sources (MCP servers and Agent Skills)

settings-sources = Sources
settings-sources-heading = Serveurs et compétences
settings-sources-desc = Ce que cet assistant peut appeler dans chaque conversation : des serveurs MCP qui ajoutent des outils et des compétences d'agent qui ajoutent des procédures.
settings-sources-mcp-title = Serveurs MCP
settings-sources-mcp-hint = Serveurs que l'agent peut appeler via le Model Context Protocol ; chacun ajoute des outils et des ressources d'interface.
settings-sources-loading-mcp = Chargement des serveurs MCP…
settings-sources-mcp-empty = Aucun serveur MCP enregistré
settings-sources-mcp-empty-hint = Ajoutez un serveur MCP dans l'application Sources pour donner plus d'outils à l'agent.
settings-sources-mcp-count = %n configurés
settings-sources-active = Actif
settings-sources-inactive = Désactivé
settings-sources-enable = Activer
settings-sources-disable = Désactiver
settings-sources-tool-single = %n outil
settings-sources-tool-count = %n outils
settings-sources-skills-title = Compétences d'agent
settings-sources-skills-hint = Collez un paquet SKILL.md pour enseigner une procédure réutilisable à ce bot.
settings-sources-skills-placeholder = Collez un document SKILL.md
settings-sources-skills-import = Importer la compétence
settings-sources-loading-skills = Chargement des compétences…
settings-sources-skills-empty = Aucune compétence installée
settings-sources-skills-empty-hint = Importez le premier document SKILL.md ci-dessus.
settings-sources-skills-count = %n installées
settings-sources-agent = Depuis l'agent
settings-sources-importing = Importation…
settings-sources-imported = %n importés
settings-sources-import-failed = Échec de l'importation : %n
settings-sources-paste-first = Collez d'abord un document SKILL.md
settings-sources-toggled = %n mis à jour
settings-sources-toggle-failed = Échec de la mise à jour : %n
settings-sources-remove = Retirer
settings-sources-removed = %n retirés
settings-sources-remove-failed = Échec du retrait : %n
settings-sources-remove-confirm = Supprimer la compétence %n ? Cette action est irréversible.
settings-sources-unavailable = Sources indisponibles
settings-sources-unavailable-hint = Le service des sources n'a pas répondu.
settings-sources-load-failed = Impossible de charger : %n

# ─── Machine, patterns and file kinds

assistant-loading = Chargement…
file-kind-archive = Archive
file-kind-data-json = Données (JSON)
file-kind-presentation-pptx = Présentation (PPTX)
file-kind-spreadsheet-ods = Feuille de calcul (ODS)
file-kind-spreadsheet-xlsx = Feuille de calcul (XLSX)
file-kind-text = Texte
file-kind-text-document-odt = Document texte (ODT)
machine-configure = Configurer les agents
machine-disk-used = Disque utilisé
machine-image = Image
machine-no-accounts = Aucun agent par abonnement connecté.
machine-no-activity = Aucune opération dans cette session.
machine-no-snaps = Aucun point de restauration.
machine-snap-count = Points de restauration
machine-snaps-off = Points de restauration indisponibles.
memory-delete = Supprimer
pattern-none = Aucun
quota-no-usage-30-days = Aucune utilisation ces 30 derniers jours.
shell-sidebar = Barre latérale
stay-on-local-model = Rester sur le modèle local
vm-reason-file-not-found = Fichier introuvable dans Drive
vm-reason-too-large = Fichier au-delà de la limite de 100 Mo
vm-verb-drive-save = Enregistrer dans Drive
vm-verb-external-save = Envoyer vers un lecteur externe
vm-verb-file = Fichier

# ─── Login recovery and file naming (carried over from the original file)

login-recovery-save = Enregistrer et se connecter
login-recovery-saving = Enregistrement…
login-recovery-back = Retour à la connexion
download-failed = Échec du téléchargement
no-file-named = Aucun fichier avec « {$q} » dans son nom.

# ─── Shared keys with a shell-specific wording

assistant-shell-conversations = Conversations
assistant-shell-machine = Machine virtuelle
assistant-shell-close = Fermer
assistant-drive-close = Fermer
assistant-drive-folders = Dossiers

# Composer (#3293)
assistant-engine = Moteur
assistant-enter-sends = Entrée envoie · Maj+Entrée ajoute une ligne
assistant-use-drive-file = Utiliser un fichier Drive

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-auth-retry = Reconnexion à votre espace de travail. Nouvelle tentative automatique — vérifiez la connexion.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-title = Assistant

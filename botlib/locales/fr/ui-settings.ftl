# =============================================================================
# General Bots — fr — Settings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Settings
# -----------------------------------------------------------------------------
settings-title = Paramètres
settings-general = Général
settings-account = Compte
settings-notifications = Notifications
settings-privacy = Confidentialité
settings-security = Paramètres de sécurité

# -----------------------------------------------------------------------------
# Settings navigation of the assistant shell (#3293)
# -----------------------------------------------------------------------------
settings-persona = Persona
settings-back-to-chat = Retour à la conversation
settings-sign-out = Se déconnecter
settings-language = Langue
settings-theme = Thème
settings-theme-light = Lumière
settings-theme-dark = Sombre
settings-theme-system = Système
settings-save = Enregistrer les modifications
settings-saved = Paramètres enregistrés avec succès
settings-create-api-key = Créer une clé API
settings-api-key-name = Nom de la clé
settings-api-key-scopes = Portées (séparées par des virgules)
settings-api-key-scopes-hint = Laissez vide pour la portée « utilisateur » par défaut.
settings-api-key-expiry = Expire dans (jours)
settings-api-key-expiry-hint = Laissez vide sans expiration.
settings-add-webhook = Ajouter un webhook
settings-webhook-url = URL du webhook
settings-webhook-events = Événements (séparés par des virgules)
settings-webhook-events-hint = Laissez vide pour recevoir tous les événements.
settings-timezone = Fuseau horaire
settings-date-format = Format des dates
settings-time-format = Format de l'heure

# -----------------------------------------------------------------------------
# Settings - Language & Localization
# -----------------------------------------------------------------------------
settings-language-desc = Choisissez votre langue préférée
settings-display-language = Langue d'affichage
settings-language-affects = Affecte tout le texte de l'application
settings-date-format-desc = Comment les dates sont affichées
settings-time-format-desc = Horloge 12 heures ou 24 heures
settings-language-changed = La langue a changé avec succès
settings-reload-required = Rechargement de la page requis pour appliquer les modifications

# Settings - Profile
settings-profile-desc = Gérer vos informations personnelles et vos préférences
settings-profile-photo = Photo de profil
settings-profile-photo-desc = Votre photo de profil est visible par les autres utilisateurs
settings-upload-photo = Télécharger une photo
settings-remove-photo = Supprimer
settings-basic-info = Informations de base
settings-display-name = Nom d'affichage
settings-username = Nom d'utilisateur
settings-email-address = Adresse e-mail
settings-bio = Biographie
settings-bio-placeholder = Parlez-nous de vous...
settings-contact-info = Coordonnées
settings-phone-number = Numéro de téléphone
settings-location = Emplacement
settings-website = Site Web

# Settings - Security
settings-security-desc = Protégez votre compte avec une sécurité renforcée
settings-change-password = Changer le mot de passe
settings-change-password-desc = Mettez régulièrement à jour votre mot de passe pour une meilleure sécurité
settings-current-password = Mot de passe actuel
settings-new-password = Nouveau mot de passe
settings-confirm-password = Confirmer le nouveau mot de passe
settings-update-password = Mettre à jour le mot de passe
settings-2fa = Authentification à deux facteurs
settings-2fa-desc = Ajoutez une couche de sécurité supplémentaire à votre compte
settings-authenticator-app = Application d'authentification
settings-authenticator-desc = Utilisez une application d'authentification pour les codes 2FA
settings-enable-2fa = Activer 2FA
settings-disable-2fa = Désactiver 2FA
settings-active-sessions = Séances actives
settings-active-sessions-desc = Gérez vos sessions de connexion actives
settings-this-device = Cet appareil
settings-terminate-session = Terminer
settings-terminate-all = Terminer toutes les autres sessions

# Settings - Appearance
settings-appearance = Apparence
settings-appearance-desc = Personnalisez l'apparence de l'application
settings-theme-selection = Thème
settings-theme-selection-desc = Choisissez votre thème de couleur préféré
settings-theme-blue = Bleu
settings-theme-purple = Violet
settings-theme-green = Vert
settings-theme-orange = Orange
settings-layout-preferences = Préférences de mise en page
settings-compact-mode = Mode compact
settings-compact-mode-desc = Réduisez l’espace pour plus de contenu
settings-show-sidebar = Afficher la barre latérale
settings-show-sidebar-desc = Toujours afficher la barre latérale de navigation
settings-animations = Animations
settings-animations-desc = Activer les animations et les transitions de l'interface utilisateur

# Settings - Notifications
settings-notifications-title = Notifications
settings-notifications-desc = Contrôlez la façon dont vous recevez des notifications
settings-email-notifications = Notifications par courrier électronique
settings-direct-messages = Messages directs
settings-direct-messages-desc = Recevoir un e-mail pour les nouveaux messages directs
settings-mentions = Mentionné
settings-mentions-desc = Recevez un e-mail lorsque quelqu'un vous mentionne
settings-weekly-digest = Résumé hebdomadaire
settings-weekly-digest-desc = Obtenez un résumé hebdomadaire de l'activité
settings-marketing = Commercialisation
settings-marketing-desc = Recevez des actualités et des mises à jour de produits
settings-push-notifications = Notifications poussées
settings-enable-push = Activer les notifications push
settings-enable-push-desc = Recevoir les notifications push du navigateur
settings-notification-sound = Son
settings-notification-sound-desc = Jouer du son pour les notifications
settings-in-app-notifications = Notifications dans l'application

# Settings - Storage
settings-storage = Stockage
settings-storage-desc = Gérez votre utilisation du stockage
settings-storage-usage = Utilisation du stockage
settings-storage-used = { $used } sur { $total } utilisés
settings-storage-upgrade = Mettre à niveau le stockage

# Settings - Privacy
settings-privacy-title = Confidentialité
settings-privacy-desc = Contrôlez vos paramètres de confidentialité
settings-data-collection = Collecte de données
settings-analytics = Analyse
settings-analytics-desc = Aidez-nous à nous améliorer en envoyant des données d'utilisation anonymes
settings-crash-reports = Rapports d'erreur
settings-crash-reports-desc = Envoyer automatiquement des rapports d'erreur
settings-download-data = Téléchargez vos données
settings-download-data-desc = Obtenez une copie de toutes vos données
settings-delete-account = Supprimer le compte
settings-delete-account-desc = Supprimez définitivement votre compte et toutes vos données
settings-delete-account-warning = Cette action ne peut pas être annulée

# Settings - Billing
settings-billing = Facturation
settings-billing-desc = Gérez votre abonnement et vos moyens de paiement
settings-current-plan = Forfait actuel
settings-free-plan = Forfait gratuit
settings-pro-plan = Forfait Pro
settings-enterprise-plan = Forfait Entreprise
settings-upgrade-plan = Plan de mise à niveau
settings-payment-methods = Méthodes de paiement
settings-add-payment = Ajouter un mode de paiement
settings-billing-history = Historique de facturation

# -----------------------------------------------------------------------------
# OAuth Account Linking (Settings)
# -----------------------------------------------------------------------------
oauth-connected-accounts = Comptes connectés
oauth-connect = Se connecter
oauth-unlink = Dissocier
oauth-not-connected = Non connecté
oauth-linked = Lié
oauth-no-accounts = Aucun compte associé pour l'instant.
oauth-loading = Chargement des comptes liés…

## Payment cards (Stripe SetupIntent)
cards-title = Paiement et cartes
cards-saved = Cartes enregistrées
cards-hint = Les cartes sont stockées en toute sécurité par notre fournisseur de paiement. Les numéros de carte n'atteignent jamais nos serveurs.
cards-add = Ajouter une carte
cards-add-first = Ajoutez votre première carte
cards-none = Aucune carte enregistrée pour l'instant
cards-empty-hint = Ajoutez une carte pour activer la facturation automatique et des paiements plus rapides. Vous serez redirigé vers notre fournisseur de paiement sécurisé pour saisir les détails de votre carte.
cards-default = Par défaut
cards-set-default = Définir par défaut
cards-default-btn = Carte par défaut
cards-remove = Supprimer
cards-remove-confirm = Supprimer cette carte ?
cards-expires = Expire
cards-load-error = Impossible de charger les cartes enregistrées.
cards-add-error = Impossible d'ajouter une carte
cards-default-error = Impossible de mettre à jour la valeur par défaut
cards-remove-error = Impossible de retirer la carte
cards-default-updated = Carte par défaut mise à jour
cards-removed = Carte supprimée

# Settings → Model (#2568)
mdl-title = Modèle
mdl-subtitle = Où l'assistant réfléchit. Choisissez un modèle exécuté sur cet ordinateur, l'endpoint de votre fournisseur, le modèle hébergé gratuit, ou votre agent par abonnement.
mdl-current = Modèle actuel
mdl-where = Où l'assistant réfléchit
mdl-local = Sur cet ordinateur
mdl-own = Le serveur de votre organisation ou votre clé
mdl-free = Modèle hébergé gratuit
mdl-active = Utilisé
mdl-endpoint = URL de l'endpoint
mdl-model = Modèle
mdl-key = Clé d'API
mdl-key-stored = clé enregistrée
mdl-test = Tester
mdl-save = Enregistrer
mdl-test-ok = Accessible, latence %ms ms
mdl-test-fail = Échec : %e
mdl-testing = Test en cours…
mdl-saving = Enregistrement…
mdl-saved = Enregistré. Prend effet au prochain message.
mdl-swapped = Prêt. Le nouveau modèle est actif.
mdl-restart = Enregistré. Redémarrez l'application pour utiliser le nouveau modèle.
mdl-admin-only = Seul l'administrateur peut modifier le modèle.
mdl-loading = Chargement…
mdl-local-active = Modèle local actif : %m
mdl-local-hint = Choisissez un modèle dans la page On-device AI pour l'utiliser ici.
mdl-local-open = Ouvrir On-device AI
mdl-free-note = Tout ce que vous écrivez et joignez est envoyé à %h.
mdl-inconsistent = La configuration du modèle est incohérente.
mdl-restore-free = Rétablir le modèle gratuit
mdl-confirm-external = Ce que vous écrivez et joignez sera envoyé à %h, hors de cet ordinateur. Continuer ?
mdl-scope-machine = Sur cet ordinateur
mdl-scope-network = Le serveur de votre organisation (%h)
mdl-scope-external = Un hôte externe (%h)
mdl-unavailable = Ce serveur n'expose pas l'API des modèles.
mdl-acp = Agent par abonnement
mdl-acp-hint = L'agent fonctionne à part du reste du système, dans une machine virtuelle isolée sur cet ordinateur. Votre abonnement répond par lui, et vous le choisissez dans le menu du moteur du chat.
mdl-acp-none = Aucun compte par abonnement n'est encore connecté.
mdl-acp-connect = Connecter un compte
mdl-acp-use = Utiliser dans le chat
mdl-acp-used = Le chat utilise maintenant %a.

mdl-acp-scope = Utilisé dans le chat, dans l'espace isolé de cet ordinateur.
mdl-acp-retry = Réessayer
mdl-acp-store-fail = Ce navigateur n'autorise pas la page à enregistrer le moteur du chat.
mdl-local-failed = Le modèle local %m n'a pas démarré. %e
mdl-fail-too-old = Le moteur d'inférence est plus ancien que ce modèle. Mettez à jour le moteur local sur la page On-device AI et réessayez.
mdl-fail-memory = La mémoire libre est insuffisante pour ce modèle. Choisissez-en un plus petit sur la page On-device AI.
mdl-fail-integrity = Les fichiers du moteur ont changé depuis l'installation. Réinstallez le moteur local sur la page On-device AI.
mdl-fail-generic = Le modèle n'a pas pu démarrer.
mdl-local-retry = Réessayer en local
mdl-local-retrying = Redémarrage du modèle local…
mdl-local-retry-ok = Le modèle local fonctionne à nouveau.
mdl-local-use-free = Utiliser le modèle gratuit
# Settings → Model: sampling, response cache and the engine values (#3236)
mdl-cache-title = Cache des réponses
mdl-cache-subtitle = Réutilisez une réponse pour la même question au lieu de la payer deux fois.
mdl-cache-enabled = Mettre les réponses en cache
mdl-cache-semantic = Reconnaître les questions similaires, pas seulement le texte identique
mdl-cache-semantic-note = Nécessite le moteur d'embeddings installé sur cet ordinateur.
mdl-cache-threshold = Seuil de similarité
mdl-cache-threshold-hint = Une question au moins aussi proche d'une question en cache réutilise sa réponse. Valeur par défaut : %v.
mdl-cache-ttl = Conserver une réponse pendant (secondes)
mdl-cache-save = Enregistrer le cache
mdl-cache-saved = Cache enregistré. S'applique dès le prochain message.
mdl-cache-invalid-threshold = Le seuil doit être supérieur à 0 et au plus 1.
mdl-cache-invalid-ttl = La durée doit être comprise entre %min et %max secondes.
mdl-temp-title = Génération
mdl-temp-label = Température
mdl-temp-hint = 0 garde les réponses proches de la source, 2 les fait varier davantage (valeur par défaut %v). La requête de chat envoie encore la valeur par défaut du fournisseur tant que le pipeline ne lit pas cette valeur.
mdl-temp-invalid = La température doit être comprise entre 0 et 2.
mdl-temp-save = Enregistrer la génération
mdl-temp-saved = Génération enregistrée.
mdl-derived-title = Avancé : valeurs fixées par le moteur
mdl-derived-subtitle = Elles viennent du moteur installé et de cet ordinateur, pas d'un réglage. Elles aident à diagnostiquer le modèle local et ne peuvent pas être modifiées ici.
mdl-derived-source-engine = moteur installé
mdl-derived-source-host = cet ordinateur
mdl-derived-source-model = le fichier du modèle
mdl-derived-source-limits = limites d'exécution
mdl-derived-source-stack = installation
mdl-tuning-loading = Chargement…
mdl-tuning-unavailable = Ce serveur n'expose pas l'API des réglages du modèle.
# Settings → Model — provider picker and per-key models (#2568)
mdl-prov-intro = Choisissez le fournisseur. L'adresse se remplit automatiquement ; il vous suffit de choisir le modèle et de coller la clé.
mdl-prov-search = Rechercher un fournisseur
mdl-prov-connect = Connecter
mdl-prov-none = Aucun fournisseur portant ce nom.
mdl-prov-org-title = Serveur de votre organisation
mdl-prov-org-desc = Tout serveur compatible avec l'API OpenAI (vLLM, Ollama, LM Studio, Azure…)
mdl-prov-add = Ajouter
mdl-prov-back = Tous les fournisseurs
mdl-prov-address = Adresse
mdl-prov-auto = automatique
mdl-prov-url-ph = https://server.example/v1/chat/completions
mdl-prov-model-list = Liste des modèles
mdl-prov-other = Autre modèle…
mdl-prov-other-ph = Nom exact du modèle
mdl-prov-get-key = Où l'obtenir
mdl-prov-key-ph = Collez la clé ici
mdl-prov-key-opt = Laissez vide si le serveur ne demande pas de clé.
mdl-prov-key-again = Une clé est enregistrée. Collez à nouveau la clé pour enregistrer.
mdl-prov-sent = Ce que vous écrivez et joignez est envoyé à %h, hors de cet ordinateur.
mdl-prov-said = Le fournisseur a dit :
mdl-prov-test = Tester la connexion
mdl-prov-use = Utiliser ce fournisseur
mdl-prov-url-needed = Indiquez l'adresse du serveur.
mdl-prov-model-needed = Choisissez le modèle.
mdl-prov-key-needed = Collez la clé d'API.
mdl-err-key-refused = la clé a été refusée
mdl-err-provider-refused = le fournisseur a refusé la requête : vérifiez la clé et le modèle
mdl-err-not-found = modèle ou adresse introuvable
mdl-err-limit = limite d'utilisation atteinte
mdl-err-no-answer = le serveur n'a pas répondu
mdl-err-timeout = le serveur a mis trop de temps
mdl-prov-desc-openai = Modèles GPT
mdl-prov-desc-xai = Modèles Grok
mdl-prov-desc-kimi = Modèles Kimi
mdl-prov-desc-zhipu = Modèles GLM
mdl-prov-desc-hunyuan = Modèles Hunyuan
mdl-prov-desc-minimax = Modèles MiniMax
mdl-prov-desc-anthropic = Claude Opus, Sonnet et Haiku
mdl-prov-desc-gemini = Gemini via Google AI Studio
mdl-prov-desc-meta = Llama via l'API Meta
mdl-prov-desc-mistral = Mistral Large et Small (Europe)
mdl-prov-desc-deepseek = DeepSeek Chat et Reasoner
mdl-prov-desc-qwen = Qwen via Model Studio
mdl-prov-desc-openrouter = Des centaines de modèles avec une seule clé
mdl-prov-desc-groq = Modèles ouverts aux réponses très rapides
mdl-km-title = Modèles pour cette clé
mdl-km-fetch = Récupérer les modèles
mdl-km-hint = Récupérez les modèles que cette clé débloque et activez ceux qui doivent apparaître dans le menu du chat.
mdl-km-unavailable = Ce serveur ne propose pas la découverte de modèles.
mdl-km-no-match = Aucun modèle portant ce nom.
mdl-km-filter = Filtrer les modèles
mdl-km-count = %n sur %t activés
mdl-km-save = Enregistrer les modèles
mdl-km-fetch-fail = Impossible de récupérer les modèles (%e).
mdl-km-empty = Le fournisseur n'a renvoyé aucun modèle.
mdl-km-fetching = Récupération des modèles…
mdl-km-saving = Enregistrement…
mdl-km-saved = Modèles enregistrés. Les modèles activés apparaissent dans le menu du chat.
mdl-km-save-fail = Impossible d'enregistrer (%e).
mdl-km-stored = Si le champ de clé est vide, la recherche utilise la clé enregistrée.

# Settings → Instructions, Shortcuts, Text size (#2568)
instr-title = Instructions personnalisées
instr-subtitle = Décrivez-vous et indiquez comment l'assistant doit répondre.
instr-enabled = Activer les instructions personnalisées
instr-enabled-desc = Désactivé, l'assistant répond sans ces instructions.
instr-about = Que doit savoir l'assistant à votre sujet ?
instr-about-placeholder = Rôle, langue, contexte, préférences…
instr-response = Comment l'assistant doit-il répondre ?
instr-response-placeholder = Ton, niveau de détail, format…
instr-save = Enregistrer
instr-saving = Enregistrement…
instr-saved = Enregistré.
instr-save-failed = Impossible d'enregistrer : %e
instr-loading = Chargement…
instr-load-failed = Impossible de charger : %e
instr-unavailable = Ce serveur n'expose pas les instructions personnalisées.

# Settings → Persona identity + memory master switch (#3261)
# Same payload as the assistant shell: name, icon, photo, about, response, enabled.
persona-title = Identité de l'assistant
persona-subtitle = Le nom et le visage que l'assistant affiche dans l'en-tête de chaque nouvelle conversation.
persona-name = Nom de l'assistant
persona-name-placeholder = Ex. : Assistant du service
persona-icon-label = Icône ou photo
persona-icon-robot = Robot
persona-icon-spark = Étincelle
persona-icon-building = Bâtiment public
persona-icon-book = Livre
persona-icon-shield = Bouclier
persona-icon-feather = Plume
persona-icon-leaf = Feuille
persona-icon-compass = Boussole
persona-photo-hint = Une image PNG, JPEG ou WebP jusqu'à 10 Mo. La photo est recadrée en carré et enregistrée dans votre profil.
persona-photo-upload = Envoyer une photo
persona-photo-change = Changer la photo
persona-photo-invalid = Choisissez une image PNG, JPEG ou WebP jusqu'à 10 Mo.
persona-styles = Partir d'un style
persona-style-professional = Professionnel
persona-style-friendly = Chaleureux
persona-style-direct = Direct
persona-style-teaching = Pédagogique
persona-style-technical = Technique
persona-style-professional-text = Répondez dans un français formel et objectif, avec des puces lorsqu'elles aident. Citez la source lorsque vous utilisez un document.
persona-style-friendly-text = Soyez chaleureux et accessible, avec un ton conversationnel et positif, sans perdre en utilité.
persona-style-direct-text = Allez droit au but. Réponses courtes, sans détours, sans répéter la question.
persona-style-teaching-text = Expliquez pas à pas, avec des exemples simples, comme pour quelqu'un qui découvre le sujet.
persona-style-technical-text = Employez les termes techniques avec précision et montrez le raisonnement lorsque la réponse dépend d'un calcul ou d'une règle.
memory-master-title = Utiliser la mémoire
memory-master-desc = Désactivée, l'assistant ne lit ni n'enregistre de souvenirs.
memory-master-off-note = La mémoire est désactivée : les nouvelles conversations démarrent sans faits mémorisés et rien de nouveau n'est enregistré. Rien n'a été supprimé — les faits ci-dessous restent enregistrés et reviennent dès que vous réactivez la mémoire.
memory-master-saving = Enregistrement…
memory-master-saved-on = La mémoire est activée : l'assistant lit et enregistre de nouveau les souvenirs.
memory-master-saved-off = La mémoire est désactivée : rien n'est lu ni enregistré, les faits enregistrés sont conservés.
memory-master-failed = Impossible de modifier le réglage de mémoire. Réessayez.
memory-syncing = Synchronisation…
memory-synced = Synchronisé
memory-sync-signed-out = Non connecté
memory-empty = Rien de mémorisé pour l'instant. L'assistant ajoute des faits au fil de la conversation ; recherchez ou filtrez ci-dessus.
memory-edit = Modifier
memory-forget = Oublier
memory-edit-value-aria = Modifier la valeur du souvenir
memory-scope-aria = Portée du souvenir
memory-clear-confirm = Oublier tous les faits mémorisés, sur le serveur et dans ce navigateur ?
sc-subtitle = Appuyez sur Shift + ? n'importe où dans la suite pour ouvrir cette liste.
sc-group-general = Général
sc-group-drive = Drive
sc-note = Les raccourcis sont ignorés pendant la saisie dans un champ, pour ne jamais interrompre un message ou un formulaire.
ts-title = Taille du texte
ts-desc = Choisissez la taille du texte dans toute la suite
ts-small = Petit
ts-default = Par défaut
ts-large = Grand
ts-xlarge = Très grand
# Settings → Appearance: chat background pattern
chatbg-title = Fond du chat
chatbg-desc = Choisissez le motif derrière vos conversations
chatbg-none = Aucun
chatbg-image = Papier
chatbg-dots = Points
chatbg-microdots = Micro-points
chatbg-grid = Grille
chatbg-blueprint = Plan
chatbg-weave = Tissage
chatbg-mosaic = Mosaïque

# semantic i18n key (#2542)
settings-network-participation-desc = Contrôlez si cette installation participe au réseau pair à pair

# semantic i18n key (#2542)
settings-p2p-network = Réseau P2P

# semantic i18n key (#2542)
settings-network-mode-label = Mode réseau

# semantic i18n key (#2542)
settings-network-mode-p2p = P2P (recommandé)
settings-network-p2p-description = Le mode hors ligne maintient chaque connexion sur <code>127.0.0.1</code> et les liens partagés ne fonctionnent que sur votre réseau local.<br />Le P2P active de futures fonctionnalités telles que le relais gratuit des liens partagés et la découverte de pairs. Aucune donnée ne quitte cette machine tant que vous ne partagez pas explicitement quelque chose.
settings-network-p2p-restart-hint = Cette préférence est enregistrée localement et prend effet après le redémarrage de l'application. Le point de terminaison du relais est fixe (<code id="network-relay-host">peer.generalbots.org</code>) ; la résolution des pairs et du site d'accueil l'utilise toujours, aucune configuration manuelle n'est donc nécessaire.

# semantic i18n key (#2542)
settings-role-viewer = Lecteur

# semantic i18n key (#2542)
settings-register-dns-hostname = Enregistrer le nom d'hôte DNS

# semantic i18n key (#2542)
settings-dns-aaaa-ipv6 = AAAA (IPv6)

# semantic i18n key (#2542)
settings-dns-cname = CNAME

# semantic i18n key (#2542)
settings-create-token = Créer un jeton

# semantic i18n key (#2542)
settings-system-preview-desc = Mode aperçu et informations de version pour ce déploiement

# semantic i18n key (#2542)
settings-system-preview-surface-desc = Contrôle la quantité d'interface révélée, pas ce qui est installé.

# semantic i18n key (#2542)
settings-system-preview-toggle-desc = Révèle les applications en aperçu et l'arborescence complète des paramètres. Désactivé conserve uniquement les paramètres essentiels de cette édition.

# semantic i18n key (#2542)
settings-component-versions = Versions des composants

# semantic i18n key (#2542)
settings-component-versions-desc = Versions de BotServer, BotUI et des services pour cette installation

# semantic i18n key (#2542)
settings-open-versions = Ouvrir les versions

# semantic i18n key (#2542)
settings-on-device-ai = IA sur l'appareil

# semantic i18n key (#2542)
settings-operating-system = Système d'exploitation

# semantic i18n key (#2542)
settings-ledger = Grand livre

# semantic i18n key (#2542)
settings-updates = Mises à jour

# semantic i18n key (#2542)
settings-this-workspace = Cet espace de travail

# semantic i18n key (#2542)
settings-loading-identity = Chargement de l'identité…

# semantic i18n key (#2542)
settings-plan-placeholder = Forfait : —

# semantic i18n key (#2542)
settings-preview-placeholder = Aperçu : —

# semantic i18n key (#2542)
settings-oda-subtitle = Des modèles qui s'exécutent sur cet ordinateur. Téléchargez un modèle adapté au matériel et activez-le : le moteur local le charge aussitôt. Aucune clé d'API n'est utilisée ici.

# semantic i18n key (#2542)
settings-oda-detecting-hardware = Détection du matériel…

# semantic i18n key (#2542)
settings-oda-recommended-for-machine = Recommandé pour cette machine

# semantic i18n key (#2542)
settings-oda-activate = Activer

# semantic i18n key (#2542)
settings-oda-models = Modèles

# semantic i18n key (#2542)
settings-oda-model = Modèle

# semantic i18n key (#2542)
settings-oda-params = Paramètres

# semantic i18n key (#2542)
settings-oda-quant = Quant.

# semantic i18n key (#2542)
settings-oda-min-vram = VRAM min.

# semantic i18n key (#2542)
settings-oda-loading-models = Chargement des modèles…

# semantic i18n key (#2542)
settings-date-format-mm-dd-yyyy-us = MM/JJ/AAAA (États-Unis)

# semantic i18n key (#2542)
settings-date-format-dd-mm-yyyy-eu-br = JJ/MM/AAAA (UE/BR)

# semantic i18n key (#2542)
settings-date-format-yyyy-mm-dd-iso = AAAA-MM-JJ (ISO)

# semantic i18n key (#2542)
settings-timezone-america-new-york = New York (GMT-5)

# semantic i18n key (#2542)
settings-timezone-america-los-angeles = Los Angeles (GMT-8)

# semantic i18n key (#2542)
settings-timezone-europe-london = Londres (GMT+0)

# semantic i18n key (#2542)
settings-timezone-europe-paris = Paris (GMT+1)

# semantic i18n key (#2542)
settings-timezone-asia-tokyo = Tokyo (GMT+9)

# semantic i18n key (#2542)
settings-desktop-wallpaper = Fond d'écran du bureau

# semantic i18n key (#2542)
settings-desktop-wallpaper-desc = Choisissez l'arrière-plan affiché sur votre bureau

# semantic i18n key (#2542)
settings-organizations-bots = Organisations et bots

# semantic i18n key (#2542)
settings-organizations-bots-desc = Gérez vos organisations et la hiérarchie des bots

# semantic i18n key (#2542)
settings-current-organization = Organisation actuelle

# semantic i18n key (#2542)
settings-current-organization-desc = Sélectionnez l'organisation que vous souhaitez gérer

# semantic i18n key (#2542)
settings-loading-organizations = Chargement des organisations...

# semantic i18n key (#2542)
settings-bot-tree = Arborescence des bots

# semantic i18n key (#2542)
settings-bot-tree-desc = Bots appartenant à l'organisation sélectionnée

# semantic i18n key (#2542)
settings-loading-bots = Chargement des bots...

# semantic i18n key (#2542)
settings-storage-sync-desc = Gérez vos paramètres de stockage et de synchronisation

# semantic i18n key (#2542)
settings-knowledge = Connaissances

# semantic i18n key (#2542)
settings-drive-files-as-context = Utiliser tous les fichiers Drive comme contexte de connaissances

# semantic i18n key (#2542)
settings-drive-files-as-context-desc = Lorsqu'elle est activée (par défaut), les noms de vos fichiers Drive récents sont envoyés à chaque tour de discussion afin que l'assistant puisse les utiliser comme contexte. Désactivez-la pour exclure Drive du prompt.

# semantic i18n key (#2542)
settings-loading-storage-information = Chargement des informations de stockage...

# semantic i18n key (#2542)
settings-connected-cloud-storage = Stockage cloud connecté

# semantic i18n key (#2542)
settings-loading-storage-connections = Chargement des connexions de stockage...

# semantic i18n key (#2542)
settings-os-subtitle = Paramètres et outils hôte de bas niveau pour cette installation du shell

# semantic i18n key (#2542)
settings-os-host-identity-desc = Identité de l'hôte, noyau et fuseau horaire

# semantic i18n key (#2542)
settings-os-kernel = Noyau

# semantic i18n key (#2542)
settings-os-architecture = Architecture

# semantic i18n key (#2542)
settings-os-host-readonly-hint = Le nom d'hôte et le fuseau horaire sont en lecture seule à cette étape. Utilisez l'application Terminal ou les outils hôte de l'image kiosque pour les modifier.

# semantic i18n key (#2542)
settings-os-services-desc = Démarrer, arrêter et redémarrer les services hôte

# semantic i18n key (#2542)
settings-os-load-services-hint = Ouvrez le panneau pour charger les services.

# semantic i18n key (#2542)
settings-os-disk-usage-desc = Utilisation du disque des systèmes de fichiers montés

# semantic i18n key (#2542)
settings-os-load-storage-hint = Ouvrez le panneau pour charger le stockage.

# semantic i18n key (#2542)
settings-os-log-files = Fichiers journaux

# semantic i18n key (#2542)
settings-os-log-files-desc = Fichiers écrits par cette installation, avec emplacement et taille

# semantic i18n key (#2542)
settings-os-load-log-files-hint = Ouvrez le panneau pour charger les fichiers journaux.

# semantic i18n key (#2542)
settings-os-tail-log-desc = Afficher les 200 dernières lignes d'un journal de service

# semantic i18n key (#2542)
settings-os-reload = Recharger

# semantic i18n key (#2542)
settings-os-restart-service-title = Redémarrer le service

# semantic i18n key (#2542)
settings-os-the-service = le service

# semantic i18n key (#2542)
settings-os-service-name = Nom du service

# semantic i18n key (#2542)
settings-os-restart-action = Redémarrer

# semantic i18n key (#2542)
settings-os-restart-confirm-message = Redémarrer <strong id="os-restart-service-name" data-i18n="settings-os-the-service">le service</strong> ? Saisissez le nom du service pour confirmer ; le redémarrage sera consigné dans le journal d'audit.

# semantic i18n key (#2542)
settings-profile-directory-managed = Géré par l'annuaire Zitadel

# semantic i18n key (#2542)
settings-profile-open-directory-profile = Ouvrir le profil de l'annuaire

# semantic i18n key (#2542)
settings-profile-public-title = Profil public

# semantic i18n key (#2542)
settings-profile-public-desc = Comment vous apparaissez sur votre page d'accueil General Bots

# semantic i18n key (#2542)
settings-profile-public-display-name = Nom d'affichage public

# semantic i18n key (#2542)
settings-profile-public-url-label = L'URL de votre profil sera

# semantic i18n key (#2542)
settings-profile-coming-soon = Bientôt disponible

# semantic i18n key (#2542)
settings-profile-public-bio = Biographie publique

# semantic i18n key (#2542)
settings-profile-public-url-placeholder = votre-nom.generalbots.org

# semantic i18n key (#2542)
settings-profile-language-region = Langue et région

# semantic i18n key (#2542)
settings-profile-public-url-hint-html = La page sera disponible à l'adresse <strong><span id="public-profile-url-hint" data-i18n="settings-profile-public-url-placeholder">votre-nom.generalbots.org</span></strong> lorsque le relais du site d'accueil General Bots sera livré (#1867).

# semantic i18n key (#2542)
settings-security-directory-note = L'identité, les sessions et la 2FA résident dans l'annuaire Zitadel

# semantic i18n key (#2542)
settings-security-open-directory-security = Ouvrir la sécurité de l'annuaire

# semantic i18n key (#2542)
settings-security-connected-devices = Appareils connectés

# semantic i18n key (#2542)
settings-security-connected-devices-desc = Appareils ayant accédé à votre compte

# semantic i18n key (#2542)
settings-security-local-data = Données locales

# semantic i18n key (#2542)
settings-security-local-data-desc = Cette installation conserve tout sur cet appareil.

# semantic i18n key (#2542)
settings-security-export-local-data = Exporter les données locales

# semantic i18n key (#2542)
settings-security-export-local-data-desc = Télécharger les données stockées sur cet appareil

# semantic i18n key (#2542)
settings-security-clear-local-cache = Vider le cache local

# semantic i18n key (#2542)
settings-security-clear-local-cache-desc = Supprime les paramètres et brouillons mis en cache dans ce profil de navigateur

# semantic i18n key (#2542)
settings-security-clear-cache-action = Vider le cache

# semantic i18n key (#2542)
settings-shared-links-subtitle = Choisissez comment un lien public de fichier parvient à la personne à qui vous l'envoyez

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-title = Seule cette machine est accessible pour le moment.

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-body-html = Un lien de bouclage copié (<code>127.0.0.1</code>) s'ouvre sur l'ordinateur du destinataire, pas sur le vôtre. Utilisez une adresse de réseau local, définissez un domaine ou attendez l'adresse General Bots gratuite avant de partager un lien en dehors de cette machine.

# semantic i18n key (#2542)
settings-shared-links-lan-title = Ce réseau

# semantic i18n key (#2542)
settings-shared-links-lan-desc = Toute personne sur votre réseau Wi-Fi ou filaire

# semantic i18n key (#2542)
settings-shared-links-on-this-computer = Sur cet ordinateur

# semantic i18n key (#2542)
settings-shared-links-on-this-network = Sur ce réseau

# semantic i18n key (#2542)
settings-shared-links-lan-detail = Fonctionne pour toute personne sur le même réseau. Rien ne quitte cette machine.

# semantic i18n key (#2542)
settings-shared-links-lan-config-title = Configuration

# semantic i18n key (#2542)
settings-shared-links-lan-config-body-html = Ce niveau est activé par défaut : le serveur local écoute sur toutes les interfaces. Ouvrez l'adresse réseau depuis un autre appareil du même réseau. Si le trafic entre appareils est bloqué, autorisez le port TCP entrant <code id="shared-links-port">8080</code> sur cet ordinateur.

# semantic i18n key (#2542)
settings-shared-links-lan-config-local-html = Si le nom <code>.local</code> ne se résout pas, utilisez plutôt l'adresse IPv4 de cet ordinateur (par exemple <code>http://192.168.1.20:8080</code>).

# semantic i18n key (#2542)
settings-shared-links-domain-title = Mon propre domaine

# semantic i18n key (#2542)
settings-shared-links-domain-desc = Un nom que vous contrôlez, accessible depuis Internet

# semantic i18n key (#2542)
settings-shared-links-public-link = Lien public

# semantic i18n key (#2542)
settings-shared-links-domain-not-configured = Non configuré — les nouveaux liens utilisent l'adresse locale ci-dessus.

# semantic i18n key (#2542)
settings-shared-links-domain-config-title = Comment configurer

# semantic i18n key (#2542)
settings-shared-links-domain-config-dns-html = Faites pointer un enregistrement DNS (par exemple <code>files.example.com</code>) vers l'adresse publique de cet ordinateur.

# semantic i18n key (#2542)
settings-shared-links-domain-config-url-html = Définissez l'URL de base publique de cette installation : <pre><code>PUBLIC_BASE_URL=https://files.example.com</code></pre> ou, dans le fichier produit : <pre><code>public_base_url=https://files.example.com</code></pre>

# semantic i18n key (#2542)
settings-shared-links-domain-config-restart = Redémarrez l'application de bureau pour que les nouveaux liens de partage utilisent le domaine ; les liens existants conservent leurs jetons.

# semantic i18n key (#2542)
settings-shared-links-domain-config-hint = Le jeton du registraire reste dans le coffre local et n'est jamais écrit dans les journaux. L'actualisation automatique du DNS et les certificats TLS font partie du travail du fournisseur de domaine suivi dans ce ticket ; en attendant, maintenez l'enregistrement à jour chez votre registraire.

# semantic i18n key (#2542)
settings-shared-links-free-title = Adresse General Bots gratuite

# semantic i18n key (#2542)
settings-shared-links-free-desc = Un nom fourni par General Bots, aucun domaine requis

# semantic i18n key (#2542)
settings-shared-links-free-unavailable-html = Pas encore disponible. Le bureau fonctionne hors ligne, ce niveau nécessite donc une zone DNS gratuite et un relais pour les machines injoignables directement. Il est livré désactivé avec le travail <code>botpublic</code> suivi dans #1864.

# semantic i18n key (#2542)
settings-shared-links-free-what-title = Ce que cela fera

# semantic i18n key (#2542)
settings-shared-links-free-what-body-html = Le compte gratuit détiendra un nom — pas vos fichiers. Lorsqu'une machine ne peut pas être atteinte directement, le relais géré (<code id="shared-links-relay-host">peer.generalbots.org</code>) ne conserve qu'une copie chiffrée du fichier partagé et cette copie expire. Aucune configuration manuelle du relais n'est requise.

# semantic i18n key (#2542)
settings-shared-links-peer-title = Interrupteur maître pair à pair

# semantic i18n key (#2542)
settings-shared-links-peer-desc-html = Arrête tout le trafic P2P pour cette installation. Le mode hors ligne maintient chaque connexion sur <code>127.0.0.1</code>.

# semantic i18n key (#2542)
settings-shared-links-offline-default = Hors ligne (par défaut)

# semantic i18n key (#2542)
settings-shared-links-p2p-opt-in = P2P (optionnel)

# semantic i18n key (#2542)
settings-shared-links-relay-hint-html = Le point de terminaison du relais est fixe (<code>peer.generalbots.org</code>). La modification de ce paramètre peut nécessiter le redémarrage de l'application pour prendre pleinement effet.

# semantic i18n key (#2542)
settings-shared-links-check-again = Vérifier à nouveau

# semantic i18n key (#2542)
settings-admin-bots-loading = Chargement des bots...

# semantic i18n key (#2542)
settings-admin-domain-configuration = Configuration du domaine

# semantic i18n key (#2542)
settings-admin-audit-loading = Chargement du journal d'audit...

# semantic i18n key (#2542)
settings-updates-subtitle = Consultez la dernière version sur GitHub et accédez au téléchargement officiel

# semantic i18n key (#2542)
settings-updates-desktop-title = Mises à jour du bureau

# semantic i18n key (#2542)
settings-updates-desktop-checks-html = L'application vérifie <code>github.com/generalbots/generalbots/releases/latest</code>. L'installation est toujours facultative.

# semantic i18n key (#2542)
settings-updates-check-startup = Rechercher des mises à jour au démarrage

# semantic i18n key (#2542)
settings-updates-check-startup-desc = S'exécute au maximum une fois par jour et affiche uniquement une notification. Vous pouvez toujours utiliser « Vérifier maintenant » lorsque cette option est désactivée.

# semantic i18n key (#2542)
settings-updates-current-version = Version actuelle

# semantic i18n key (#2542)
settings-updates-never = Jamais

# semantic i18n key (#2542)
settings-updates-check-now = Vérifier maintenant

# semantic i18n key (#2542)
settings-updates-view-release-notes = Voir les notes de version

# semantic i18n key (#2542)
settings-updates-not-checked-yet = Pas encore vérifié.

# semantic i18n key (#2542)
settings-versions-subtitle = Versions des composants et disponibilité des mises à jour

# semantic i18n key (#2542)
settings-versions-loading = Chargement des informations de version...

# semantic i18n key (#2542)
settings-ledger-description = Chaque action du terminal et du navigateur, avec la décision de consentement, le résultat et le chemin de la capture d'écran.

# semantic i18n key (#2542)
settings-ledger-actions-title = Journal des actions

# semantic i18n key (#2542)
settings-ledger-tab-terminal = Terminal

# semantic i18n key (#2542)
settings-ledger-tab-browser = Navigateur

# semantic i18n key (#2542)
settings-ledger-tab-budgets = Budgets

# semantic i18n key (#2542)
settings-ledger-tab-ttft = TTFT

# semantic i18n key (#2542)
settings-integrations-subtitle = Connectez des services externes et gérez l'accès à l'API

# semantic i18n key (#2542)
settings-open-integrations = Ouvrir les intégrations

# semantic i18n key (#2542)
settings-personal-access-tokens = Jetons d'accès personnels

# semantic i18n key (#2542)
settings-personal-tokens-desc = Jetons que vous créez pour appeler l'API en votre nom (<code>gb_…</code>). Les clés des fournisseurs de modèles se trouvent dans l'application Intégrations.

# semantic i18n key (#2542)
settings-no-api-keys = Aucune clé API créée pour le moment

# semantic i18n key (#2542)
settings-webhooks-title = Webhooks

# semantic i18n key (#2542)
settings-no-webhooks = Aucun webhook configuré

# semantic i18n key (#2542)
settings-full-catalog = Catalogue complet

# semantic i18n key (#2542)
settings-loading-mcp-servers = Chargement des serveurs MCP

# semantic i18n key (#2542)
settings-agent-skills = Compétences de l'agent

# semantic i18n key (#2542)
settings-import-skill = Importer une compétence

# semantic i18n key (#2542)
settings-loading-skills = Chargement des compétences

# semantic i18n key (#2542)
settings-ai-accounts-subtitle = Les abonnements aux forfaits Claude Code et ChatGPT sont par utilisateur. Les identifiants restent dans la VM de votre agent ou dans le coffre local ; seuls le statut et les métadonnées d'affichage sont stockés ici.

# semantic i18n key (#2542)
settings-subscription-accounts = Comptes d'abonnement

# semantic i18n key (#2542)
settings-ai-accounts-desc = Connectez un compte, puis attribuez-le à un type d'agent Vibe

# semantic i18n key (#2542)
settings-loading-ai-accounts = Chargement des comptes IA…

# Per-agent model toggles and "use in chat" (#3260)
settings-ai-accounts-models-hint = Les agents connectés listent les modèles qui apparaissent dans le menu du chat.
settings-ai-models-title = Modèles dans le menu du chat
settings-ai-models-tip = Activez les modèles de cet agent qui doivent apparaître dans le menu du chat.
settings-ai-models-count = { $on } sur { $total } activés
settings-ai-models-agent-default = Modèle par défaut de l'agent
settings-ai-models-default-chip = Par défaut
settings-ai-models-loading = Lecture des modèles de l'agent…
settings-ai-models-empty = L'agent n'a signalé aucun modèle.
settings-ai-models-read-failed = Impossible de lire les modèles de l'agent :
settings-ai-models-saving = Enregistrement…
settings-ai-models-saved = Enregistré.
settings-ai-models-save-failed = Impossible d'enregistrer :
settings-ai-models-not-linked = Aucun compte n'est encore lié à cet agent. Connectez-le ci-dessus et ses modèles apparaîtront ici.
settings-ai-models-off-hint = Un modèle désactivé quitte le menu du chat ; une conversation qui l'a encore choisi est refusée comme désactivé et renvoie à ce panneau.
settings-ai-models-preview-title = Modèles proposés par cet agent
settings-ai-models-preview-tip = Connectez le compte ci-dessus pour choisir lesquels de ces modèles apparaissent dans le menu du chat.
settings-ai-models-preview-hint = Lecture seule pour l'instant : le menu du chat ne liste que les modèles d'un agent connecté. Voici les modèles qu'il proposera une fois le compte connecté ci-dessus.
settings-ai-use-chat = Utiliser dans le chat
settings-ai-use-chat-done = Utilisé dans le chat : les nouvelles conversations démarrent avec cet agent et l'interrupteur Agent s'active.
settings-ai-use-chat-failed = Impossible de définir le modèle du chat :
settings-ai-use-for-vibe = Utiliser pour Vibe
settings-ai-status-linked = Connecté
settings-ai-status-connecting = Connexion…
settings-ai-status-expired = Expiré
settings-ai-status-error = Échec de la connexion
settings-ai-status-off = Non connecté
settings-ai-no-providers = Aucun fournisseur de compte IA n'est disponible dans cette version.
settings-ai-unavailable = Comptes IA indisponibles :
settings-ai-none-connected = Aucun compte d'abonnement n'est encore connecté.
settings-ai-connect-starting = Démarrage de la connexion…
settings-ai-code-message = Code : { $code } — ouvrez l'URL et saisissez ce code dans votre navigateur.
settings-ai-pair-code = Code d’appairage : { $code } — ouvrez l’extension de navigateur General Bots → Free AI Router et saisissez-le.
settings-ai-code-placeholder = Collez le code d'autorisation
settings-ai-submit-code = Envoyer le code
settings-ai-no-active-bot = Aucun bot actif ; ouvrez d'abord un bot.
settings-ai-vibe-assigned = { $provider } affecté à l'emplacement Vibe { $agent } ({ $model }).
settings-ai-desc-claude = Exécute la CLI Claude Code dans la VM de votre agent ; l'identifiant n'en sort jamais.
settings-ai-desc-chatgpt = Utilise votre offre ChatGPT via la boucle OAuth locale ; le jeton réside dans Vault.
settings-ai-desc-codex = Flux d'abonnement de la CLI Codex (configuration en cours).
settings-ai-desc-antigravity = Flux de compte Antigravity (configuration en cours).
settings-ai-desc-free = Utilise des fournisseurs d’IA gratuits via l’extension de navigateur General Bots ; les identifiants restent dans votre navigateur.
settings-ai-desc-generic = Abonnement de compte IA.
settings-ai-vibe-reasoning = Raisonnement
settings-ai-vibe-agentic = Agentique
settings-ai-vibe-fast = Rapide

# semantic i18n key (#2542)
settings-vibe-subtitle = Attribuez un fournisseur LLM à chaque type d'agent Vibe. Les fournisseurs sont définis dans Intégrations → Fournisseurs de modèles (BYOK) ou dans la boutique Cloud.

# semantic i18n key (#2542)
settings-agent-llm-providers = Fournisseurs LLM de l'agent

# semantic i18n key (#2542)
settings-agent-llm-providers-desc = Chaque type d'agent achemine ses exécutions vers le fournisseur sélectionné ici pour cette branche

# semantic i18n key (#2542)
settings-loading-agent-providers = Chargement des fournisseurs d'agents…

# semantic i18n key (#2542)
settings-privacy-subtitle = Gérez vos données et vos paramètres de confidentialité

# semantic i18n key (#2542)
settings-privacy-preferences = Préférences de confidentialité

# semantic i18n key (#2542)
settings-profile-visibility = Visibilité du profil

# semantic i18n key (#2542)
settings-profile-visibility-desc = Qui peut voir votre profil

# semantic i18n key (#2542)
settings-contacts-only = Contacts uniquement

# semantic i18n key (#2542)
settings-online-status = Statut en ligne

# semantic i18n key (#2542)
settings-online-status-desc = Afficher quand vous êtes en ligne

# semantic i18n key (#2542)
settings-read-receipts = Accusés de lecture

# semantic i18n key (#2542)
settings-read-receipts-desc = Permettre aux autres de savoir quand vous avez lu les messages

# semantic i18n key (#2542)
settings-your-data = Vos données

# semantic i18n key (#2542)
settings-export-data = Exporter les données

# semantic i18n key (#2542)
settings-export-data-desc = Téléchargez toutes vos données dans un format portable

# semantic i18n key (#2542)
settings-delete-account-title = Supprimer définitivement votre compte et toutes les données associées

# semantic i18n key (#2542)
settings-delete-my-account = Supprimer mon compte

# semantic i18n key (#2542)
settings-memory-subtitle = Ce que l'assistant retient de vous entre les conversations

# semantic i18n key (#2542)
settings-remembered-facts = Faits mémorisés

# semantic i18n key (#2542)
settings-memory-facts-desc = Ces faits sont envoyés avec chaque message afin que les réponses restent cohérentes entre les conversations. Supprimez tout ce que vous ne souhaitez plus que l'assistant utilise.

# semantic i18n key (#2542)
settings-memory-all-scopes = Toutes les portées

# semantic i18n key (#2542)
settings-memory-global-all-bots = Global (tous les bots)

# semantic i18n key (#2542)
settings-memory-bot-specific = Spécifique au bot

# semantic i18n key (#2542)
settings-default-scope = par défaut

# semantic i18n key (#2542)
settings-manage-memories = Gérer les souvenirs

# semantic i18n key (#2542)
settings-manage-memories-desc = Les souvenirs sont créés par l'assistant. Modifiez-les ou supprimez-les ici.

# semantic i18n key (#2542)
settings-no-plan-info = Aucune information de forfait n'est gérée par ce déploiement.

# semantic i18n key (#2542)
settings-manage-plan-on-cloud = Gérer le forfait sur le cloud

# semantic i18n key (#2542)
settings-add-method = Ajouter un moyen

# semantic i18n key (#2542)
settings-no-payment-method = Aucun moyen de paiement enregistré.

# semantic i18n key (#2542)
settings-add-method-on-cloud = Ajouter un moyen sur le cloud

# semantic i18n key (#2542)
settings-no-invoices = Aucune facture pour ce compte.

# semantic i18n key (#2542)
settings-view-invoices-on-cloud = Voir les factures sur le cloud

# semantic i18n key (#2542)
settings-skills-placeholder =
    Collez un paquet SKILL.md :
    ---
    name: deploy-check
    description: Vérifiez un déploiement avant de l’annoncer
    ---
    1. …
settings-memory-search-placeholder = Rechercher des souvenirs…
settings-notification-recipient-placeholder = vous@exemple.com

# semantic i18n key (#2542)
settings-profile-placeholder-display-name = Jean Dupont
settings-profile-placeholder-username = jeandupont
settings-profile-placeholder-email = jean@exemple.com
settings-profile-placeholder-public-display-name = Votre nom
settings-profile-placeholder-public-bio = Une courte description visible sur votre profil public...
settings-profile-placeholder-phone = +33 6 00 00 00 00
settings-profile-placeholder-location = Ville, Pays
settings-profile-placeholder-website = https://exemple.com

# semantic i18n key (#2542)
settings-placeholder-dns-hostname = monbot.exemple.com
settings-placeholder-dns-target = 192.168.1.1 ou cible.domaine.com
settings-placeholder-api-key-name = Clé de production
settings-placeholder-api-key-scopes = user, admin
settings-placeholder-api-key-expiry = 90
settings-placeholder-webhook-url = https://exemple.com/hooks/gb
settings-placeholder-webhook-events = user.created, order.completed
os-update-channel = Channel
os-update-size = Download size
os-update-usb = Install from USB stick
os-update-slot = Active slot: {slot} · channel: {channel} · rollback: {rollback}
weba-title = Site Builder
weba-subtitle = Publish pages with forms to the XRM
weba-site-name = Site name
weba-slug = Slug
weba-create = Create site
weba-refresh = Refresh
weba-domain = Custom domain
weba-domain-save = Set domain
weba-campaign = Campaign link
weba-campaign-save = Create link
weba-publish = Publish
weba-unpublish = Unpublish
weba-preview = Preview
weba-domain-pending = Domain verification pending: 
weba-campaign-created = Campaign link: 
weba-created = Site created: 
weba-published = Site published.
weba-unpublished = Site unpublished.
weba-error = Could not load sites: 
weba-submissions-count = Envois : 
weba-submissions-campaign = Campagne : 
theme-high-contrast = Contraste élevé
theme-load-failed-title = Thème inchangé
theme-load-failed-body = Impossible de charger le thème « { $theme } ». Le thème précédent a été conservé.
theme-updated = Thème mis à jour

# Shell switching (assistant / windowed suite)
settings-shell-assistant = Mode assistant
settings-shell-assistant-desc = Revient à l'assistant centré sur le chat. Vos conversations restent ici.
settings-shell-assistant-open = Ouvrir l'assistant

# Settings → Usage & limits (.ftl keys added for the Settings port)
eng-short-local = Local
eng-short-free = Gratuit
eng-short-own-key = Clé propre
eng-short-acp = Abonnement
eng-group-local = Modèles locaux
eng-group-free = Modèle gratuit
eng-group-own-key = Clés propres
eng-group-acp = Abonnements
eng-detail-acp = Agent par abonnement
settings-limits = Utilisation et limites
lim-title = Utilisation et limites
lim-subtitle = Combien chaque moteur peut utiliser.
lim-intro = Chaque type de moteur a une limite différente : le quota de l'abonnement, les dépenses de votre clé, la limite du service gratuit ou la capacité de cet ordinateur.
lim-engine-types = Types de moteur
lim-refresh = Actualiser
lim-refresh-tip = Relire les limites maintenant
lim-updated = Mis à jour à
lim-refreshing = Actualisation…
lim-refresh-fail = Impossible d'actualiser maintenant.
lim-loading = Chargement des limites…
lim-unavailable = Ce serveur ne fournit pas de limites d'utilisation.
lim-load-fail = Impossible de charger les limites : %e
lim-no-data = Ce moteur n'a pas encore signalé de limites.
lim-none-acp = L'agent n'a pas signalé le quota du forfait. Consultez le compte de l'agent.
lim-none-key = Le fournisseur ne signale pas les dépenses de la clé. Consultez le tableau de bord du fournisseur.
lim-none-free = Le service gratuit fixe son quota et ne le signale pas.
lim-none-local = Le modèle local n'a pas de quota d'utilisation. La limite est la capacité de cet ordinateur.
lim-local-capacity-live = Emplacements de génération : { $slots } ; actifs : { $active } ; en attente : { $interactive } interactifs et { $agent } en arrière-plan ; attente moyenne en file : { $wait } ms.
lim-w-5h = Fenêtre de 5 heures
lim-w-weekly = Limite hebdomadaire
lim-w-daily = Limite quotidien
lim-w-requests = Requêtes
lim-w-tokens = Jetons
lim-w-input = Jetons d'entrée
lim-w-output = Jetons de sortie
lim-w-plan = Quota du forfait
lim-within = Dans la limite
lim-close = Proche de la limite
lim-full = Quota épuisée
lim-left = %n sur %t restants
lim-remaining = %n restants
lim-limit = Limite %n
lim-renew = RENOUVELLE %s
lim-renews-midnight = RENOUVELLE À MINUIT
lim-renews-today = RENOUVELLE À %s

# #3099 — learned skills (agent-authored badge, review, accept)
settings-skills-unavailable = Compétences indisponibles
settings-skills-unavailable-hint = Le service de sources n'a pas répondu.
settings-skills-load-failed = Impossible de charger les compétences : { $error }
settings-skills-empty = Aucune compétence installée
settings-skills-empty-hint = Collez un paquet SKILL.md ci-dessus pour apprendre à ce bot une procédure réutilisable.
settings-skills-count = { $installed } compétences installées, { $learned } apprises des exécutions
settings-skills-paste-first = Collez d'abord un document SKILL.md
settings-skills-importing = Importation…
settings-skills-imported = { $name } importée
settings-skills-import-failed = Échec de l'importation : { $error }
settings-skill-agent-authored = Écrite par l'agent
settings-skill-run = Apprise de l'exécution { $run }
settings-skill-version = Version { $version }
settings-skill-review = Examiner
settings-skill-review-title = Examiner la compétence apprise
settings-skill-draft = Document de la compétence apprise
settings-skill-diff-summary = { $added } ajouts, { $removed } suppressions
settings-skill-diff-truncated = … { $count } lignes de plus
settings-skill-accept = Accepter les modifications
settings-skill-accepted = { $name } acceptée en version { $version }
settings-skill-accept-failed = Impossible d'accepter la révision : { $error }
settings-skill-enabled = Activée
settings-skill-disabled = Désactivée
settings-skill-enable = Activer
settings-skill-disable = Désactiver
settings-skill-remove = Retirer
settings-skill-delete = Supprimer
settings-skill-remove-confirm = Supprimer la compétence { $name } ? Action irréversible.
settings-skill-confirm-title = Confirmer
settings-skill-removed = Compétence { $name } supprimée
settings-skill-remove-failed = Échec de la suppression de la compétence : { $error }
settings-skill-update-failed = Échec de la mise à jour de la compétence : { $error }
settings-skill-close = Fermer

# Local inference engine card (#3087) — install, verify and reinstall the
# engine that runs on-device models, ported from the gblite shell.
settings-engine-title = Moteur local
settings-engine-checking = Vérification…
settings-engine-loading = Vérification du moteur local…
settings-engine-state-not-installed = Non installé
settings-engine-state-installing = Installation
settings-engine-state-updating = Mise à jour
settings-engine-state-running = En cours d'exécution
settings-engine-state-stopped = Installé, arrêté
settings-engine-state-damaged = Fichiers modifiés
settings-engine-state-update = Mise à jour disponible
settings-engine-state-stalled = Bloqué
settings-engine-state-failed = Échec de l'installation
settings-engine-needed = Nécessaire pour utiliser des modèles sur cet ordinateur. Téléchargement d'environ { $size } depuis { $host }.
settings-engine-install = Installer le moteur local
settings-engine-reinstall = Réinstaller le moteur local
settings-engine-update = Mettre à jour le moteur local
settings-engine-verify = Vérifier les fichiers
settings-engine-verifying = Vérification des fichiers du moteur…
settings-engine-verified = Les fichiers du moteur correspondent à l'installation.
settings-engine-verified-recorded = Les fichiers du moteur ont été enregistrés comme référence pour les vérifications futures.
settings-engine-build = Version du moteur : { $build }
settings-engine-update-hint = Une version plus récente du moteur est disponible ({ $build }). Les modèles récents ne s'ouvrent qu'avec elle. Téléchargement d'environ { $size } depuis { $host }.
settings-engine-damaged-hint = Les fichiers du moteur ont changé depuis l'installation. Réinstallez-le pour utiliser des modèles locaux.
settings-engine-progress = { $stage } · { $elapsed }
settings-engine-stalled-hint = L'installation ne s'est pas terminée après { $elapsed }. Elle peut continuer en arrière-plan ; rechargez la page pour vérifier.
settings-engine-started = L'installation a démarré. Elle continue même si vous quittez cette page.
settings-engine-blocked-running = Une installation est déjà en cours. Attendez qu'elle se termine.
settings-engine-blocked-disk = Espace disque insuffisant : au moins 500 Mo sont nécessaires.
settings-engine-blocked = L'installation ne peut pas démarrer : { $reason }
settings-engine-start-failed = L'installation n'a pas pu démarrer ({ $code }).
settings-engine-confirm = Télécharger environ { $size } depuis { $host } et installer le moteur local ? Les modèles de cet ordinateur ne fonctionnent pas sans lui.
settings-engine-confirm-update = Télécharger environ { $size } depuis { $host } et remplacer le moteur local ? Le modèle en cours s'arrête pendant l'échange. Si le nouveau moteur échoue, le précédent est restauré.
settings-engine-confirm-title = Moteur local
settings-engine-fail-in-use = Le moteur en cours n'a pas pu être arrêté pour l'échange. Fermez les autres programmes qui utilisent le modèle local et réessayez.
settings-engine-fail-download = Le téléchargement du nouveau moteur a échoué. Le moteur précédent reste installé.
settings-engine-fail-new = Le nouveau moteur n'a pas pu démarrer le modèle en cours. Le moteur précédent a été restauré.
settings-engine-fail-install = Le moteur local n'a pas pu être installé. Vérifiez la connexion internet et réessayez.
settings-engine-fail-integrity = Les fichiers du moteur ont changé depuis l'installation, il n'a donc pas démarré. Réinstallez le moteur local.
settings-engine-fail-generic = L'installation du moteur a échoué.
settings-engine-fail-reason = Dernière tentative : { $reason }
settings-engine-fail-not-installed = Le moteur local n'est pas encore installé.
settings-engine-fail-already = Le moteur local est déjà installé.
settings-engine-load-failed = Impossible de lire l'état du moteur local : { $error }
settings-engine-stage-stopping = Arrêt du moteur en cours…
settings-engine-stage-downloading = Téléchargement et installation du moteur…
settings-engine-stage-starting = Démarrage du modèle avec le nouveau moteur…
settings-engine-stopped-hint = Installé. Il démarre lorsque vous choisissez un modèle sur cet ordinateur.
settings-engine-running-hint = Le moteur est en cours d'exécution.

# Starting the chosen local model from the engine card (#3087) — the
# failure sentence names the code a refused start answers with.
settings-engine-start = Démarrer le modèle local
settings-engine-start-again = Redémarrer le modèle local
settings-engine-starting = Démarrage du modèle local…
settings-engine-start-ok = Le modèle local est en cours d'exécution.
settings-engine-model-failed = Le modèle local n'a pas pu démarrer.
settings-engine-start-too-old = Le moteur est plus ancien que ce modèle. Mettez le moteur local à jour puis redémarrez-le.
settings-engine-start-memory = La mémoire libre est insuffisante pour ce modèle. Choisissez-en un plus petit sur cette page.
settings-engine-start-missing = Le fichier du modèle est absent de cet ordinateur. Téléchargez-le à nouveau puis démarrez-le.
settings-engine-start-no-model = Choisissez d'abord un modèle de cet ordinateur, puis démarrez-le.
settings-engine-loaded = Modèle chargé : { $model }
settings-oda-activated = { $model } est le modèle de cet ordinateur et il est en cours d'exécution.
settings-oda-activated-restart = { $model } est le modèle de cet ordinateur. Redémarrez l'application pour l'utiliser.
settings-oda-activate-failed = Le modèle n'a pas pu être activé. { $reason }
settings-oda-confirm-switch = Changer le modèle de cet ordinateur ? Le moteur redémarre maintenant avec le nouveau modèle.
settings-sandbox-backends = Moteurs de commande disponibles
settings-sandbox-saving = Enregistrement du moteur de session…

# #3246 — Vibe limits: the branch policy record (cap / run timeout / price)
# and the per-project run limits the Settings → Vibe panel edits.
settings-vibe-limits-title = Limites Vibe
settings-vibe-limits-desc = Combien de projets une branche conserve, combien de temps une exécution peut durer et le prix d'un modèle absent de la table des prix. Stockés dans l'enregistrement de la branche, pas dans l'environnement.
settings-vibe-limits-cap = Projets par type
settings-vibe-limits-cap-desc = Combien de projets d'un même type cette branche peut conserver.
settings-vibe-limits-timeout = Délai d'exécution (secondes)
settings-vibe-limits-timeout-desc = Plafond strict d'une exécution de l'agent.
settings-vibe-limits-price = Prix par million de tokens
settings-vibe-limits-price-desc = Utilisé pour un modèle sans prix dans la table.
settings-vibe-limits-range-cap = entre 1 et 100
settings-vibe-limits-range-timeout = entre 30 et 86400 secondes (24 heures)
settings-vibe-limits-range-price = zéro ou plus
settings-vibe-limits-ceiling = Autorisé : { $range }
settings-vibe-limits-number = Saisissez un nombre pour { $field }.
settings-vibe-limits-out-of-range = { $field } doit être { $range }.
settings-vibe-limits-save = Enregistrer les limites de la branche
settings-vibe-limits-saving = Enregistrement…
settings-vibe-limits-saved = Limites de la branche enregistrées.
settings-vibe-limits-save-fail = Impossible d'enregistrer les limites : { $error }
settings-vibe-limits-admin-only = Seul un administrateur de l'organisation peut modifier les limites de la branche.
settings-vibe-limits-forbidden = Vous n'avez pas la permission de consulter ou modifier ces limites.
settings-vibe-limits-loading = Chargement des limites Vibe…
settings-vibe-limits-load-fail = Impossible de charger les limites Vibe : { $error }
settings-vibe-limits-no-branch = Aucun projet Vibe pour l'instant : les limites de la branche affichent les valeurs du code. Créez un projet pour les modifier.
settings-vibe-limits-project-title = Limites du projet
settings-vibe-limits-project-desc = Valeurs propres au projet pour le délai et le prix. Le plafond de projets appartient à la branche.
settings-vibe-limits-project = Projet
settings-vibe-limits-project-none = Aucun projet
settings-vibe-limits-project-save = Enregistrer les limites du projet
settings-vibe-limits-project-saved = Limites du projet enregistrées.

# Assistant › Account and password surface (#3293).
# The assistant settings pages paint Portuguese/English text; the shell maps
# the English value back to one of these keys (A.settingsKeyFor, in
# botui/ui/suite/assistant/modules/01_state.js) so the surface reads in all
# ten locales. Keep the English value identical to the string in
# 09d_settings_profile.js: the index matches by exact text.
settings-account-title = Compte
settings-account-subtitle = Qui utilise l’assistant ?
settings-account-appearance = Comment vous apparaissez dans le chat
settings-account-name-placeholder = Comment devons-nous vous appeler ?
settings-account-avatar-colour = Couleur de l’avatar
settings-account-preview = Aperçu
settings-account-preview-message = Résumez cette lettre en trois points.
settings-account-name = Nom
settings-account-email = E-mail
settings-account-access = Accès
settings-account-created = Créé lors du premier lancement de cet ordinateur
settings-account-save-fail = Impossible d’enregistrer votre profil.
settings-account-role-user = Utilisateur
settings-account-swatch-graphite = Graphite
settings-account-swatch-accent = Accent
settings-password-change = Changer le mot de passe
settings-password-current = Mot de passe actuel
settings-password-new = Nouveau mot de passe
settings-password-confirm = Confirmer le nouveau mot de passe
settings-password-hint = Au moins 8 caractères, avec une majuscule, une minuscule, un chiffre et un symbole. Les autres sessions seront fermées.
settings-password-show = Afficher les mots de passe
settings-password-changed = Mot de passe modifié. Utilisez le nouveau à votre prochaine connexion.
settings-password-changed-mailboxes = Mot de passe mis à jour pour la connexion et { $count } boîte(s) mail.
settings-password-error-too-short = Le nouveau mot de passe doit contenir au moins 8 caractères.
settings-password-error-too-long = Le nouveau mot de passe peut contenir au plus 128 caractères.
settings-password-error-needs-lowercase = Le nouveau mot de passe doit contenir une minuscule.
settings-password-error-needs-uppercase = Le nouveau mot de passe doit contenir une majuscule.
settings-password-error-needs-digit = Le nouveau mot de passe doit contenir un chiffre.
settings-password-error-needs-symbol = Le nouveau mot de passe doit contenir un symbole, comme ! ou #.
settings-password-error-unchanged = Le nouveau mot de passe doit être différent de l’actuel.
settings-password-error-current-wrong = Le mot de passe actuel est incorrect.
settings-password-error-refused = L’annuaire a refusé ce mot de passe. Choisissez-en un autre.
settings-password-error-directory-unavailable = Le service des mots de passe est indisponible pour le moment. Réessayez dans un instant.
settings-password-error-not-saved = Le nouveau mot de passe n’a pas pu être enregistré.
settings-password-error-mismatch = Le nouveau mot de passe et sa confirmation ne correspondent pas.
settings-password-error-generic = Impossible de changer le mot de passe. Réessayez.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
settings-profile-saved = Profil mis à jour

# Hardcoded UI strings moved to the catalogue (#i18n gate)
settings-theme-default = default
error-save-failed = Impossible d'enregistrer les modifications.
settings-ai-pair-qr-alt = Code QR d’appairage
settings-ai-pair-open = Ouvrir la page d’appairage
settings-ai-pair-expires = Le code expire dans { $minutes } minutes.
settings-pair-device-title = Appairer un appareil
settings-pair-device-desc = Générez un code QR ou un code court pour vous connecter sur un autre appareil sans saisir votre mot de passe.
settings-pair-device-action-title = Se connecter sur un autre appareil
settings-pair-device-action-desc = Ouvrez la page de connexion sur cet appareil, puis scannez le code QR ou saisissez le code ci-dessous.
settings-pair-device-start = Générer un code
settings-pair-device-regenerate = Générer un nouveau code
settings-pair-device-code-label = Code d’appairage
settings-pair-device-open = Ouvrir la page d’appairage
settings-pair-device-expires = Le code expire dans { $minutes } minutes.
settings-pair-device-expired = Ce code a expiré. Générez-en un nouveau.
settings-pair-device-inactive = Ce code n’est plus actif. Vérifiez l’autre appareil.
settings-pair-device-claimed = Appareil appairé. L’autre appareil est maintenant connecté.
settings-pair-device-error = Impossible de générer un code d’appairage : { $error }
settings-pair-device-unavailable = L’appairage est indisponible pour le moment.
settings-pair-device-qr-alt = Code QR pour appairer un appareil
settings-pair-device-cancel = Annuler la demande
settings-pair-device-approved = Demande approuvée. En attente de l’autre appareil.
settings-pair-device-denied = Demande d’appairage refusée.
settings-pair-device-cancelled = Demande d’appairage annulée.
settings-pair-device-request-device = Appareil demandeur : { $device }
settings-pair-device-purpose = Objet : { $purpose }

# Settings MVP: app permissions, directory policy, account preferences (#4773)
settings-app-permissions-title = Autorisations des applications
settings-app-permissions-subtitle = Applications dans lesquelles l'assistant peut agir sans redemander. Révoquez une autorisation pour exiger une approbation la prochaine fois.
settings-app-permissions-list-title = Autorisations accordées
settings-app-permissions-hint = Révoquer supprime l'autorisation enregistrée ; l'action suivante redemandera le consentement.
settings-app-permissions-loading = Chargement des autorisations des applications…
settings-app-permissions-scope-always = Toujours
settings-app-permissions-scope-run = Cette exécution
settings-app-permissions-scope-workspace = Cet espace de travail
settings-app-permissions-scope-conversation = Cette conversation
settings-app-permissions-revoked-status = Révoquée
settings-app-permissions-active = Active
settings-app-permissions-expired = Expirée
settings-app-permissions-no-expiry = Sans expiration
settings-app-permissions-expires = Expire le {date}
settings-app-permissions-empty = Aucune autorisation d'application n'est enregistrée pour votre compte.
settings-app-permissions-scope = Portée
settings-app-permissions-revoke = Révoquer
settings-app-permissions-denied = Vous n'êtes pas autorisé à afficher les autorisations des applications.
settings-app-permissions-sign-in = Reconnectez-vous pour gérer les autorisations des applications.
settings-app-permissions-error = Les autorisations des applications sont indisponibles pour le moment. Réessayez.
settings-app-permissions-revoking = Révocation de l'autorisation…
settings-app-permissions-revoked = Autorisation révoquée. La prochaine action redemandera le consentement.
settings-app-permissions-not-found = Cette autorisation a déjà été supprimée.
settings-app-permissions-revoke-failed = Impossible de révoquer l'autorisation. Réessayez.
settings-directory-policy-title = Politique de l'annuaire
settings-directory-policy-subtitle = Règles de mot de passe appliquées par l'annuaire d'identités et politique MFA en vigueur.
settings-directory-policy-open-directory = Ouvrir la console de l'annuaire
settings-directory-policy-password-title = Politique de mot de passe
settings-directory-policy-password-desc = L'enregistrement envoie ces règles à l'annuaire d'identités et les applique à la prochaine définition de mot de passe.
settings-directory-policy-min-length = Longueur minimale
settings-directory-policy-max-length = Longueur maximale
settings-directory-policy-require-lowercase = Exiger des lettres minuscules
settings-directory-policy-require-uppercase = Exiger des lettres majuscules
settings-directory-policy-require-digit = Exiger un chiffre
settings-directory-policy-require-symbol = Exiger un symbole
settings-directory-policy-max-length-note = L'annuaire n'a pas de champ de longueur maximale ; le maximum est appliqué par General Bots lors de la définition d'un mot de passe.
settings-directory-policy-save = Enregistrer la politique de mot de passe
settings-directory-policy-mfa-title = Authentification multifacteur
settings-directory-policy-mfa-desc = Politique MFA effective lue depuis la politique de connexion de l'annuaire.
settings-directory-policy-loading = Chargement de la politique de l'annuaire…
settings-directory-policy-mfa-note = La MFA est en lecture seule ici volontairement : l'imposer avant que les comptes n'enrôlent un facteur peut les bloquer. Modifiez-la dans la console de l'annuaire.
settings-directory-policy-unavailable = La politique MFA de l'annuaire est indisponible.
settings-directory-policy-yes = Oui
settings-directory-policy-no = Non
settings-directory-policy-unknown = Inconnu
settings-directory-policy-mfa-force = MFA requise
settings-directory-policy-mfa-second = Seconds facteurs
settings-directory-policy-mfa-multi = Facteurs multiples
settings-directory-policy-source-directory = Politique de l'annuaire
settings-directory-policy-source-local = Valeurs par défaut locales (annuaire indisponible)
settings-directory-policy-source-unavailable = Indisponible
settings-directory-policy-denied = Un accès administrateur est requis pour la politique de l'annuaire.
settings-directory-policy-sign-in = Reconnectez-vous pour afficher la politique de l'annuaire.
settings-directory-policy-load-failed = Impossible de charger la politique de l'annuaire.
settings-directory-policy-invalid-min = La longueur minimale doit être d'au moins 8.
settings-directory-policy-invalid-max = La longueur maximale doit être comprise entre le minimum et 128.
settings-directory-policy-invalid-classes = Exigez au moins une classe de caractères.
settings-directory-policy-saving = Enregistrement de la politique de mot de passe…
settings-directory-policy-saved = Politique de mot de passe enregistrée.
settings-directory-policy-invalid = L'annuaire a refusé ces règles. Vérifiez les valeurs et réessayez.
settings-directory-policy-save-failed = Impossible d'enregistrer la politique de mot de passe. Réessayez.
settings-preferences-saved = Enregistré dans votre compte.
settings-preferences-save-failed = Impossible d'enregistrer vos préférences. Réessayez.
settings-preferences-load-failed = Impossible de charger les préférences enregistrées ; les choix de ce navigateur sont conservés.

# #4638 — paired device revocation in Settings → Security.
settings-pair-device-list-title = Appareils associés
settings-pair-device-list-empty = Aucun appareil associé.
settings-pair-device-unknown = Appareil inconnu
settings-pair-device-purpose-login = Connexion au navigateur
settings-pair-device-purpose-free-ai = Routeur IA gratuit
settings-pair-device-last-seen = Dernière activité : { $time }
settings-pair-device-revoke = Révoquer
settings-pair-device-revoked = Appareil révoqué.
settings-pair-device-load-failed = Impossible de charger les appareils associés.

# =============================================================================
# General Bots — fr — Attendant (support queue)
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# =============================================================================
# ATTENDANT / XRM SCREENS
# =============================================================================
# -----------------------------------------------------------------------------
# XRM Disabled State
# -----------------------------------------------------------------------------
attendant-xrm-disabled = Fonctionnalités XRM non activées
attendant-xrm-disabled-desc = La console Attendant nécessite que les fonctionnalités XRM soient activées pour ce bot. Cela permet aux agents humains de recevoir et de répondre aux conversations transférées depuis le bot.
attendant-xrm-enable-instruction = Pour activer les fonctionnalités XRM, ajoutez cette ligne au nom de votre bot
attendant-xrm-config-file = config.csv
attendant-xrm-create-attendant = Créez ensuite un
attendant-xrm-attendant-file = accompagnant.csv
attendant-xrm-configure-team = fichier pour configurer votre équipe

# -----------------------------------------------------------------------------
# Queue Sidebar
# -----------------------------------------------------------------------------
attendant-title = Console opérateur
attendant-status-online = En ligne
attendant-status-busy = Occupé
attendant-status-away = Absent
attendant-status-offline = Hors ligne
attendant-status-ready = En ligne - Prêt pour les conversations
attendant-status-busy-msg = Occupé – Gérer les conversations
attendant-status-away-msg = Absent - Je reviendrai bientôt
attendant-status-offline-msg = Hors ligne - Non disponible

# -----------------------------------------------------------------------------
# Queue Stats
# -----------------------------------------------------------------------------
attendant-waiting = En attente
attendant-active = Actif
attendant-resolved = Résolu
attendant-mine = Le mien

# -----------------------------------------------------------------------------
# Queue Filters
# -----------------------------------------------------------------------------
attendant-filter-all = Tout
attendant-filter-waiting = En attente
attendant-filter-mine = Le mien
attendant-filter-priority = Priorité

# -----------------------------------------------------------------------------
# Conversation List
# -----------------------------------------------------------------------------
attendant-no-conversations = Aucune conversation en file d'attente
attendant-new-conversations-appear = De nouvelles conversations apparaîtront ici
attendant-unread = Non lu
attendant-typing = en tapant...
attendant-select-conversation = Sélectionnez une conversation
attendant-select-conversation-desc = Choisissez une conversation dans la file d'attente pour commencer à répondre

# -----------------------------------------------------------------------------
# Channel Tags
# -----------------------------------------------------------------------------
attendant-channel-whatsapp = WhatsApp
attendant-channel-teams = Équipes
attendant-channel-instagram = Instagram
attendant-channel-web = Web
attendant-channel-telegram = Télégramme
attendant-channel-email = Courriel

# -----------------------------------------------------------------------------
# Priority Tags
# -----------------------------------------------------------------------------
attendant-priority-urgent = Urgent
attendant-priority-high = Élevé
attendant-priority-normal = Normale

# -----------------------------------------------------------------------------
# Chat Area
# -----------------------------------------------------------------------------
attendant-message-placeholder = Tapez votre message...
attendant-send = Envoyer
attendant-attach-file = Joindre un fichier
attendant-insert-emoji = Insérer un emoji
attendant-quick-responses = Réponses rapides
attendant-transfer = Transfert
attendant-resolve = Résoudre
attendant-more-actions = Plus de mesures

# -----------------------------------------------------------------------------
# Quick Responses
# -----------------------------------------------------------------------------
attendant-quick-greeting = Bonjour ! Comment puis-je vous aider aujourd'hui ?
attendant-quick-thanks = Merci pour votre patience.
attendant-quick-checking = Laissez-moi vérifier cela pour vous.
attendant-quick-moment = Un instant s'il vous plaît.

# -----------------------------------------------------------------------------
# Transfer Modal
# -----------------------------------------------------------------------------
attendant-transfer-title = Conversation de transfert
attendant-transfer-to = Transférer à
attendant-transfer-reason = Raison (facultatif)
attendant-transfer-reason-placeholder = Pourquoi transférez-vous cette conversation ?
attendant-transfer-cancel = Annuler
attendant-transfer-confirm = Transfert

# -----------------------------------------------------------------------------
# AI Insights Sidebar
# -----------------------------------------------------------------------------
attendant-ai-insights = Informations sur l'IA
attendant-ai-summary = Résumé de la conversation
attendant-ai-tips = Astuces
attendant-ai-sentiment = Sentiment des clients
attendant-sentiment-positive = Positif
attendant-sentiment-neutral = Neutre
attendant-sentiment-negative = Négatif
attendant-smart-replies = Réponses intelligentes
attendant-confidence = Confiance
attendant-source = Source

# -----------------------------------------------------------------------------
# Customer Details
# -----------------------------------------------------------------------------
attendant-customer-details = Détails du client
attendant-customer-name = Nom
attendant-customer-email = Courriel
attendant-customer-phone = Téléphone
attendant-customer-location = Emplacement
attendant-customer-tags = Balises

# -----------------------------------------------------------------------------
# Conversation History
# -----------------------------------------------------------------------------
attendant-history = Histoire
attendant-history-resolved = Résolu
attendant-history-transferred = Transféré
attendant-history-abandoned = Abandonné
attendant-view-history = Afficher l'historique complet

# -----------------------------------------------------------------------------
# Toast Messages
# -----------------------------------------------------------------------------
attendant-toast-transferred = Conversation transférée avec succès
attendant-toast-resolved = Conversation marquée comme résolue
attendant-toast-assigned = Conversation qui vous est attribuée
attendant-toast-error = Une erreur s'est produite
attendant-toast-connection-lost = Connexion perdue. Reconnexion...
attendant-toast-connection-restored = Connexion rétablie

# semantic i18n key (#2542)
handoff-title = Transfert du chatbot et analyses

# semantic i18n key (#2542)
handoff-tab-queue = File de transfert

# semantic i18n key (#2542)
handoff-tab-agents = Agents

# semantic i18n key (#2542)
handoff-tab-channels = Canaux

# semantic i18n key (#2542)
handoff-tab-csat = CSAT

# semantic i18n key (#2542)
handoff-tab-transcripts = Transcriptions

# semantic i18n key (#2542)
handoff-tab-sla = Moniteur SLA

# semantic i18n key (#2542)
handoff-transfer-title = Transférer la conversation

# semantic i18n key (#2542)
handoff-transfer-reason-skill = Inadéquation des compétences

# semantic i18n key (#2542)
handoff-transfer-reason-workload = Répartition de la charge

# semantic i18n key (#2542)
handoff-transfer-reason-escalation = Escalade client

# semantic i18n key (#2542)
handoff-transfer-reason-vip = Gestion VIP

# semantic i18n key (#2542)
handoff-placeholder-search-conversations = Rechercher des conversations...
handoff-placeholder-search-transcripts = Rechercher des transcriptions par mot-clé ou agent...
handoff-placeholder-transfer-note = Contexte optionnel pour l'agent destinataire

# semantic i18n key (#2542)
attendant-placeholder-transfer-reason = p. ex., Problème technique, besoin d'un spécialiste

# -----------------------------------------------------------------------------
# AI insights placeholder while the model answers
# -----------------------------------------------------------------------------
attendant-insights-analyzing = Analyse en cours...

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
attendant-open-queue = Ouvrir la file des conversations

# #3438 — Handoff console: queue → claim → resolve → transcript.
handoff-auth-required = Connectez-vous pour ouvrir Handoff
handoff-queue-error = Impossible de charger la file : {error}
handoff-summary-pending = Transferts en attente
handoff-summary-total = Total dans la file
handoff-summary-avg-wait = Attente moyenne
handoff-summary-longest = Attente la plus longue
handoff-queue-empty-title = Aucun handoff ouvert
handoff-queue-empty-desc = Lorsqu'un client demande une personne dans le chat (TRANSFER TO HUMAN) ou qu'un agent escalade une conversation, elle apparaît ici.
handoff-claimed-by = Assigné à {agent}
handoff-unassigned = Non assigné
handoff-unknown-customer = Client inconnu
handoff-no-topic = Aucun sujet enregistré
handoff-wait = Attente
handoff-priority = Priorité
handoff-claim = Prendre
handoff-open = Ouvrir
handoff-resolve = Résoudre
handoff-claimed = Conversation prise en charge
handoff-claim-failed = Échec de la prise en charge : {error}
handoff-no-conversation = Aucune conversation sélectionnée
handoff-select-agent = Sélectionner un agent…
handoff-transferred = Conversation assignée
handoff-transferred-context = {conversation} transférée à {agent}.
handoff-transfer-failed = Échec du transfert : {error}
handoff-conversation = Conversation
handoff-conversation-error = Impossible de charger la conversation : {error}
handoff-no-session = Ce handoff n'a pas de session de chat associée.
handoff-thread-empty = Aucun message n'est encore enregistré pour cette conversation.
handoff-customer = Client
handoff-agent = Agent
handoff-reply-sent = Réponse enregistrée dans la conversation
handoff-reply-failed = Échec de l'envoi : {error}
handoff-rating-none = Sans évaluation
handoff-resolved-transcript = Résolu — transcription {id} enregistrée
handoff-resolved = Conversation résolue
handoff-resolve-failed = Échec de la résolution : {error}
handoff-agents-empty = Aucun agent dans cet espace de travail.
handoff-agents-error = Agents indisponibles : {error}
handoff-join-agent = Devenir agent
handoff-you = vous
handoff-agent-joined = Vous êtes maintenant agent
handoff-agent-join-failed = Impossible de créer le poste d'agent : {error}
handoff-agent-name = Nom de l'agent :
handoff-agent-email = E-mail de l'agent :
handoff-agent-skills = Compétences (séparées par des virgules) :
handoff-agent-create-failed = Impossible de créer l'agent : {error}
handoff-sla-error = SLA indisponible : {error}
handoff-sla-no-data = Aucune conversation résolue
handoff-sla-first-response = Première réponse < 30s
handoff-sla-resolution = Résolution < 4h
handoff-sla-csat = CSAT > 4,0
handoff-sla-target = Objectif {target}%
handoff-sla-first-response-short = Première réponse
handoff-sla-breached = Dépassé
handoff-sla-no-breaches = Aucun dépassement de SLA actif
handoff-transcripts-error = Transcriptions indisponibles : {error}
handoff-transcripts-empty = Aucune transcription. Résolvez une conversation pour en enregistrer une.
handoff-transcript = Transcription
handoff-transcript-empty = Aucun instantané des messages n'a été enregistré pour cette transcription.
handoff-transcript-notes = Notes de résolution
handoff-transcript-error = Transcription indisponible : {error}
handoff-deflection-empty = Aucune donnée de déflexion
handoff-deflection-error = Données de déflexion indisponibles
handoff-analytics-error = Analyses indisponibles : {error}
handoff-analytics-empty = Aucune conversation résolue — les analyses apparaissent après la première transcription.
handoff-analytics-transfers = Transferts (enregistrés)
handoff-analytics-periods = {count} jours d'activité
handoff-analytics-avg-wait = Attente moyenne avant un agent
handoff-analytics-avg-handle = Temps de traitement moyen
handoff-analytics-satisfaction = Satisfaction
handoff-channels-error = Canaux indisponibles : {error}
handoff-channels-empty = Aucun canal. Un canal apparaît lorsqu'un handoff arrive du chat.
handoff-channel-active = Actif
handoff-channel-waiting = En attente
handoff-channel-agents = Agents
handoff-channel-kind = Type
handoff-channel-source = Source
handoff-channel-derived = depuis la file
handoff-channel-configured = configuré
handoff-csat-error = CSAT indisponible : {error}
handoff-csat-overall = Score global
handoff-csat-count = {count} évaluations
handoff-csat-positive = Noté 4 ou 5
handoff-csat-helpfulness = Utilité
handoff-csat-responses = Réponses
handoff-csat-collected = Recueillies à la résolution
handoff-csat-recent = Évaluations récentes
handoff-csat-empty = Aucune évaluation
handoff-csat-no-comment = Sans commentaire
handoff-analytics-day-detail = attente {wait} · traitement {handle}
handoff-all-channels = Tous les canaux
handoff-channel-webchat = Webchat
handoff-channel-whatsapp = WhatsApp
handoff-channel-telegram = Telegram
handoff-channel-email = E-mail
handoff-refresh = Actualiser
handoff-stat-active = Conversations actives
handoff-stat-queue = En file
handoff-stat-agents = Agents disponibles
handoff-stat-wait = Attente moyenne (s)
handoff-stat-csat = Score CSAT
handoff-agents-invite = + Inviter un agent
handoff-agents-export = Exporter CSV
handoff-col-agent = Agent
handoff-col-status = Statut
handoff-col-active-chats = Chats actifs
handoff-col-handled-today = Traités aujourd'hui
handoff-col-avg-handling = Temps de traitement moyen
handoff-col-csat = CSAT
handoff-col-skills = Compétences
handoff-col-actions = Actions
handoff-deflection-title = Principaux motifs de déflexion
handoff-col-reason = Motif
handoff-col-count = Nombre
handoff-col-trend = Tendance
handoff-recent-csat = Réponses CSAT récentes
handoff-col-date = Date
handoff-col-customer = Client
handoff-col-channel = Canal
handoff-col-rating = Évaluation
handoff-col-comment = Commentaire
handoff-col-duration = Durée
handoff-col-messages = Messages
handoff-col-outcome = Résultat
handoff-sla-breaches-title = Dépassements de SLA actifs
handoff-col-conversation = Conversation
handoff-col-stage = Étape
handoff-col-elapsed = Écoulé
handoff-col-sla = SLA
handoff-target-agent = Agent cible
handoff-transfer-reason = Motif du transfert
handoff-internal-note = Note interne
handoff-reply-placeholder = Écrivez une réponse au client…
handoff-reply-send = Envoyer la réponse
handoff-resolve-title = Résoudre la conversation
handoff-outcome = Résultat
handoff-outcome-resolved = Résolue
handoff-outcome-transferred = Transférée
handoff-outcome-abandoned = Abandonnée
handoff-csat-rating = Évaluation du client
handoff-notes = Notes de résolution
handoff-notes-placeholder = Qu'a-t-on fait pour ce client ?

# --- #3427 attendant join, queue and connection states ---
attendant-queue-loading = Chargement des conversations…
attendant-queue-empty = Aucune conversation en attente
attendant-filter-empty = Aucune conversation ne correspond à ce filtre.
attendant-filter-queue = Filtrer les conversations
attendant-join-title = Rejoindre comme agent
attendant-join-desc = Enregistrez ce compte connecté pour recevoir les conversations transférées par le bot.
attendant-join = Rejoindre comme agent
attendant-joining = Connexion…
attendant-join-failed = Impossible de rejoindre comme agent.
attendant-join-first = Rejoignez le service comme agent avant de prendre une conversation.
attendant-join-rejoin = Votre session précédente est terminée. Rejoignez à nouveau pour recevoir des conversations.
attendant-not-joined = Non inscrit
attendant-status-not-joined = Rejoignez pour recevoir des conversations
attendant-status-waiting = En attente
attendant-status-queued = En file
attendant-status-assigned = Attribuée
attendant-status-active = Active
attendant-status-resolved = Résolue
attendant-anonymous = Anonyme
attendant-you = Vous
attendant-claim = Prendre
attendant-claim-next = Prendre le suivant
attendant-claim-next-title = Prendre la conversation suivante dans la file (N)
attendant-claim-next-hint = Suivant dans la file · appuyez sur N
attendant-claim-next-empty = Aucune conversation en attente. La file est vide.
attendant-claim-next-taken = Un autre agent a pris cette conversation. La file a été actualisée.
attendant-claim-next-denied = Rejoignez la file en tant qu'agent avant de prendre la conversation suivante.
attendant-claim-next-unavailable = La file est indisponible pour le moment. Réessayez.
attendant-claim-next-success = {name} pris · position {position} dans la file
attendant-claim-next-in-progress = Prise de la conversation suivante…
attendant-retry = Réessayer
attendant-connection-offline = Hors ligne
attendant-connection-live = En direct
attendant-connection-polling = Actualisation périodique
attendant-sign-in-required = Connectez-vous pour utiliser la console d'agent.
attendant-forbidden = Vous n'avez pas l'autorisation d'utiliser la console d'agent.
attendant-server-error = Le service d'agent est indisponible. Réessayez.
attendant-http-error = Échec de la requête ({status})
attendant-history-empty = Aucune conversation précédente.
attendant-no-messages = Aucun message pour l'instant.
attendant-intent-empty = En attente de messages…
attendant-intent-general = Demande générale
attendant-summary-empty = Aucune conversation sélectionnée
attendant-ai-intent = Intention détectée
attendant-transfer-no-agents = Aucun autre agent n'est en ligne.
attendant-select-attendant = Sélectionnez d'abord un agent.
attendant-select-first = Sélectionnez d'abord une conversation.
attendant-toast-joined = Vous êtes en ligne comme agent.
attendant-toast-message-sent = Message envoyé
attendant-toast-message-accepted = Message accepté pour l'envoi
attendant-toast-new-conversation = Nouvelle conversation en file
attendant-toast-new-message = Nouveau message de {name}
attendant-toast-transfer-in = Une conversation vous a été transférée
attendant-just-now = À l'instant
attendant-reply-greeting = Bonjour ! Comment puis-je vous aider ?
attendant-reply-help = Avec plaisir. Je vérifie cela.
attendant-reply-anything = Puis-je vous aider pour autre chose ?
attendant-polish = Améliorer le message avec l'IA
attendant-polish-disabled = L'amélioration des messages est désactivée.
attendant-polish-done = Message amélioré.
attendant-polish-empty = Saisissez d'abord un message.
attendant-quick-anything = Puis-je vous aider pour autre chose ?
attendant-status-abandoned = Abandonnée

# --- #4727 attendant MVP: fixture, canned responses, tags and wrap-up ---
attendant-fixture-load = Charger des données d'exemple
attendant-fixture-ready = Les données d'exemple de l'agent sont prêtes.
attendant-fixture-forbidden = Un accès administrateur est requis pour charger les données d'exemple.
attendant-fixture-failed = Impossible de charger les données d'exemple : {error}
attendant-canned-load-failed = Impossible de charger les réponses prédéfinies.
attendant-tags-edit = Modifier les étiquettes de la conversation
attendant-tags-title = Étiquettes de la conversation
attendant-tags-empty = Aucune étiquette appliquée
attendant-tags-none-available = Aucune étiquette disponible
attendant-tags-save = Enregistrer les étiquettes
attendant-tags-saved = Étiquettes enregistrées
attendant-tags-load-failed = Impossible de charger les étiquettes.
attendant-wrap-up-title = Clôturer la conversation
attendant-wrap-up-code = Code de clôture
attendant-wrap-up-code-none = Aucun code de clôture
attendant-wrap-up-no-codes = Aucun code de clôture disponible
attendant-wrap-up-notes = Notes de clôture
attendant-wrap-up-notes-placeholder = Ajoutez des notes de résolution pour le dossier
attendant-wrap-up-follow-up = Suivi requis
attendant-wrap-up-follow-up-date = Date de suivi
attendant-wrap-up-confirm = Terminer et clôturer
attendant-wrap-up-codes-load-failed = Impossible de charger les codes de clôture.
attendant-wrap-up-failed = Impossible de clôturer la conversation : {error}
attendant-toast-wrap-up-done = Conversation clôturée

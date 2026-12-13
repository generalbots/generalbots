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

# Transactional email text (#2094). Subject and body only; MIME and envelope stay untouched.

email-greeting = Bonjour { $name },
email-signoff = Cordialement,
email-team = L'équipe General Bots
email-welcome-subject = Bienvenue dans General Bots Cloud — forfait { $plan }
email-welcome-body = Bienvenue dans General Bots Cloud ! Votre forfait { $plan } est maintenant actif. Vous pouvez commencer à créer des bots et à gérer votre espace de travail sur { $url }
email-invoice-subject = Facture n° { $invoice } — General Bots Cloud
email-invoice-body = Une nouvelle facture a été créée. Facture : { $invoice }. Montant : { $amount } { $currency }. Consultez les détails sur { $url }
email-payment-success-subject = Paiement confirmé — General Bots Cloud
email-payment-success-body = Votre paiement de { $amount } { $currency } a été confirmé. Forfait : { $plan }. Merci pour votre abonnement !
email-subscription-activated-subject = Abonnement activé — General Bots Cloud
email-subscription-activated-body = Votre abonnement { $plan } est maintenant actif. Vous pouvez le gérer sur { $url }
email-recurring-charge-subject = Prélèvement récurrent — facture n° { $invoice }
email-recurring-charge-body = Votre abonnement récurrent a été débité. Facture : { $invoice }. Montant : { $amount } { $currency }. Consultez les détails sur { $url }
email-payment-failed-subject = Paiement échoué — action requise
email-payment-failed-body = Votre paiement de { $amount } { $currency } a échoué. Facture : { $invoice }. Veuillez mettre à jour votre moyen de paiement sur { $url }
email-subscription-cancelled-subject = Abonnement résilié — General Bots Cloud
email-subscription-cancelled-body = Votre abonnement { $plan } a été résilié. Pour le réactiver, rendez-vous sur { $url }
email-grace-warning-subject = Paiement en retard — avertissement de suspension du service
email-grace-warning-body = Votre paiement est en retard. Votre service sera suspendu dans { $days } jours. Veuillez mettre à jour votre moyen de paiement immédiatement sur { $url }
email-invitation-subject = Invitation à rejoindre { $org }
email-invitation-body = Vous avez été invité à rejoindre { $org }. Acceptez votre invitation sur { $url }. Cette invitation expire le { $expires }.
email-quota-limit-reached = Vous avez atteint votre limite de quota de { $metric }.
email-quota-threshold = Vous avez utilisé { $current } % de votre quota de { $metric } (seuil : { $threshold } %).
email-metric-messages = messages
email-metric-storage = stockage
email-metric-api-calls = appels API
email-metric-bots = bots
email-metric-users = utilisateurs
email-metric-kb-documents = documents de la base de connaissances
email-metric-apps = applications
email-metric-emails-per-day = e-mails par jour
email-metric-builds-per-day = compilations par jour
email-metric-uploads-per-hour = téléversements par heure

# Sharing and mention notifications (#2094)
email-share-subject = { $sender } a partagé « { $file } » avec vous
email-share-download = Télécharger { $file }
email-share-link-expires = Ce lien expire le { $date }. Vous pouvez le révoquer à tout moment.
email-share-link-no-expiry = Ce lien n'expire pas. Vous pouvez le révoquer à tout moment.
email-mention-subject = { $author } vous a mentionné dans un commentaire
email-mention-body = { $author } vous a mentionné dans { $resource_type } ({ $resource_id }). « { $preview } » Ouvrez l'application pour consulter et répondre.

# semantic i18n key (#2542)
mail-new-message = Nouveau message

# semantic i18n key (#2542)
mail-cc-bcc = Cc/Cci

# semantic i18n key (#2542)
mail-subject-label = Objet :

# semantic i18n key (#2542)
mail-track-opens = Suivre les ouvertures

# semantic i18n key (#2542)
mail-request-read-receipt = Demander un accusé de lecture

# semantic i18n key (#2542)
mail-priority-normal = Priorité normale

# semantic i18n key (#2542)
mail-priority-high = Haute priorité

# semantic i18n key (#2542)
mail-priority-low = Basse priorité

# semantic i18n key (#2542)
mail-dialog-templates-title = Modèles d'e-mail

# semantic i18n key (#2542)
mail-dialog-new-template = + Nouveau modèle

# semantic i18n key (#2542)
mail-dialog-signatures-title = Signatures d'e-mail

# semantic i18n key (#2542)
mail-dialog-new-signature = + Nouvelle signature

# semantic i18n key (#2542)
mail-dialog-rules-title = Règles d'e-mail

# semantic i18n key (#2542)
mail-dialog-new-rule = + Nouvelle règle

# semantic i18n key (#2542)
mail-dialog-automatic-replies-title = Réponses automatiques

# semantic i18n key (#2542)
mail-dialog-send-automatic-replies = Envoyer des réponses automatiques

# semantic i18n key (#2542)
mail-dialog-start-date = Date de début

# semantic i18n key (#2542)
mail-dialog-end-date = Date de fin

# semantic i18n key (#2542)
mail-dialog-reply-only-org = Envoyer uniquement aux personnes de mon organisation

# semantic i18n key (#2542)
mail-dialog-add-account-title = Ajouter un compte de messagerie

# semantic i18n key (#2542)
mail-dialog-account-name = Nom du compte

# semantic i18n key (#2542)
mail-dialog-imap-server = Serveur IMAP

# semantic i18n key (#2542)
mail-dialog-imap-port = Port IMAP

# semantic i18n key (#2542)
mail-dialog-smtp-server = Serveur SMTP

# semantic i18n key (#2542)
mail-dialog-smtp-port = Port SMTP

# semantic i18n key (#2542)
mail-dialog-use-ssl-tls = Utiliser SSL/TLS

# semantic i18n key (#2542)
mail-dialog-add-account-action = Ajouter un compte

# semantic i18n key (#2542)
mail-dialog-schedule-send-title = Planifier l'envoi

# semantic i18n key (#2542)
mail-dialog-schedule-action = Planifier

# semantic i18n key (#2542)
mail-manage-labels-title = Gérer les libellés

# semantic i18n key (#2542)
mail-label-name = Nom du libellé

# semantic i18n key (#2542)
mail-label-color = Couleur

# semantic i18n key (#2542)
mail-new-signature-title = Nouvelle signature d'e-mail

# semantic i18n key (#2542)
mail-signature-name = Nom de la signature

# semantic i18n key (#2542)
mail-html-content = Contenu HTML

# semantic i18n key (#2542)
mail-new-rule-title = Nouvelle règle d'e-mail

# semantic i18n key (#2542)
mail-rule-name = Nom de la règle

# semantic i18n key (#2542)
mail-condition-sender-contains = Condition (l'expéditeur contient)

# semantic i18n key (#2542)
mail-action-star = Marquer d'une étoile

# semantic i18n key (#2542)
mail-new-template-title = Nouveau modèle d'e-mail

# semantic i18n key (#2542)
mail-template-name = Nom du modèle

# semantic i18n key (#2542)
mail-body-html = Corps HTML

# semantic i18n key (#2542)
mail-placeholder-label-name = p. ex. Travail
mail-placeholder-signature-name = p. ex. Signature professionnelle
mail-placeholder-signature-content = Cordialement,<br><b>Votre nom</b>

# semantic i18n key (#2542)
mail-placeholder-rule-name = p. ex. Archiver les newsletters
mail-placeholder-rule-condition = p. ex. newsletter
mail-placeholder-template-name = p. ex. E-mail de bienvenue
mail-placeholder-template-subject = Objet de bienvenue standard
mail-placeholder-template-body = Bonjour {{name}}, bienvenue sur notre plateforme !
mail-placeholder-autoreply-subject = Objet de la réponse
mail-placeholder-autoreply-message = Votre message de réponse automatique...

# semantic i18n key (#2542)
mail-placeholder-search-emails = Rechercher des e-mails...
mail-placeholder-recipients = Destinataires
mail-placeholder-carbon-copy = Copie carbone
mail-placeholder-blind-carbon-copy = Copie cachée
mail-placeholder-subject = Objet
mail-placeholder-compose-message = Rédigez votre message...
mail-placeholder-account-name = Travail, Personnel, etc.

# semantic i18n key (#2542)
mail-placeholder-imap-server = imap.exemple.com
mail-placeholder-smtp-server = smtp.exemple.com
mail-placeholder-username-or-email = nom d'utilisateur ou e-mail
mail-placeholder-password = ••••••••

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
mail-state-empty-title = Ce dossier est vide
mail-state-empty-desc = Les nouveaux messages arrivent ici. Écrivez-en un si vous devez lancer la conversation.
mail-state-empty-action = Écrire un message
mail-state-loading = Chargement des e-mails…
mail-templates-empty-title = Aucun modèle pour le moment
mail-templates-empty-desc = Un modèle enregistre un objet et un corps que vous envoyez souvent, à ne plus retaper.
mail-templates-empty-action = Créer un modèle
mail-signatures-empty-title = Aucune signature pour le moment
mail-signatures-empty-desc = Une signature est ajoutée à vos messages. Renseignez nom, fonction et coordonnées une fois.
mail-signatures-empty-action = Créer une signature
mail-rules-empty-title = Aucune règle pour le moment
mail-rules-empty-desc = Une règle classe, marque ou supprime automatiquement le courrier entrant, par exemple tout un expéditeur.
mail-rules-empty-action = Créer une règle

mail-recipient-suggestions = Recipient suggestions

# Compose attachment action (#3100)
mail-remove-attachment = Supprimer la pièce jointe

# Message list marker for a message that carries parts (#3075)
mail-has-attachment = Contient des pièces jointes

# Chat SEND MAIL configuration and delivery notices (#3083)
mail-send-not-configured = L'envoi d'e-mails n'est pas configuré : champs manquants { $keys }. Ajoutez les paramètres de la boîte dans Paramètres › Mail.
mail-send-no-mailbox = Aucun compte de messagerie n'est connecté : ajoutez votre compte dans Paramètres › Mail pour que les messages partent de votre adresse et non du relais partagé du bot.
mail-send-mailbox-credential = La boîte { $account } n'a pas d'identifiants utilisables : reconnectez-la dans Paramètres › Mail.
mail-send-delivery-failed = L'e-mail n'a pas pu être remis : le serveur de messagerie ne l'a pas accepté. Un administrateur peut consulter le journal du serveur.
mail-send-disabled = L'envoi d'e-mails n'est pas disponible dans cette compilation (la fonction mail n'est pas activée).

# Mailbox sync failure banner in the message list (#3206)
mail-sync-banner-title = Impossible de synchroniser la boîte
mail-sync-banner-last-sync = Dernière synchronisation réussie :
mail-sync-banner-never = jamais
mail-sync-banner-retry = Réessayer
mail-sync-banner-stale = Affichage des derniers messages téléchargés.

# Plain reason shown instead of the server's raw error text (#3230)
# The raw text stays in user_email_accounts.last_error and the log.
mail-sync-reason-auth = Le serveur de messagerie a refusé le nom d'utilisateur ou le mot de passe.
mail-sync-reason-connect = Impossible de joindre le serveur de messagerie.
mail-sync-reason-unknown = Impossible de synchroniser la boîte. Vérifiez les paramètres du compte.
mail-sync-badge-error = Erreur de synchronisation

mail-send-sent = E-mail envoyé : { $id }

# Conversation view (#3232): one row per thread.
mail-thread-message-count = { $count } messages
mail-thread-unread-count = { $count } non lus
mail-thread-senders-more = +{ $count } de plus
mail-thread-show-quoted = Afficher le texte cité
mail-thread-empty = Aucun message dans cette conversation
mail-thread-mark-read = Marquer comme lu
mail-thread-mark-unread = Marquer comme non lu
mail-thread-star = Suivre
mail-thread-unstar = Ne plus suivre
mail-thread-starred = Suivi
mail-thread-archive = Archiver
mail-thread-actions = Actions de la conversation
mail-thread-signin-required = Connectez-vous pour modifier cette conversation
mail-thread-action-failed = La conversation n'a pas pu être mise à jour
mail-conversation-empty = Aucune conversation pour le moment
mail-list-error-title = Impossible de charger les e-mails
mail-list-error-desc = Une erreur est survenue. Réessayez plus tard.
mail-thread-refresh = Actualiser la conversation

# #3298 — un message en file indique depuis combien de temps il attend.
mail-queue-title = Boîte d'envoi — en attente d'envoi
mail-queue-to = à { $recipients }
mail-queue-waiting = en file depuis { $age } · nouvel essai dans { $wait }
mail-queue-waiting-due = en file depuis { $age } · nouvel essai maintenant
mail-queue-attempts-none = pas encore tenté
mail-queue-attempts-one = 1 tentative échouée
mail-queue-attempts-many = { $count } tentatives échouées
mail-queue-dead = non envoyé — voir le journal
mail-queue-dead-count = { $count } messages n'ont pas été envoyés — voir le journal
mail-queue-duration-seconds = { $count } s
mail-queue-duration-minutes = { $count } min
mail-queue-duration-hours = { $count } h
mail-queue-duration-days = { $count } j

# #3370/#3371 share notifications
email-share-invite-subject = { $sender } a partagé un élément avec vous
email-share-invite-body = { $sender } vous a accordé un accès { $role } à un élément partagé dans General Bots.
email-share-invite-open = Ouvrir dans General Bots

# #3487 — shared Send email action: Mail compose draft from an app record
mail-record-subject = À propos de { $label }
mail-record-context = Concernant { $label }
mail-record-draft-ready = Brouillon prêt dans Mail — vérifiez-le et envoyez-le quand vous voulez. Rien n’a été envoyé.
mail-record-draft-waiting = Un autre brouillon est ouvert. Terminez-le ou supprimez-le, puis choisissez Envoyer un e-mail.
mail-record-draft-denied = Vous n’avez pas l’autorisation d’envoyer un e-mail.
mail-record-no-recipient = Cet enregistrement n’a pas d’adresse e-mail.

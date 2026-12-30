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
mail-autoreply-error-date-invalid = Saisissez une date de début et une date de fin valides.

# semantic i18n key (#2542)
mail-autoreply-error-end-before-start = Choisissez une date de fin postérieure à la date de début.

# semantic i18n key (#2542)
mail-autoreply-error-body = Rédigez la réponse que les personnes recevront.

# semantic i18n key (#2542)
mail-autoreply-saving = Enregistrement…

# semantic i18n key (#2542)
mail-autoreply-saved = Paramètres de réponse automatique enregistrés.

# semantic i18n key (#2542)
mail-autoreply-save-failed = Impossible d’enregistrer la réponse automatique. Réessayez.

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
mail-rules-error-title = Impossible de charger vos règles
mail-rules-error-desc = La liste des règles n'a pas pu être chargée. Vérifiez votre connexion et réessayez.
mail-rule-updating = Mise à jour…
mail-rule-enabled = Règle activée
mail-rule-disabled = Règle désactivée
mail-rule-update-failed = Impossible de mettre à jour la règle. Réessayez.

mail-rule-name-required = Donnez un nom à la règle.
mail-rule-sender-required = Indiquez une partie de l’adresse de l’expéditeur, par exemple @entreprise.com.
mail-rule-scope-hint = Seuls les nouveaux messages entrants sont vérifiés. Les messages déjà présents dans votre boîte ne sont pas modifiés.
mail-rule-effect = Les nouveaux messages correspondants seront définis sur : { $action }.
mail-rule-created = Règle « { $name } » créée
mail-rule-create-failed = Impossible de créer la règle. Réessayez.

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

# #3483 / #3484 — recipient chips, drafts and the signature designer
mail-recipient-source-xrm = Contact
mail-recipient-source-recent = Récent
mail-recipient-source-directory = Annuaire
mail-recipient-scope = Suggestions pour { $account }
mail-recipient-invalid = { $address } n’est pas une adresse e-mail valide.
mail-recipient-domain-unknown = { $address } n’est pas une adresse e-mail complète et aucun domaine d’organisation n’est configuré.
mail-recipient-duplicate = { $address } est déjà un destinataire.
mail-recipient-count = { $count } destinataires sélectionnés
mail-recipient-added = { $count } adresses ajoutées
mail-recipient-pasted = { $count } adresses collées
mail-recipient-removed = { $address } supprimé
mail-recipient-moved = { $address } déplacé vers { $field }.
mail-recipient-move = Déplacer le destinataire
mail-recipient-move-to = Déplacer vers
mail-recipient-move-heading = Déplacer { $address } vers…
mail-recipient-remove = Retirer { $address }
mail-recipient-required = Ajoutez au moins un destinataire.
mail-recipient-fix-invalid = Corrigez l’adresse signalée avant l’envoi : { $address }
mail-compose-minimize = Réduire
mail-attachment-inline = Intégré
mail-attachment-unreadable = Impossible de lire { $name }. Le message n'a pas été envoyé : supprimez cette pièce jointe ou sélectionnez à nouveau le fichier.
mail-attachment-unreadable-generic = Impossible de lire une pièce jointe. Le message n'a pas été envoyé : supprimez-la ou sélectionnez à nouveau le fichier.
mail-schedule-date-required = Sélectionnez une date et une heure
mail-schedule-datetime-invalid = Sélectionnez une date et une heure valides
mail-schedule-future-required = Choisissez une date et une heure futures
mail-schedule-unavailable = La programmation n'est pas disponible. Le message reste dans les Brouillons.
mail-schedule-created = Programmé pour { $when }
mail-draft-kept = Brouillon conservé sur cet appareil
mail-draft-restored = Brouillon restauré

mail-compose-discard-title = Abandonner ce brouillon ?
mail-compose-discard-message = La fenêtre se ferme et supprime les destinataires, l'objet, le texte et les pièces jointes non envoyés, y compris la copie conservée sur cet appareil.
mail-compose-discard-confirm = Abandonner le brouillon
mail-compose-discard-cancel = Continuer la rédaction
mail-draft-unsent = Un brouillon non envoyé est disponible.
mail-draft-restore-action = Restaurer le brouillon
mail-draft-replace-title = Remplacer la réponse en cours de rédaction ?
mail-draft-replace-message = Restaurer « { $subject } » ? Cela remplace le destinataire, l’objet et le texte de cette fenêtre. Votre réponse est conservée si vous continuez à écrire.
mail-draft-replace-confirm = Remplacer par le brouillon
mail-draft-replace-cancel = Continuer la réponse
mail-draft-attachment-missing = Réattachez { $name } : trop volumineux pour être conservé.
mail-draft-local-failed = Le brouillon reste uniquement dans cette fenêtre : stockage du navigateur plein.
mail-signature-editor-title = Créateur de signature
mail-signature-content = Contenu
mail-signature-layout = Disposition
mail-signature-layout-stacked = Empilé
mail-signature-layout-inline = Côte à côte
mail-signature-display-name = Nom affiché
mail-signature-role = Fonction
mail-signature-email = E-mail
mail-signature-phone = Téléphone
mail-signature-links = Liens
mail-signature-add-link = Ajouter un lien
mail-signature-link-label = Libellé du lien
mail-signature-link-url = Adresse du lien
mail-signature-link-placeholder = https://
mail-signature-remove-link = Retirer le lien
mail-signature-logo = Logo (SVG)
mail-signature-logo-alt = Description du logo
mail-signature-remove-logo = Retirer le logo
mail-signature-scope = Utilisation et apparence
mail-signature-accent = Couleur d’accent
mail-signature-background = Couleur d’arrière-plan
mail-signature-accounts = Utiliser avec les comptes
mail-signature-use-new = Nouveaux messages
mail-signature-use-replies = Réponses
mail-signature-preview-desktop = Bureau
mail-signature-preview-narrow = Étroit
mail-signature-preview-plain = Texte brut
mail-signature-preview-dark = Mode sombre
mail-signature-preview-placeholder = L’aperçu utilise des valeurs d’exemple ; les espaces réservés ne sont jamais enregistrés.
mail-signature-saved = Signature enregistrée
mail-signature-name-required = Donnez un nom à la signature.
mail-signature-load-failed = La signature n’a pas pu être chargée.
mail-signature-none = Aucune signature par défaut n’est définie. Choisissez une signature par défaut dans Signatures, puis insérez-la à nouveau.
mail-signature-insert = Insérer la signature
mail-signature-default = Par défaut
mail-signature-preview = Aperçu de la signature
mail-signature-rendering = Rendu de l’image…
mail-signature-logo-ready = Logo vérifié et prêt.
mail-signature-save-failed = La signature n’a pas été enregistrée.
signature-source-empty = Le logo est vide.
signature-source-too-large = Le logo est trop volumineux.
signature-source-active-content = Le logo contient du contenu actif et a été refusé.
signature-source-external-resource = Le logo tente de charger une ressource externe et a été refusé.
signature-source-dimensions = Les dimensions du logo sont trop grandes.
signature-source-not-svg = Choisissez un logo SVG.
signature-design-invalid = La signature n’est pas valide.
signature-design-invalid-link = Un lien doit commencer par https://, mailto: ou tel:.
signature-design-too-long = Une ligne de la signature est trop longue.
signature-design-required = Ajoutez du contenu à la signature.
signature-image-invalid = L’image de la signature n’est pas valide.
signature-image-missing = L’image de la signature est absente.
signature-image-too-large = L’image de la signature est trop volumineuse.
signature-image-not-jpeg = L’image de la signature doit être un JPEG.
signature-image-dimensions = Les dimensions de l’image de la signature sont hors limites.
signature-image-encode-failed = L’image de la signature n’a pas pu être encodée.
signature-image-content-id = La référence de l’image de la signature est invalide.

# #3485 tone review, #3486 thread context, #3468/#3469 tracking privacy

mail-tone-label = Ton
mail-tone-neutral = Neutre
mail-tone-warm = Chaleureux
mail-tone-concise = Concis
mail-tone-formal = Formel
mail-tone-firm = Ferme
mail-tone-review = Relire la réécriture
mail-tone-hint = Rien ne change avant que vous n'appliquiez.
mail-tone-review-title = Relire la réécriture
mail-tone-review-note = Les citations, liens, adresses, valeurs et votre signature restent identiques.
mail-tone-before = Avant
mail-tone-after = Après
mail-tone-protected = Protégé et inchangé.
mail-tone-discard = Ignorer
mail-tone-undo = Annuler la dernière application
mail-tone-apply = Appliquer
mail-tone-sensitive-confirm = Ce brouillon peut contenir des données sensibles. J'accepte de l'envoyer au fournisseur d'IA pour cette réécriture.
mail-tone-continue = Continuer
mail-tone-working = Préparation de la comparaison…
mail-tone-sensitive = Ce brouillon peut contenir des données sensibles. Confirmez avant l'envoi au fournisseur d'IA.
mail-tone-sensitive-required = Cochez la confirmation pour continuer.
mail-tone-disabled = Les modifications de ton sont désactivées pour cette organisation.
mail-tone-offline = La réécriture n'a pas pu être préparée. Le brouillon est inchangé ; réessayez.
mail-tone-empty = Il n'y avait rien à réécrire.
mail-tone-protected-list = Inchangé : 
mail-tone-protected-none = Aucune partie ne nécessitait de protection.
mail-tone-source-ai = Écrit par l'assistant IA — relisez avant d'appliquer.
mail-tone-source-offline = Créé à partir de votre texte sans fournisseur d'IA.
mail-tone-unchanged = La réécriture est identique au brouillon.
mail-tone-changed = Le brouillon a changé pendant la préparation. Le texte le plus récent est conservé — relancez la comparaison.
mail-tone-compare-again = Comparer à nouveau
mail-tone-applied = Réécriture appliquée. Vous pouvez encore l'annuler.
mail-tone-undone = Le texte précédent a été restauré.
mail-tone-discarded = Réécriture ignorée. Le brouillon est inchangé.
mail-track-opens-optional = Suivre les ouvertures possibles (facultatif)
mail-tracking-disclosure = Je comprends qu'un chargement d'image n'est qu'une estimation et peut être bloqué.
mail-notify-opens = Me prévenir d'une ouverture possible
mail-possible-open-title = Ouverture possible
mail-possible-open-body = Un message envoyé a peut-être été ouvert. Ouvrez Sent pour vérifier.
mail-tracking-empty-title = Aucun message suivi
mail-tracking-empty-desc = Le suivi est facultatif et désactivé. Activez-le pour un message dans l'éditeur.
mail-tracking-disclaimer = Un chargement d'image ne prouve pas qu'une personne a lu le message. Ce sont des estimations.
mail-tracking-none = Aucune activité
mail-tracking-one = Ouverture possible
mail-tracking-many = { $count } ouvertures possibles
mail-tracking-unknown = Activité — inconnue
mail-tracking-uncertain = incertain
mail-tracking-estimated = estimé
mail-tracking-revoked = révoqué
mail-tracking-last = Dernière activité : { $date }
mail-tracking-estimated-opens = ouvertures possibles (estimation)
mail-tracking-unknown-short = Inconnu
mail-tracking-no-eligible = Aucune requête n'a pu être attribuée à une personne.
mail-tracking-revoke = Révoquer le suivi
mail-tracking-revoked-note = Le suivi a été révoqué. Les requêtes ultérieures sont ignorées.
mail-tracking-detail-meta = Activité d'envoi de ce message
mail-tracking-sent = Envoyé
mail-tracking-to = À
mail-tracking-expires = Le jeton expire
mail-tracking-breakdown = Chargements bruts : { $raw } · non attribués : { $unknown }
mail-tracking-delete = Supprimer les données de suivi
mail-tracking-back = Retour à Sent
mail-sent-summary-possible = { $count } ouvertures possibles (estimation)
mail-sent-summary-unknown = { $count } avec activité non attribuée
mail-sent-summary-details = Voir l'activité Sent
mail-tracking-deleted = Données de suivi supprimées
mail-tracking-deleted-desc = Ce message ne signale plus d'ouvertures.
mail-tracking-revoke-failed = Le suivi n'a pas pu être révoqué.
mail-tracking-delete-failed = Les données de suivi n'ont pas pu être supprimées.
mail-assist-title = Interroger cette conversation
mail-assist-scope-note = Seuls les messages cochés sont lus ; Cci et suivi restent exclus.
mail-assist-intent = Intention
mail-assist-intent-placeholder = Que voulez-vous savoir ou rédiger ?
mail-assist-reference = Référence
mail-assist-scope = Messages concernés
mail-assist-mode-ask = Interroger la conversation
mail-assist-mode-summarize = Résumer
mail-assist-mode-commitments = Trouver les engagements
mail-assist-mode-draft = Rédiger une réponse
mail-assist-ai = Écrit par l'assistant IA — relisez avant usage.
mail-assist-offline = Créé à partir du texte sélectionné sans fournisseur d'IA.
mail-assist-use-draft = Utiliser comme brouillon de réponse
mail-assist-disclaimer = Le texte IA peut se tromper. Vérifiez les faits, noms, dates et pièces jointes avant l'envoi.
mail-assist-failed = L'assistant n'a pas répondu. Réessayez.
mail-smart-reply-title = Réponses intelligentes
mail-smart-reply-preparing = Préparation des suggestions…
mail-smart-reply-unavailable = Suggestions indisponibles. Rédigez une réponse ou réessayez.
mail-smart-reply-templates = Modèles de réponse
mail-smart-reply-question-1 = Oui — je peux vous aider.
mail-smart-reply-question-2 = Il me manque un détail pour répondre précisément. Pouvez-vous le préciser ?
mail-smart-reply-question-3 = Je vérifie les faits et je réponds avec l'information exacte.
mail-smart-reply-scheduling-1 = L'horaire proposé me convient.
mail-smart-reply-scheduling-2 = Je ne peux pas à cet horaire. Pouvons-nous en choisir un autre ?
mail-smart-reply-scheduling-3 = Merci de confirmer l'horaire qui vous convient.
mail-smart-reply-thanks-1 = De rien.
mail-smart-reply-thanks-2 = Ravi que cela ait aidé.
mail-smart-reply-thanks-3 = Merci pour la mise à jour.
mail-smart-reply-data-1 = Je peux envoyer l'élément demandé.
mail-smart-reply-data-2 = Je vérifie ce que j'ai et je le partage.
mail-smart-reply-data-3 = De quel élément avez-vous besoin ? Je veux envoyer le bon.
mail-smart-reply-stale = Le message a changé. Choisissez à nouveau une réponse.
mail-smart-reply-ready = Réponse à { $name } prête à être relue
mail-followup-title = Créer depuis cette conversation
mail-followup-status = Préparé — pas encore créé
mail-followup-destination = Destination
mail-followup-permissions = Autorisations
mail-followup-time = Horaires
mail-followup-attachments = Contenu joint
mail-followup-open = Ouvrir la destination
mail-followup-no-attachments = Aucune pièce jointe sélectionnée.
mail-followup-retry = Cette action existait déjà ; la même action est affichée, sans doublon.
mail-followup-default-title = Suivi d'une conversation
mail-followup-failed = Le suivi n'a pas pu être préparé. Réessayez.
mail-followup-task = Tâche
mail-followup-calendar = Invitation calendrier
mail-followup-meet = Suivi Meet
mail-followup-drive = Copie Drive
mail-related-title = Enregistrements liés
mail-related-note = Seulement ce que la conversation montre déjà — Cci et suivi restent privés.
mail-related-none = Aucun enregistrement lié. Recherchez ci-dessous pour relier cette conversation.
mail-related-unlink = Détacher
mail-related-contact = Contact
mail-related-account = Compte
mail-related-opportunity = Opportunité
mail-related-ticket = Ticket
mail-related-search-placeholder = Rechercher dans cet espace
mail-related-hint = Choisissez un type et recherchez dans l'espace.
mail-related-no-match = Aucun enregistrement correspondant dans cet espace.
mail-related-link = Lier
mail-related-audit = Historique des liens
mail-related-link-failed = L'enregistrement n'a pas pu être lié.
mail-related-unlink-failed = L'enregistrement n'a pas pu être détaché.
mail-related-search-failed = Recherche indisponible.

# Mail inbox, folders, triage and reading pane (#3466 / #3481 / #3482 / #3502)
mail-account-all = Toutes les boîtes
mail-account-label = Boîte aux lettres
mail-account-setup-hint = Utilisez l'adresse de la boîte et les noms des serveurs entrants et sortants de votre fournisseur. Rien n'est enregistré avant le test de la connexion.
mail-accounts = Comptes
mail-add-account = Ajouter un compte

# First-run sender/setup failures (#3831) — no server field names here.
mail-setup-missing-sender = Ajoutez un compte e-mail pour envoyer ce message. Rien n'a été envoyé.
mail-setup-missing-sender-detail = Votre message reste ouvert. Après avoir configuré le compte, vérifiez-le et appuyez sur Envoyer.
mail-setup-auth-expired = Votre connexion e-mail a expiré ou a été refusée. Rien n'a été envoyé.
mail-setup-auth-expired-detail = Reconnectez-vous au compte, puis réessayez l'envoi. Votre message reste ouvert.
mail-setup-permission = Ce compte n'est pas autorisé à envoyer du courrier. Rien n'a été envoyé.
mail-setup-permission-detail = Utilisez un autre expéditeur ou demandez l'autorisation à un administrateur, puis réessayez.
mail-setup-load-failed = Impossible de charger vos comptes e-mail. Rien n'a été envoyé.
mail-setup-load-failed-detail = Vérifiez votre connexion et réessayez.
mail-setup-unreachable = Impossible de joindre le serveur de messagerie. Rien n'a été envoyé.
mail-setup-unreachable-detail = Vérifiez votre connexion et les paramètres du serveur du compte, puis réessayez.
mail-setup-choose-account = Choisissez un compte pour envoyer ce message. Rien n'a été envoyé.
mail-setup-choose-account-detail = Sélectionnez l'un de vos comptes e-mail et appuyez de nouveau sur Envoyer.
mail-setup-choose-account-action = Choisir un compte
mail-setup-loading = Chargement de vos comptes e-mail…
mail-setup-unknown = Le service de messagerie n'a pas pu envoyer ce message. Rien n'a été envoyé.
mail-setup-unknown-detail = Réessayez. Si le problème persiste, vérifiez la configuration du compte.
mail-apply = Appliquer
mail-archive-denied = Votre session a expiré. Reconnectez-vous pour archiver le courrier.
mail-archive-done = Archivé. { $count } conversations déplacées.
mail-archive-error = L'archivage n'a pas pu être terminé. Vos messages sont inchangés.
mail-archive-none-selected = Sélectionnez d'abord une conversation.
mail-archive-nothing = Rien n'a été archivé : la sélection n'est plus dans cette boîte.
mail-archive-offline = Vous êtes hors ligne. Rien n'a été archivé.
mail-archive-partial = Archivé { $done } sur { $total } ; { $failed } n'étaient plus disponibles.
mail-archive-selection = Archiver la sélection
mail-archive-single = Archiver le message
mail-archive-thread = Archiver la conversation
mail-archive-undo = Annuler
mail-archive-undo-progress = Restauration…
mail-archive-undone = { $count } messages restaurés dans leurs dossiers.
mail-categories = Catégories
mail-categories-empty = Aucune catégorie. Créez-en une pour regrouper le courrier sans le déplacer.
mail-categorize = Catégoriser…
mail-categorize-apply = Appliquer
mail-categorize-done = Catégories mises à jour.
mail-categorize-none = Rien n'a changé.
mail-categorize-remove = Retirer
mail-categorize-title = Appliquer ou retirer des catégories
mail-category-active = Filtre de catégorie : { $names }
mail-category-clear = Effacer le filtre
mail-category-create = Nouvelle catégorie
mail-category-empty-title = Aucun message ne porte cette catégorie
mail-category-empty-desc = Appliquez la catégorie à un message ou choisissez-en une autre dans la navigation.
mail-chat-access-denied = Vous n'avez plus accès à cette conversation.
mail-chat-ask = Demander au Chat
mail-chat-checking = Vérification de l'accès…
mail-chat-context-prefix = Contexte : courrier { $label }
mail-chat-default-question = Rédige une réponse courtoise à ce message.
mail-chat-folder = Dossier
mail-chat-from-line = De { $sender } · { $count } messages dans cette conversation
mail-chat-includes = Ce qui sera ajouté
mail-chat-insert = Ajouter au brouillon de réponse
mail-chat-inserted = Ajouté au brouillon de réponse. Relisez et envoyez quand vous voulez.
mail-chat-messages = Messages dans la conversation : { $count }
mail-chat-opening = Ouverture de la conversation…
mail-chat-question = Votre question
mail-chat-question-prefix = Question : { $question }
mail-chat-question-required = Écrivez d'abord une question.
mail-chat-reference = Message : { $subject }
mail-chat-remove-context = Retirer le contexte
mail-chat-review = Vérifiez le contexte, puis ajoutez-le au brouillon du chat.
mail-chat-review-empty = Préparez d'abord une réponse dans Chat, puis relisez-la ici.
mail-chat-review-ready = Une réponse est prête. Relisez-la avant de l'ajouter au brouillon.
mail-chat-review-stale = Le brouillon a changé pendant la préparation de la réponse. Relisez la suggestion.
mail-chat-sender = De : { $sender }
mail-chat-type-mail = courrier
mail-chat-unavailable = Le chat n'est pas disponible. Ouvrez Chat et réessayez.
mail-clear-selection = Effacer
mail-collapse-all = Tout replier
mail-conversation-timeline = Fil de la conversation
mail-count-messages = { $count } conversations
mail-count-one = 1 conversation
mail-density-comfortable = Confortable
mail-density-compact = Compacte
mail-density-toggle = Vue compacte
mail-draft-reply-chat = Rédiger une réponse à ce message
mail-reply-target-required = Choisissez un message auquel répondre.
mail-empty-setup-action = Ajouter une boîte
mail-empty-setup-desc = Le courrier a besoin d'une boîte à lire. Ajoutez votre adresse et les serveurs du fournisseur ; la connexion est testée avant d'être enregistrée.
mail-empty-setup-title = Connectez votre première boîte
mail-expand-all = Tout déplier
mail-filter-attachment = Avec pièce jointe
mail-filter-date = Depuis
mail-filter-from = De
mail-filter-unread = Non lus
mail-folder-actions = Actions du dossier
mail-folder-created = Dossier créé dans cette boîte.
mail-folder-local-only = Les dossiers sont locaux à cette boîte ; le fournisseur n'est pas modifié.
mail-folder-name = Nom du dossier
mail-folder-name-required = Saisissez un nom de dossier.
mail-folder-new = Nouveau dossier
mail-folder-pin = Épingler le dossier
mail-folder-remove = Retirer le dossier
mail-folder-remove-confirm = Retirer « { $name } » ? Ses messages vont à la Corbeille.
mail-folder-removed = Dossier retiré ; ses messages sont dans la Corbeille.
mail-folder-rename = Renommer le dossier
mail-folder-renamed = Dossier renommé dans cette boîte.
mail-folder-unpin = Désépingler le dossier
mail-folder-unread-count = { $count } non lus
mail-folders-aria = Boîtes aux lettres
mail-folders-title = Vos dossiers
mail-list-empty-search-desc = Effacez un filtre ou essayez un autre expéditeur, date ou pièce jointe.
mail-list-empty-search-title = Aucun message ne correspond
mail-move-done = { $count } conversations déplacées vers { $folder }.
mail-move-no-match = Aucun dossier ne correspond.
mail-move-none = Rien n'a été déplacé.
mail-move-one-account = Sélectionnez les messages d'une seule boîte à la fois.
mail-move-search = Rechercher des dossiers
mail-move-title = Déplacer vers le dossier
mail-move-to = Déplacer vers…
mail-offline-desc = Affichage des messages déjà téléchargés. Envoi et classement nécessitent une connexion.
mail-online-resumed = De nouveau en ligne.
mail-rail-collapse = Replier les boîtes
mail-rail-expand = Déplier les boîtes
mail-rail-toggle = Afficher ou masquer les boîtes
mail-reading-pane-hide = Masquer le volet de lecture
mail-reading-pane-show = Afficher le volet de lecture
mail-refresh = Actualiser
mail-shortcut-archive = Archiver la conversation
mail-forwarded-message = Message transféré
mail-forward-from = De : { $value }
mail-forward-date = Date : { $value }
mail-forward-subject = Objet : { $value }
mail-forward-empty = Le message d'origine n'a pas de corps de texte.
mail-forward-attachments = Pièces jointes : { $value }
mail-forward-load-failed = Le message d'origine n'a pas pu être chargé ; il n'a pas été transféré.
mail-forward-attachments-unnamed = Pièces jointes : incluses (noms de fichier indisponibles)
mail-shortcut-compose = Nouveau message
mail-shortcut-disabled-hint = Les raccourcis sont suspendus pendant la saisie.
mail-shortcut-forward = Transférer
mail-shortcut-help = Afficher ce guide
mail-shortcut-next = Conversation suivante
mail-shortcut-open-conv = Ouvrir la conversation
mail-shortcut-previous = Conversation précédente
mail-shortcut-reply = Répondre
mail-shortcut-reply-all = Répondre à tous
mail-shortcut-search = Rechercher
mail-shortcut-undo = Annuler l'archivage
mail-shortcuts-title = Raccourcis clavier
mail-thread-forward = Transférer
mail-thread-more = Plus
mail-thread-select = Sélectionner { $subject }
mail-undo-expired = Le délai d'annulation est écoulé.
mail-tracking-prefs = Réglages des notifications
mail-tracking-mute = Couper les notifications d'ouverture possible pendant 24 heures
mail-tracking-quiet = Heures calmes
mail-tracking-quiet-from = de
mail-tracking-quiet-to = à
mail-tracking-prefs-save = Enregistrer les réglages de notification
mail-tracking-prefs-saved = Réglages de notification enregistrés.
mail-tracking-prefs-failed = Les réglages de notification n'ont pas été enregistrés.
mail-count-selected = { $count } sélectionnés
mail-search-results = { $count } résultats pour « { $query } »
mail-search-load-more = Charger plus
mail-search-loaded = { $count } chargés pour « { $query } »
mail-search-loaded-count = { $count } chargés

# #3675 — Mail compose toolbar commands (mail keeps its own namespace).
mail-command-attach = Joindre un fichier
mail-command-bold = Gras
mail-command-italic = Italique
mail-command-underline = Souligné
mail-command-bulleted-list = Liste à puces
mail-command-numbered-list = Liste numérotée
mail-command-insert-link = Insérer un lien
mail-command-insert-image = Insérer une image
mail-command-insert-template = Insérer un modèle
mail-command-insert-signature = Insérer une signature
mail-placeholder-email = vous@exemple.fr
mail-refresh-unavailable = Impossible d’actualiser les e-mails. Réessayez.

mail-followup-review = Vérifier avant de créer
mail-followup-review-hint = Préparé depuis la conversation e-mail « {title} ». Rien n’est créé avant votre confirmation.
mail-followup-prefill = Prérempli pour vérification
mail-followup-thread = Conversation e-mail
mail-followup-opened = Ouvert dans {app} pour vérification — pas encore créé.
mail-followup-confirm-copy = Confirmer la copie
mail-followup-drive-saving = Enregistrement de la copie dans Drive...
mail-followup-drive-created = Copie enregistrée dans Drive.
mail-followup-destination-task = Tâches — nouvelle tâche
mail-followup-destination-calendar = Calendrier — nouvel événement
mail-followup-destination-meet = Meet — nouvelle salle de réunion
mail-followup-destination-drive = Drive — copie depuis l’e-mail
mail-followup-permission-task = Crée une tâche visible par l’espace de travail et ses responsables.
mail-followup-permission-calendar = Crée un événement dans votre calendrier ; les invités ont besoin d’une invitation.
mail-followup-permission-meet = Crée une salle de réunion dans cet espace ; les connexions utilisent votre compte.
mail-followup-permission-drive = Copie le contenu sélectionné dans votre espace Drive.
mail-followup-prefill-task = Titre et échéance (si fournis) avec la référence de la conversation ; rien n’est enregistré avant Créer la tâche.
mail-followup-prefill-calendar = Titre et heure de début/fin avec la référence de la conversation ; rien n’est enregistré avant Enregistrer.
mail-followup-prefill-meet = Titre et description avec la référence de la conversation ; rien n’est créé avant Créer et rejoindre.
mail-followup-prefill-drive = Copie Drive avec la référence de la conversation et les pièces jointes ; rien n’est enregistré avant Confirmer la copie.
mail-download-attachment = Télécharger la pièce jointe
mail-sent-success = E-mail envoyé
mail-sent-local-demo = Enregistré dans Envoyés du compte de démonstration local. Aucun message externe n’a été envoyé.
mail-label-created = Libellé créé
mail-template-saved = Modèle enregistré
mail-rule-delete-confirm = Supprimer cette règle ?
mail-rule-deleted = Règle supprimée
mail-rule-delete-failed = Impossible de supprimer la règle. Réessayez.

# #3680 work item / narrow / review strings
mail-followup-from-email = Suivi de l’e-mail
mail-followup-participants = Participants
mail-followup-participants-empty = Aucun participant sélectionné.
mail-rail-resize-label = Redimensionner la barre des boîtes aux lettres
mail-rail-resize-hint = Faites glisser ou utilisez les flèches pour redimensionner la barre des boîtes aux lettres
mail-draft-minimized-label = Brouillon réduit : {subject}

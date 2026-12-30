# =============================================================================
# General Bots — fr — App runtime strings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# Dashboards widget editing
dashboards-edit-widget = Modifier le widget
dashboards-widget-title = Titre
dashboards-widget-title-placeholder = Titre du widget
dashboards-widget-type = Tapez
dashboards-width = Largeur
dashboards-height = Hauteur
dashboards-data-source = Source de données
dashboards-x-axis = Champ de l'axe X
dashboards-y-axis = Champ de l'axe Y

# Office app chrome labels (i18n)
slides-sorter = Trier les diapositives
slides-title = Diapositives
slides-undo-save-style-failed = Impossible d’enregistrer la modification de style
slides-undo-delete-failed = Impossible d’enregistrer la suppression
slides-undo-restore-failed = Impossible de restaurer l’élément
collab-undo-skipped = Un collaborateur a modifié cet élément — rien n’a été annulé.
collab-undo-other-worksheet = La modification appartient à une autre feuille — ouvrez-la pour l’annuler.
collab-undo-cell-gone = Cette cellule n’est plus dans la feuille — rien n’a été annulé.
collab-undo-other-slide = La modification appartient à une autre diapositive — ouvrez-la pour l’annuler.
collab-undo-element-gone = Cet élément n’est plus sur la diapositive — rien n’a été annulé.
collab-undo-other-deck = La modification appartient à une autre présentation — ouvrez-la pour l’annuler.
collab-undo-partial = Seules vos modifications ont été annulées : { $count } modifiée(s) par un collaborateur.
collab-offline-queued = Hors ligne — la modification sera synchronisée à la reconnexion.
collab-offline-synced = De nouveau en ligne — { $count } modification(s) hors ligne fusionnée(s).
docs-files = Fichiers
docs-panels = Panneaux
docs-outline = Plan
docs-styles = Styles
docs-footnotes = Notes de bas de page
docs-endnotes = Notes de fin
docs-toc = Table des matières
docs-ai-panel = Panneau IA
sheet-files = Fichiers
sheet-panels = Panneaux
sheet-font-family = Police
sheet-font-size = Taille de police
docs-font-family = Police
docs-font-size = Taille de police
slides-font-family = Police
slides-font-size = Taille de police
slides-font-identity-any = Police
slides-font-identity-heading = Titres
slides-font-identity-body = Texte
slides-font-identity-mono = Chasse fixe
docs-no-documents-yet = Aucun document pour l’instant. Cliquez sur + Nouveau.
# #3866 — Docs startup: the file area announces progress and offers a way back.
docs-loading = Chargement des documents…
docs-auth-required = Reconnectez-vous pour ouvrir vos documents.
docs-sign-in = Se connecter
docs-load-failed = Impossible de charger vos documents.
docs-retry = Réessayer
docs-open-failed = Impossible d’ouvrir le document.
docs-references = Références
docs-reference-numbered = Référence { $number }
docs-no-references-yet = Aucune référence pour l’instant — ajoutez-en une ci-dessous, puis insérez une citation.
docs-presenting = Présentation

# semantic i18n key (#2542)
templates-channel-notification = Notification

# semantic i18n key (#2542)
templates-create = Créer un modèle

# semantic i18n key (#2542)
templates-name-label = Nom du modèle

# semantic i18n key (#2542)
templates-channel-label = Canal

# semantic i18n key (#2542)
templates-subject-label = Objet (pour e-mail)

# semantic i18n key (#2542)
templates-ai-prompt-label = Invite IA (facultatif)

# semantic i18n key (#2542)
templates-available-variables = Variables disponibles

# semantic i18n key (#2542)
templates-preview-title = Aperçu du modèle

# semantic i18n key (#2542)
project-loading-projects = Chargement des projets...

# semantic i18n key (#2542)
project-list-empty = Aucun projet trouvé

# semantic i18n key (#2542)
project-list-load-failed = Impossible de charger les projets

# semantic i18n key (#2542)
project-list-error = Erreur lors du chargement des projets

# semantic i18n key (#2542)
project-list-retry = Réessayer

# semantic i18n key (#2542)
project-list-session-expired = Votre session a expiré. Connectez-vous pour afficher les projets.

# semantic i18n key (#2542)
project-list-sign-in = Se connecter

# semantic i18n key (#2542)
project-select-project-title = Sélectionnez un projet

# semantic i18n key (#2542)
project-no-project-selected-status = Aucun projet sélectionné

# semantic i18n key (#2542)
project-no-project-selected-title = Aucun projet sélectionné

# semantic i18n key (#2542)
project-status-planning = Planification

# semantic i18n key (#2542)
project-status-not-started = Non commencé

# semantic i18n key (#2542)
project-progress-label = Progression :

# semantic i18n key (#2542)
project-action-comments = 💬 Commentaires

# semantic i18n key (#2542)
project-action-open = 📂 Ouvrir

# semantic i18n key (#2542)
project-action-export = ⬇ Exporter

# semantic i18n key (#3698)
project-import-mpp-unsupported = Les fichiers natifs Microsoft Project (.mpp) ne peuvent pas être lus ici. Dans Microsoft Project, choisissez Fichier > Enregistrer sous > XML, puis choisissez à nouveau Ouvrir. Aucun projet n'a été créé.
project-import-choose-xml = Choisir XML
project-import-mpp-action = Microsoft Project (.mpp)
project-import-mpp-help = Microsoft Project 2010 et versions ultérieures s'ouvrent directement. Versions antérieures : Fichier > Enregistrer sous > XML.
project-export-mpp-unavailable = L'enregistrement natif Microsoft Project (.mpp) n'est pas disponible dans cette version. Exportez plutôt le projet en XML (.xml) ; rien n'a été écrasé.
project-export-mpp-action = Enregistrer une copie Microsoft Project (.mpp)
project-export-save-copy-anyway = Enregistrer une copie quand même
project-export-overwrite-refused = L'écrasement destructif a été refusé car la fidélité de l'enregistrement natif Microsoft Project n'a pas pu être établie. Le fichier d'origine est resté intact ; enregistrez une copie ou exportez le projet en XML.
project-export-xml-action = Exporter le projet XML
project-export-unsupported-fields = {count} champ(s) ne peuvent pas être enregistrés avec une fidélité complète : {fields}. Enregistrez une copie ou exportez le projet en XML.
project-export-original-action = Télécharger le fichier d'origine
project-export-original-title = Télécharger le fichier d'origine téléversé (non modifié)
project-export-original-unavailable = Le fichier d'origine téléversé n'a pas été conservé pour ce projet. Exportez plutôt le projet en XML (.xml) ; aucun fichier .mpp modifié n'a été écrit.
project-export-original-corrupt = Le fichier d'origine conservé a échoué à son contrôle d'intégrité et ne sera pas téléchargé. Exportez plutôt le projet en XML (.xml).
project-task-xml-rename-title = Renommer dans le XML de projet conservé
project-task-xml-rename-label = Nouveau nom de tâche
project-task-xml-rename-action = Renommer et conserver le XML
project-task-xml-rename-success = Renommé dans le XML de projet conservé ; seule cette plage Name a changé (révision {revision}).
project-task-xml-rename-failed = Le renommage XML conservant les octets a été refusé : {error}. Ni la tâche ni les octets source n’ont été modifiés.
project-task-xml-rename-unavailable = Ce projet ne dispose pas d’un XML de projet conservé à corriger sur place. La tâche peut être renommée dans le modèle du projet, mais le XML exporté sera régénéré.
project-task-xml-rename-fallback-action = Renommer uniquement dans le modèle du projet
project-task-xml-rename-fallback-success = Tâche renommée dans le modèle du projet. Le XML de projet exporté sera régénéré, sans conservation octet par octet.
project-export-preserved-action = Télécharger le XML de projet conservé
project-export-preserved-unavailable = Aucun candidat XML à conservation d’octets à jour ne correspond à la révision actuelle du projet. Exportez le XML de projet pour régénérer le document.
project-export-regenerated-xml-action = Exporter le XML de projet régénéré
# #4088 — simulation de surcharge des ressources
project-load-title = Charge des ressources
project-load-hint = Aperçu temporaire — rien n'est enregistré
project-load-total-over = Surcharge totale
project-load-over-days = Jours au-delà de la capacité
project-load-missing = Estimations manquantes
project-load-hours = { $hours } h
project-load-resource = Ressource
project-load-day = Jour
project-load-assigned = Affecté
project-load-available = Disponible
project-load-over = Dépassement
project-load-tasks = Tâches
project-load-empty = Aucun effort daté à simuler. Ajoutez des heures aux affectations pour voir la charge.
project-load-table-caption = Charge par personne et par jour
project-load-reason-holiday = Jour férié
project-load-reason-time-off = Absence
project-load-reason-weekend = Jour non travaillé
project-load-candidate = Affectation contributrice
project-load-target = Déplacer vers
project-load-preview-action = Aperçu du déplacement
project-load-discard = Ignorer l'aperçu
project-load-select-empty = Aucune affectation en surcharge à déplacer
project-load-status-feasible = Réalisable
project-load-status-overload = Toujours en surcharge
project-load-status-blocked = Bloqué par une dépendance
project-load-status-delay = Retarde le jalon
project-load-status-unknown = Inconnu — estimations manquantes
project-load-status-cycle = Bloqué par un cycle de dépendances
project-load-status-invalid = Aperçu impossible
project-load-preview-title = Déplacement temporaire
project-load-milestone = Jalon
project-load-contractual-milestone = Jalon contractuel
project-load-load-line = Surcharge sur les jours concernés
project-load-violation = { $task } ne peut pas commencer le { $requested } : { $predecessor } se termine le { $required }.
project-load-snapped = La cible n'est pas un jour travaillé ; le jour travaillé le plus proche a été utilisé.
project-load-critical-changed = Le chemin critique a changé.
project-load-impacted = Tâches concernées
project-load-task = Tâche
project-load-before = Avant
project-load-after = Après
project-load-stale = Cet aperçu a été ignoré car le projet a changé.

# #4292 — whole-schedule resource leveling
project-load-level-action = Niveler les ressources
project-load-level-allow-reassign = Autoriser la réaffectation
project-load-level-allow-overtime = Autoriser les heures supplémentaires
project-load-level-allow-splitting = Autoriser le fractionnement
project-load-level-preserve-deadlines = Conserver les échéances
project-load-level-title = Nivellement proposé
project-load-level-before-total = Excédent avant
project-load-level-after-total = Excédent après
project-load-level-moves = Déplacements proposés
project-load-level-milestones = Jalons concernés
project-load-level-none = Aucune surcharge à niveler.
project-load-level-pinned = Épinglé
project-load-level-pin = Épingler
project-load-level-reject = Rejeter
project-load-level-task = Tâche
project-load-level-owner = Responsable
project-load-level-original = Initial
project-load-level-proposed = Proposé
project-load-finish = Fin
project-load-level-daily-hours = Heures quotidiennes
project-load-level-float = Marge
project-load-level-reason = Raison
project-load-level-unresolved = Goulots non résolus
project-load-level-scarce-role = Rôle rare : { $role }
project-load-level-feasible = Surcharges résolues
project-load-level-infeasible = Irréalisable prouvé
project-load-level-limit = Recherche arrêtée à la limite de temps
project-load-level-shift-reason = Déplacée dans la marge de { $float }j vers { $date } pour supprimer { $hours } de surcharge le { $day }.
project-load-level-reassign-reason = Réaffectée à { $resource } qualifié pour supprimer { $hours } de surcharge le { $day } sans changer les dates.
project-load-level-unresolved-reason = { $resource } dépasse encore la capacité de { $hours } du { $start } au { $end }.
project-load-level-alt-unlock = Débloquez une tâche, autorisez les heures supplémentaires, ajoutez de la capacité qualifiée ou prolongez l'échéance.
project-load-level-alt-role = Rôle rare : { $role }.
project-load-level-explanation = Excédent { $before } → { $after } ; { $count } déplacement(s).
project-load-level-explanation-unresolved = Excédent { $before } → { $after } ; { $count } goulot(s) non résolu(s).
project-import-mpp-version-unsupported = Ce fichier est {version}. Seuls Microsoft Project 2010 et versions ultérieures sont lus directement. Dans Microsoft Project, choisissez Fichier > Enregistrer sous > XML. Aucun projet n'a été créé.
project-import-mpp-password = Ce fichier Microsoft Project (.mpp) est protégé par un mot de passe ; son contenu ne peut pas être lu. Retirez le mot de passe dans Microsoft Project, puis réessayez ou enregistrez-le au format XML. Aucun projet n'a été créé.

# semantic i18n key (#2542)
project-zoom-quarter = Trimestre

# semantic i18n key (#2542)
project-fit-to-screen = Ajuster à l'écran

# semantic i18n key (#2542)
project-col-task-name = Nom de la tâche

# semantic i18n key (#2542)
project-col-duration = Durée

# semantic i18n key (#2542)
project-col-progress = Progression

# semantic i18n key (#2542)
project-col-assignee = Assigné à

# semantic i18n key (#2542)
project-select-to-view-tasks = Sélectionnez un projet pour voir les tâches

# semantic i18n key (#2542)
project-no-tasks-to-display = Aucune tâche à afficher

# semantic i18n key (#2542)
project-select-to-view-timeline = Sélectionnez un projet pour voir la chronologie

# semantic i18n key (#2542)
project-select-from-sidebar = Sélectionnez un projet dans la barre latérale ou créez-en un nouveau

# semantic i18n key (#2542)
project-select-task-details = Sélectionnez une tâche pour voir les détails

# semantic i18n key (#2542)
campaign-wizard-step-channel = Canal

# semantic i18n key (#2542)
campaign-wizard-audience = Audience

# semantic i18n key (#2542)
campaign-wizard-schedule = Planification

# semantic i18n key (#2542)
campaign-wizard-review = Réviser

# semantic i18n key (#2542)
campaign-wizard-choose-channels = Choisir les canaux

# semantic i18n key (#2542)
campaign-wizard-channels-hint = L'envoi multicanal s'effectue en parallèle par canal.

# semantic i18n key (#2542)
campaign-wizard-channel-push = Push

# semantic i18n key (#2542)
campaign-wizard-campaign-name = Nom de la campagne

# semantic i18n key (#2542)
campaign-wizard-saved-list = Liste enregistrée

# semantic i18n key (#2542)
campaign-wizard-dynamic-segment = Segment dynamique

# semantic i18n key (#2542)
campaign-wizard-tag-filter = Filtre par tag

# semantic i18n key (#2542)
campaign-wizard-list-segment = Liste / segment

# semantic i18n key (#2542)
campaign-wizard-all-contacts = Tous les contacts

# semantic i18n key (#2542)
campaign-wizard-vip-customers = Clients VIP

# semantic i18n key (#2542)
campaign-wizard-recent-leads = Prospects récents

# semantic i18n key (#2542)
campaign-wizard-estimated-reach = Portée estimée

# semantic i18n key (#2542)
campaign-wizard-estimated-contacts = — contacts

# semantic i18n key (#2542)
campaign-wizard-generate-copy-ai =  Générer le texte avec l'IA

# semantic i18n key (#2542)
campaign-wizard-ai-image-instagram =  Image IA (Instagram)

# semantic i18n key (#2542)
campaign-wizard-ai-video-script =  Script vidéo IA

# semantic i18n key (#2542)
campaign-wizard-manual-template =  Manuel / modèle

# semantic i18n key (#2542)
campaign-wizard-ai-prompt = Invite IA

# semantic i18n key (#2542)
campaign-wizard-template = Modèle

# semantic i18n key (#2542)
campaign-wizard-template-promo = Promo

# semantic i18n key (#2542)
campaign-wizard-template-newsletter = Newsletter

# semantic i18n key (#2542)
campaign-wizard-template-event-invite = Invitation à un événement

# semantic i18n key (#2542)
campaign-wizard-mode = Mode

# semantic i18n key (#2542)
campaign-wizard-send-now = Envoyer maintenant

# semantic i18n key (#2542)
campaign-wizard-at-specific-time = À une heure précise

# semantic i18n key (#2542)
campaign-wizard-drip-sequence = Séquence de goutte-à-goutte

# semantic i18n key (#2542)
campaign-wizard-when = Quand

# semantic i18n key (#2542)
campaign-wizard-timezone-sao-paulo = Amérique/Sao_Paulo

# semantic i18n key (#2542)
campaign-wizard-timezone-new-york = Amérique/New_York

# semantic i18n key (#2542)
campaign-wizard-timezone-lisbon = Europe/Lisbonne

# semantic i18n key (#2542)
campaign-wizard-channels = Canaux

# semantic i18n key (#2542)
campaign-wizard-launch-campaign = Lancer la campagne

# semantic i18n key (#3376)
campaign-new = Nouvelle campagne

# semantic i18n key (#3376)
campaigns-all = Suivi

# semantic i18n key (#3376)
campaigns-lists = Listes

# semantic i18n key (#3376)
campaigns-templates = Modèles

# semantic i18n key (#3376)
campaigns-title = Studio de campagnes

# semantic i18n key (#3376)
templates-title = Modèles de messages

# semantic i18n key (#2542)
campaigns-loading = Chargement des campagnes…

# semantic i18n key (#2542)
campaigns-unavailable = Campagnes indisponibles

# semantic i18n key (#2542)
campaigns-email-filter = 📧 E-mail

# semantic i18n key (#2542)
campaigns-instagram-filter = 📸 Instagram

# semantic i18n key (#2542)
campaigns-facebook-filter = 📘 Facebook

# semantic i18n key (#2542)
campaigns-table-campaign = Campagne

# semantic i18n key (#2542)
campaigns-table-delivered = Livrés

# semantic i18n key (#2542)
campaigns-table-opened = Ouverts

# semantic i18n key (#2542)
campaigns-table-clicked = Cliqués

# semantic i18n key (#2542)
campaigns-table-replied = Répondus
campaigns-table-suppressed = Supprimés
campaigns-table-failed = Échecs
campaigns-table-pending = En attente
campaigns-table-queued = En file

# semantic i18n key (#2542)
campaigns-new-list = Nouvelle liste

# semantic i18n key (#2542)
campaigns-loading-lists = Chargement des listes...

# semantic i18n key (#2542)
campaigns-new-template = Nouveau modèle

# semantic i18n key (#2542)
campaigns-loading-templates = Chargement des modèles...

# semantic i18n key (#2542)
campaigns-publish-campaign-title = 🚀 Publier la campagne

# semantic i18n key (#2542)
campaigns-recipient-list = Liste des destinataires

# semantic i18n key (#2542)
campaigns-whatsapp-business = WhatsApp Business
campaigns-whatsapp-channels-unsupported = Les messages WhatsApp Business utilisent la liste de destinataires sélectionnée et le transport configuré. La publication dans les chaînes WhatsApp n’est pas prise en charge.

campaigns-instagram-feed-post =  📸 Instagram (publication du fil)

# semantic i18n key (#2542)
campaigns-publishing = Publication…

# semantic i18n key (#2542)
campaigns-publish-btn = 🚀 Publier
# #3078 — publish totals must name every counter, not only sent/failed.
campaigns-edit-title = Modifier la campagne
campaigns-create-title = Créer une campagne
campaigns-published-totals = Publié : { $sent } envoyés, { $failed } échecs, { $skipped } ignorés sur { $channels }.
campaigns-published-errors = Aucun fournisseur pour : { $channels }. Rien n'a été envoyé sur ces canaux.
campaigns-published-unavailable = Canal indisponible : { $channels }. Rien n'a été envoyé sur ces canaux. Configurez le transport de livraison et réessayez.

# semantic i18n key (#2542)
campaigns-ai-image-generator = 🖼 Générateur d'images IA

# semantic i18n key (#2542)
campaigns-prompt = Invite

# semantic i18n key (#2542)
campaigns-style = Style

# semantic i18n key (#2542)
campaigns-no-style = Sans style

# semantic i18n key (#2542)
campaigns-photorealistic = Photoréaliste

# semantic i18n key (#2542)
campaigns-minimalist = Minimaliste

# semantic i18n key (#2542)
campaigns-vibrant = Vibrant

# semantic i18n key (#2542)
campaigns-generating = Génération…

# semantic i18n key (#2542)
campaigns-generate-image-btn = 🖼 Générer

# semantic i18n key (#2542)
campaigns-ai-content-writer = ✨ Rédacteur de contenu IA

# semantic i18n key (#2542)
campaigns-goal = Objectif

# semantic i18n key (#2542)
campaigns-persuasive = Persuasif

# semantic i18n key (#2542)
campaigns-length = Longueur

# semantic i18n key (#2542)
campaigns-short = Court

# semantic i18n key (#2542)
campaigns-long = Long

# semantic i18n key (#2542)
campaigns-generating-with-ai = Génération avec l'IA…

# semantic i18n key (#2542)
campaigns-generate-btn = ✨ Générer

# semantic i18n key (#2542)
campaigns-list-name = Nom de la liste

# semantic i18n key (#2542)
campaigns-static = Statique

# semantic i18n key (#2542)
campaigns-dynamic-query-based = Dynamique (basée sur une requête)

# semantic i18n key (#2542)
campaigns-segment-query-optional = Requête de segment (facultatif)

# semantic i18n key (#2542)
campaigns-create-list = Créer une liste

# semantic i18n key (#2542)
hr-management-title = Gestion des RH

hr-dashboard-cycle = Cycle d’évaluation
hr-dashboard-source-updated = Données source mises à jour
hr-dashboard-on-leave = En congé
hr-sync-incomplete = Réponse incomplète du tableau de bord RH.
hr-cycle-unconfigured = Aucun cycle d’évaluation actif (non configuré)
hr-refreshed-label = Vérifié
hr-sync-denied-data = Accès refusé — affichage des dernières données autorisées.
hr-sync-denied = Accès refusé — les données RH nécessitent un rôle autorisé.
hr-sync-stale = Obsolète — l’actualisation a échoué ; affichage des dernières données chargées.
hr-sync-error = Indisponible — impossible de charger les données RH.
hr-sync-partial = Partiel — certaines données RH n’ont pas pu être chargées ; les totaux peuvent être incomplets.

# semantic i18n key (#2542)
hr-tab-recruitment = Recrutement

# semantic i18n key (#2542)
hr-tab-attendance = Présence

# semantic i18n key (#2542)
hr-tab-payroll = Paie

# semantic i18n key (#2542)
hr-tab-benefits = Avantages

# semantic i18n key (#2542)
hr-stat-headcount = Effectifs

# semantic i18n key (#2542)
hr-stat-on-leave-today = En congé aujourd'hui

# semantic i18n key (#2542)
hr-stat-open-requisitions = Postes ouverts

# semantic i18n key (#2542)
hr-stat-pending-reviews = Évaluations en attente

# semantic i18n key (#2542)
hr-stat-turnover-90d = Rotation (90 j)

# semantic i18n key (#2542)
hr-employee-directory = Répertoire des employés

# semantic i18n key (#2542)
hr-add-employee = Ajouter un employé

# semantic i18n key (#2542)
hr-filter-all-departments = Tous les départements

# semantic i18n key (#2542)
hr-dept-engineering = Ingénierie

# semantic i18n key (#2542)
hr-status-on-leave = En congé

# semantic i18n key (#2542)
hr-status-terminated = Résilié

# semantic i18n key (#2542)
hr-filter-all-locations = Tous les lieux

# semantic i18n key (#2542)
hr-location-remote = À distance

# semantic i18n key (#2542)
hr-field-hire-date = Date d'embauche

# semantic i18n key (#2542)
hr-field-employment-type = Type d'emploi

# semantic i18n key (#2542)
hr-employment-full-time = Temps plein

# semantic i18n key (#2542)
hr-employment-part-time = Temps partiel

# semantic i18n key (#2542)
hr-employment-contractor = Prestataire

# semantic i18n key (#2542)
hr-employment-intern = Stagiaire

# semantic i18n key (#2542)
hr-job-postings = Postes internes

# semantic i18n key (#2542)
hr-post-job = Ajouter un poste interne

# semantic i18n key (#2542)
hr-pipeline-overview = Vue d'ensemble du pipeline

# #4441 — internal vacancies and truthful pipeline states
hr-internal-vacancies = Postes internes
hr-add-internal-vacancy = Ajouter un poste interne
hr-internal-vacancies-empty = Aucun poste interne enregistré pour le moment.
hr-vacancies-unavailable = Impossible de charger les postes internes.
hr-vacancy-internal = Interne
hr-vacancy-candidates = { $count } candidats
hr-vacancy-view-details = Voir le poste : { $title }
hr-vacancy-opened = Ouvert : { $date }
hr-vacancy-opened-label = Date d'ouverture
hr-vacancy-status-open = Ouvert
hr-vacancy-status-closed = Clôturé
hr-vacancy-details = Détails du poste interne
hr-vacancy-visibility = Visibilité
hr-vacancy-public-posting = Publication publique
hr-vacancy-public-unavailable = Indisponible. Cet écran enregistre uniquement des postes internes ; aucune page publique n'existe.
hr-vacancy-applications = Parcours des candidatures
hr-vacancy-applications-unavailable = Indisponible. Les étapes de candidature ne sont pas stockées pour les postes internes ; les contacts importés et les décisions de revue ne comptent pas comme candidatures.
hr-internal-vacancy-note = Enregistré uniquement pour le suivi interne des RH. Aucune page publique ni notification externe n'est créée.
hr-vacancy-title-label = Intitulé du poste
hr-vacancy-select-department = Choisissez un département
hr-vacancy-title-required = Saisissez l'intitulé du poste.
hr-vacancy-department-required = Choisissez un département.
hr-save-internal-vacancy = Enregistrer le poste interne
hr-vacancy-saved = Poste interne enregistré.
hr-vacancy-save-failed = Impossible d'enregistrer le poste interne.
hr-vacancy-not-found = Les détails du poste sont indisponibles. Rechargez la liste.
hr-pipeline-applied = Candidatures
hr-pipeline-screening = Présélection
hr-pipeline-interview = Entretien
hr-pipeline-hired = Recrutés
hr-pipeline-unavailable-note = Les étapes de candidature ne sont pas stockées pour les postes internes. Les contacts importés et les décisions de revue ne sont pas comptés comme candidatures.
hr-pipeline-partial-note = Les étapes sans données stockées sont affichées comme indisponibles.
hr-pipeline-load-failed-note = Les totaux du parcours sont indisponibles car les données de recrutement n'ont pas pu être chargées.
hr-dept-hr = RH

# semantic i18n key (#2542)
hr-todays-attendance = Présence aujourd'hui

# semantic i18n key (#2542)
hr-col-employee = Employé

# semantic i18n key (#2542)
hr-col-clock-in = Arrivée

# semantic i18n key (#2542)
hr-col-clock-out = Départ

# semantic i18n key (#2542)
hr-col-hours = Heures

# semantic i18n key (#2542)
hr-department-summary = Résumé par département

# semantic i18n key (#2542)
hr-review-cycles = Cycles d'évaluation

# semantic i18n key (#2542)
hr-start-new-cycle = Démarrer un nouveau cycle

# semantic i18n key (#2542)
hr-goal-completion = Atteinte des objectifs

# semantic i18n key (#2542)
hr-payroll-runs = Exécutions de paie

# semantic i18n key (#2542)
hr-run-payroll = Exécuter la paie

# semantic i18n key (#2542)
hr-col-period = Période

# semantic i18n key (#2542)
hr-col-gross = Brut

# semantic i18n key (#2542)
hr-col-taxes = Taxes

# semantic i18n key (#2542)
hr-benefits-enrollment = Inscription aux avantages

# semantic i18n key (#2542)
hr-col-plan = Plan

# semantic i18n key (#2542)
hr-col-enrolled = Inscrits

# semantic i18n key (#2542)
hr-col-monthly-cost = Coût mensuel

# semantic i18n key (#2542)
hr-training-certifications = Formation et certifications

# semantic i18n key (#2542)
hr-add-course = + Ajouter un cours

# semantic i18n key (#2542)
hr-col-course = Cours

# semantic i18n key (#2542)
hr-col-duration = Durée

# semantic i18n key (#2542)
hr-col-assigned = Attribué

# semantic i18n key (#2542)
hr-analytics-title = Analytique RH

# semantic i18n key (#2542)
hr-report-headcount-by-department = Effectifs par département

# semantic i18n key (#2542)
hr-report-attrition-12m = Attrition (12 mois)

# semantic i18n key (#2542)
hr-report-time-to-hire = Délai d'embauche

# semantic i18n key (#2542)
hr-report-compensation-distribution = Répartition de la rémunération

# semantic i18n key (#2542)
templates-search-placeholder = Rechercher des modèles...
templates-name-placeholder = p. ex., E-mail de bienvenue
templates-subject-placeholder = p. ex., Bienvenue chez {{company}} !
templates-body-placeholder = Rédigez votre message ici. Utilisez {{contact.name}}, {{company}}, etc.
templates-ai-prompt-placeholder = Décrivez comment l'IA doit générer le contenu...

# semantic i18n key (#2542)
project-search-placeholder = Rechercher des projets...

# semantic i18n key (#2542)
docs-font-size-placeholder = 12 pt

# semantic i18n key (#2542)
hr-search-employees-placeholder = Rechercher des employés...
hr-manager-placeholder = Nom ou e-mail du responsable

# semantic i18n key (#2542)
dashboards-loading = Chargement des tableaux de bord

# semantic i18n key (#2542)
dashboards-query-results = Résultats de la requête
# semantic i18n key (#2542)
campaign-wizard-campaign-name-placeholder = Soldes de printemps 2026
campaign-wizard-ai-prompt-placeholder = Décrivez l’objectif de la campagne, le ton et l’offre principale…
campaigns-img-prompt-placeholder = ex. : Intérieur de café moderne, lumière chaude, produit sur table en bois, composition verticale 4:5 pour Instagram
campaigns-ai-goal-placeholder = ex. : Annoncer une réduction de 20 % pour les clients fidèles ce week-end
campaigns-ai-audience-placeholder = ex. : Clients existants de 25 à 40 ans intéressés par la technologie
campaigns-list-name-placeholder = ex. : Abonnés à la newsletter
campaigns-segment-query-placeholder = ex. : status = 'active' AND country = 'BR'
# semantic i18n key (#2542)
dashboards-width-placeholder = 4
dashboards-height-placeholder = 2
dashboards-x-axis-placeholder = date
dashboards-y-axis-placeholder = valeur
# semantic i18n key (#2542)
campaigns-list-name-required = Le nom de la liste est requis
campaigns-failed-save-list = Échec de l’enregistrement de la liste
campaigns-delete-list-confirm = Supprimer cette liste ?
campaigns-failed-delete-list = Échec de la suppression de la liste
campaigns-no-lists-yet = Aucune liste pour le moment — créez la première.
campaigns-members = membres
campaigns-failed-load-lists = Échec du chargement des listes
campaigns-template-name-required = Le nom du modèle est requis
campaigns-failed-save-template = Échec de l’enregistrement du modèle
campaigns-delete-template-confirm = Supprimer ce modèle ?
campaigns-failed-delete-template = Échec de la suppression du modèle
campaigns-no-templates-yet = Aucun modèle pour le moment — créez le premier.
campaigns-failed-load-templates = Échec du chargement des modèles
# semantic i18n key (#2542)
dashboards-widget-kpi-card = Carte KPI
dashboards-widget-map = Carte
dashboards-widget-embed = Intégrer
dashboards-widget-filter = Filtre
dashboards-widget-date-range = Plage de dates
# semantic i18n key (#2542)
sheet-formula-placeholder = Entrez une valeur ou une formule

# semantic i18n key (#2542)
slides-files = Fichiers

canvas-clear = Effacer le canevas

project-dependency-lag-days = Jours de décalage
project-critical-task = Critique
project-dependency-lag = Décalage { $days }

project-more-actions = Plus d’actions
project-action-details = Détails
project-view-label = Affichage
project-view-gantt = Gantt
project-view-timeline = Chronologie
project-view-list = Liste
project-view-board = Tableau
project-view-resources = Ressources
project-mobile-actions = Actions du projet

player-seek-back-10 = Reculer de 10 s
player-play-pause = Lecture/Pause
player-seek-forward-10 = Avancer de 10 s
player-loop = Boucle
viewer-zoom-in = Zoom avant
viewer-zoom-out = Zoom arrière
code-line-numbers = Numéros de ligne
code-word-wrap = Retour à la ligne

# Artifact download (#2542)
artifact-drawing-not-started = Le dessin n'a pas encore commencé.

# Shared app kit toasts (#2521)
app-kit-api-error = Erreur d'API
app-kit-download-complete = Téléchargement terminé
app-kit-download-failed = Échec du téléchargement

# ============================================================================
# Tasks quick-intent result card strings (#2838)
# ============================================================================
tasks-intent-processing = Traitement de votre demande...
tasks-intent-done = Terminé !
tasks-intent-open-app = Ouvrir l'application →
tasks-intent-task-id = ID de la tâche :
tasks-intent-error = Une erreur s'est produite
tasks-intent-failed = Échec du traitement de la réponse

docs-export-degraded = Exporté sans tableaux/graphiques : données source indisponibles ({count} ignorés)

# 3073 campaign approval gate
campaigns-col-approval = Approbation
campaigns-col-recipients = Destinataires
campaigns-approval-request = Demander une revue
campaigns-approval-approve = Approuver
campaigns-approval-reject = Refuser
campaigns-approval-none = Non demandé
campaigns-approval-pending = En attente de revue
campaigns-approval-approved = Approuvé
campaigns-approval-rejected = Refusé

# Campaign review actions (#3100)
campaigns-failed-request-review = Échec de la demande de révision: { $message }
campaigns-failed-record-approval = Échec de l'enregistrement de l'approbation: { $message }

slides-ai-stale-slide = La présentation ou la diapositive a changé. Vérifiez la sélection et réessayez.
slides-deck-prompt-label = Décrivez un diaporama
slides-deck-prompt-placeholder = ex. logistique portuaire, 6 diapositives
slides-deck-page-count-placeholder = Diapositives
slides-deck-audience-placeholder = ex. le conseil
slides-deck-generate = Générer
slides-deck-prompt-needed = Décrivez d'abord le diaporama.
slides-deck-generating = Génération du diaporama et de l'affiche…
slides-deck-generated = {count} diapositives générées.
slides-deck-generated-poster = Une affiche a aussi été créée.
slides-deck-error = Le diaporama n'a pas pu être généré.
slides-deck-refine-label = Modifier une diapositive
slides-deck-refine-placeholder = ex. transforme la diapositive 3 en graphique
slides-deck-refine-apply = Appliquer
slides-deck-refine-needed = Écrivez d'abord la commande de modification.
slides-deck-refining = Application de la modification…
slides-deck-refined = Modification appliquée : {action}
slides-deck-refine-error = La modification a été refusée.

# Slides AI notes proposal (#3845)
slides-ai-notes-review = Vérifier les notes de la diapositive {n}
slides-ai-notes-preview = Notes du présentateur proposées
slides-ai-notes-current = Notes actuelles
slides-ai-notes-empty = Aucune note actuelle
slides-ai-notes-apply = Appliquer
slides-ai-notes-discard = Ignorer
slides-ai-notes-undo = Annuler
slides-ai-notes-applying = Application des notes proposées…
slides-ai-notes-applied = Notes appliquées à la diapositive {n}.
slides-ai-notes-restoring = Restauration des notes précédentes…
slides-ai-notes-undone = Les notes précédentes ont été restaurées.
slides-ai-notes-failed = Impossible d'enregistrer les notes. Réessayez.

# XRM quote/order approval (#3077)
xrm-approve = Approuver
xrm-approved = Approuvé
xrm-approve-failed = Échec de l'approbation
xrm-recheck = Vérifier à nouveau
xrm-recheck-title = Approuvé sans facture. Vérifiez la facture.
xrm-quote-product = Produit
xrm-quote-no-product = Aucun produit du catalogue
sheet-delete-workbook = Supprimer le classeur
sheet-delete-confirm = Supprimer ce classeur pour tous ceux avec qui il est partagé ?
sheet-delete-done = Classeur supprimé
sheet-ai-close = Fermer l’assistant
sheet-ai-panel = Assistant de la feuille

# Sheet co-editing version cursor (#3208)
sheet-conflict-title = Cette cellule a changé pendant votre modification
sheet-conflict-body = { $cell } : { $actor } a enregistré « { $value } ». Votre modification n'a pas été appliquée.
sheet-conflict-empty = (vide)
sheet-conflict-someone = Un autre auteur
sheet-conflict-keep = Garder la mienne
sheet-conflict-take = Prendre la sienne
sheet-conflict-merge = Fusionner les deux
sheet-conflict-took-theirs = La valeur de l'autre auteur a été conservée.
sheet-conflict-resolved = Résolu — votre modification a été enregistrée.
sheet-conflict-unavailable = La cellule a changé ; rechargez avant de la modifier à nouveau.
sheet-conflict-peer-updated = Un autre auteur a enregistré cette cellule en premier — affichage de sa valeur
sheet-collab-reconciled = { $count } modification(s) manquée(s) synchronisée(s)

# Sheet recalculation report (#3309)
sheet-recalc-warning-title = Le recalcul s’est arrêté avant la fin
sheet-recalc-warning-body = Valeur précédente conservée dans { $count } cellule(s) : { $cells }.
sheet-recalc-warning-more = et { $count } de plus
sheet-recalc-warning-cap = Le plafond de recalcul a été atteint ; augmentez BOTSHEET_MAX_RECALC_CELLS pour les recalculer.
sheet-recalc-warning-cycle = { $count } d’entre elles forment un cycle de références et ne peuvent pas être calculées.
sheet-recalc-warning-dismiss = Ignorer
slides-deck-no-deck = Ouvrez ou créez une présentation avant d’affiner une diapositive.
slides-deck-prompt-refused = L’affinage a été refusé. Essayez une autre instruction.
slides-deck-read-retry = La présentation n’a pas pu être lue. Votre présentation actuelle n’a pas été modifiée — réessayez.
slides-deck-open-from-drive-retry = Le fichier n’a pas pu être ouvert depuis Drive. Votre présentation actuelle n’a pas été modifiée — réessayez.
slides-deck-rename-retry = La présentation n’a pas pu être renommée. Vos modifications ont été conservées — réessayez.
slides-retry-action = Réessayer
slides-save-not-persisted = Non enregistré — cette présentation n'a pas encore de copie sur le serveur. Vos modifications sont conservées ; réessayez.

# #3362 — audit fixes
project-load-failed = Impossible de charger le projet sélectionné.
project-tasks-load-failed = Impossible de charger les tâches de ce projet.
project-loading-tasks = Chargement des tâches…
project-loading-resources = Chargement des ressources…
project-not-loaded = Attendez la fin du chargement du projet, puis réessayez.

# #3357 — mobile layouts, contextual draft and denied-action feedback
hr-candidates = Candidats
hr-position = Poste
hr-queue-applications = Dossiers de candidature
hr-queue-review = Imports à vérifier
hr-queue-description = Seules les candidatures explicites apparaissent ici. Vérifiez séparément les imports non classés.
hr-queue-restricted = Accès administrateur RH requis
hr-open-profile = Ouvrir le profil
hr-none = Aucun dossier correspondant

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
campaigns-service-unavailable = Les campagnes sont indisponibles pour le moment. Rien n’a été envoyé.
# #4098 — monitor counts only measured activity; missing telemetry is explicit.
campaigns-metric-not-measured = Non mesuré
campaigns-totals-summary = { $count } campagnes
campaigns-totals-unmeasured = { $count } non mesurées — totaux partiels
campaigns-publish-failed = Échec de la publication : { $error }
dashboards-state-denied = Vous n’avez pas accès aux tableaux de bord.
dashboards-state-unavailable = Les tableaux de bord sont indisponibles pour le moment.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
templates-channel-bot = Bot
templates-new = Nouveau modèle

# #3444 — actionable candidate review queue
hr-candidate-queue-title = Choisir une file
hr-review-keyboard-hint = Ouvrez le panneau de révision d'un enregistrement pour le faire avancer vers un poste, le mettre en attente, le rejeter ou le marquer comme non lié. Un motif est obligatoire et la décision enregistre le réviseur et l'heure.
hr-review-disposition = Décision
hr-review-state-advance = Avancé
hr-review-state-hold = En attente
hr-review-state-reject = Rejeté
hr-review-state-unrelated = Non lié
hr-review-state-none = À réviser
hr-review-state-application = Candidature
hr-review-open = Réviser la décision
hr-review-change = Modifier la décision
hr-review-vacancy = Poste
hr-review-reason = Motif
hr-review-reason-placeholder = Pourquoi cette décision ?
hr-review-save = Enregistrer la révision
hr-review-none-vacancy = Aucun poste
hr-review-unknown-actor = Réviseur inconnu
hr-review-restricted = Les états de révision ne sont pas disponibles (accès RH requis).
hr-review-reason-required = Ajoutez un motif avant d'enregistrer.
hr-review-vacancy-required = Choisissez un poste pour faire avancer ce candidat.
hr-review-saved = Révision enregistrée.
hr-review-failed = Impossible d'enregistrer la révision.

# #3376 — Message Templates moved into Campaigns.
templates-edit = Modifier le modèle
templates-save-changes = Enregistrer les modifications
templates-use-in-campaign = Utiliser dans une campagne
templates-loading = Chargement des modèles…
templates-load-failed = Impossible de charger les modèles de message. Vérifiez la connexion et réessayez.
templates-no-match = Aucun modèle ne correspond à ce filtre ou à cette recherche.
templates-clear-search-hint = Effacez la recherche ou choisissez un autre canal.
templates-name-required = Le nom du modèle est requis
templates-saving = Enregistrement…
templates-save-failed = Impossible d’enregistrer le modèle : { $reason }
templates-delete-failed = Impossible de supprimer le modèle : { $reason }
templates-delete-confirm = Supprimer ce modèle ?
templates-copy-suffix = (Copie)
templates-duplicate-failed = Impossible de dupliquer le modèle : { $reason }
templates-invalid-json = Fichier JSON non valide
templates-import-failed = Impossible d’importer le fichier : { $reason }
templates-body-label = Corps
templates-variable-hint = Utilisez {{variable}} pour personnaliser
templates-unnamed = Sans nom
templates-moved-to-campaigns = Les modèles de message ont été déplacés vers Campagnes.
templates-open-in-campaigns = Ouvrir dans Campagnes
templates-channel-email = E-mail
templates-channel-whatsapp = WhatsApp
templates-channel-social = Social
templates-empty-catalog = Aucun modèle de message pour l’instant — créez le premier.
templates-unknown-variable = [variable]

# #3614 — aperçu de l'impact avant qu'une modification de modèle n'atteigne les messages planifiés.
templates-impact-title = Messages planifiés concernés
templates-impact-summary = { $count } message(s) planifié(s) font encore référence à ce modèle. Ils conservent leur contenu épinglé jusqu'à ce que vous l'épingliez à nouveau.
templates-impact-checking = Vérification des messages planifiés concernés…
templates-impact-failed = Impossible de vérifier les messages planifiés concernés : { $reason }
templates-impact-confirm = Enregistrer et réépingler { $count } message(s)
templates-impact-cancel = Continuer la modification
templates-impact-unscheduled = Aucune date d'envoi
templates-impact-status = Statut
templates-impact-channel = Canal
templates-impact-scheduled-for = Planifié pour
templates-impact-preview-note = Aperçu uniquement — rien n'est envoyé ni mis en file d'attente.
templates-impact-old = Envoie actuellement
templates-impact-proposed = Proposé
templates-impact-pinned = Contenu épinglé { $version }
templates-impact-untracked = Aucun contenu épinglé
templates-impact-changed = Variables modifiées : { $vars }
templates-impact-missing = Variables non mappées : { $vars }
templates-impact-approval = L'approbation n'est pas renouvelée : le contenu proposé n'est pas couvert par l'approbation existante.
templates-impact-back-to-campaign = Retour à la campagne
campaigns-template-draft-kept = Retour à { $campaign }. Le brouillon du modèle est conservé.
campaigns-template-draft-restored = Brouillon non enregistré du modèle { $template } restauré.

# #3593 — noms de tableau, nombre de résultats et sens du tri
table-result-count = { $count } résultats
table-result-count-one = 1 résultat
table-no-results = Aucun résultat
table-sort-ascending = Trié par { $column }, croissant
table-sort-descending = Trié par { $column }, décroissant

# #3504-#3509 — paragraph preview, filmstrip, paper actions, task move, KR panel, project status
project-status-panel-title = Project status
project-blockers-none = No blocked tasks.
project-next-milestone = Next milestone
project-no-date = No date
project-no-milestone = No upcoming milestone.
project-linked-tasks = Linked tasks
project-no-linked-tasks = No tasks are linked by a dependency yet.
project-blockers = Blockers
project-status-counts = {open} open · {done} complete · {total} total
project-complete-preview-title = Open tasks before completing
project-complete-preview-hint = These tasks are still open. Completing the project does not close them.
project-complete-no-open = No open tasks.
project-complete-apply = Mark complete
project-status-cancelled = Status change cancelled. Nothing was saved.
project-status-saving = Saving the new status…
project-status-saved = Status saved. Reloading the project…
project-status-rejected = The status change was rejected: {error}. The project and its tasks are unchanged.
slides-delete-confirm = Supprimer cette présentation ?
slides-deleted = Présentation supprimée
slides-delete-failed = Échec de la suppression : {error}

# #3474 — campaign audience, validation and contextual Chat.
campaigns-audience-title = Audience
campaigns-audience-all = Tous les contacts éligibles
campaigns-audience-all-source = Tous les contacts
campaigns-audience-eligible = éligibles
campaigns-audience-suppressed = exclus par consentement
campaigns-audience-sample = Aperçu des destinataires
campaigns-audience-pick-list = Choisissez une liste pour calculer les exclusions avec précision.
campaigns-audience-calculating = Calcul de l’audience…
campaigns-audience-ready = Éligibilité recalculée : {eligible} éligibles, {excluded} exclus.
campaigns-audience-denied = Non autorisé à prévisualiser cette audience. La planification reste bloquée.
campaigns-audience-unavailable = L’aperçu de l’audience est indisponible. La planification reste bloquée jusqu’à son retour.
campaigns-audience-load-failed = Les listes sont indisponibles. Les comptes ne peuvent pas être affichés.
campaigns-audience-no-matches = Aucun destinataire éligible ne correspond à cette audience.
campaigns-audience-ready-frequency = Éligibilité recalculée : {eligible} éligibles, {held} retenus par la limite de fréquence, {excluded} exclus.
campaigns-frequency-title = Fréquence de contact
campaigns-frequency-hint = Compte les livraisons qualifiantes entre campagnes dans la fenêtre glissante. L’aperçu ne réserve aucun envoi.
campaigns-frequency-enable = Appliquer une limite glissante de contact
campaigns-frequency-legend = Politique glissante
campaigns-frequency-limit = Messages par contact
campaigns-frequency-window = Fenêtre glissante (jours)
campaigns-frequency-eligible = éligibles
campaigns-frequency-held = retenus par la fréquence
campaigns-frequency-suppressed = exclus par consentement
campaigns-frequency-sample = Contacts retenus par la limite de fréquence
campaigns-frequency-calculating = Nouveau calcul des livraisons récentes…
campaigns-frequency-stale = L’éligibilité de fréquence est obsolète. Recalculez avant de planifier.
campaigns-frequency-unavailable = Les comptes de fréquence n’ont pas pu être calculés. La planification reste bloquée jusqu’à leur retour.
campaigns-frequency-ready = {eligible} éligibles, {held} retenus par la limite de fréquence, {suppressed} exclus par consentement.
campaigns-frequency-next = Le prochain contact devient éligible à {time}.
campaigns-frequency-none-next = Aucun contact retenu n’a de nouvelle éligibilité.
campaigns-frequency-none-held = Tous les contacts correspondants restent dans la limite.
campaigns-frequency-held-item = {name} — retenu par la fréquence ({exposure} sur {limit}), de nouveau éligible à {time}.
campaigns-frequency-roster = {matched} correspondants, {eligible} éligibles après la limite de fréquence.
campaigns-frequency-validation-stale = L’éligibilité de fréquence est obsolète. Recalculez avant de planifier.
campaigns-validation-content = Ajoutez le contenu du message avant de planifier.
campaigns-validation-denied = Aperçu de l’audience refusé ; la planification est interdite.
campaigns-validation-unavailable = L’éligibilité n’a pas pu être vérifiée ; la planification est interdite.
campaigns-validation-approval = L’approbation est obsolète pour cette révision.
campaigns-validation-name = Donnez un nom à la campagne avant d’enregistrer.
campaigns-approval-stale = Cette révision ne correspond plus à l’approbation enregistrée. Demandez une nouvelle revue avant de planifier.
campaigns-approval-already = Cette campagne a déjà été approuvée.
campaigns-approval-delivery = L’envoi a commencé. L’approbation ne peut plus être modifiée.
campaigns-approval-draft = Seuls les brouillons peuvent être soumis à révision.
campaigns-approval-empty = Aucun destinataire admissible. Vérifiez l’audience avant de demander une révision.
campaigns-approval-ended = La révision n’est plus en attente. Consultez la dernière décision.
campaigns-approval-changed = La campagne a changé. Consultez la dernière version avant de réessayer.
campaigns-chat-question = Expliquez les exclusions et proposez un objet plus clair.
campaigns-chat-save-first = Enregistrez la campagne une fois pour que Chat reçoive une référence de révision.
campaigns-chat-campaign = Campagne
campaigns-chat-audience = Audience : {eligible} éligibles, {excluded} exclus par consentement.
campaigns-saving = Enregistrement…
campaigns-save-failed = Impossible d’enregistrer la campagne : {message}. Votre brouillon est conservé.
campaigns-load-failed = Cette campagne n’a pas pu être chargée. Le brouillon est inchangé.
campaigns-run-confirm = Exécuter cette campagne maintenant ?
campaigns-run-started = La campagne est en cours d’exécution.
campaigns-run-failed = Impossible de démarrer la campagne : {message}.
campaigns-publish-desc = Diffusion de {name} ({channel}). Test et envoi réel restent séparés.
campaigns-no-lists = Aucune liste
campaigns-lists-error = Listes indisponibles
campaigns-pick-list = Choisissez une liste de destinataires.
campaigns-pick-channel = Choisissez au moins un canal.
campaigns-live-ack = Il s’agit d’un envoi réel, pas d’un test.
campaigns-live-note = L’aperçu de l’éditeur est la seule surface de test ; publier envoie à la liste sélectionnée.
campaigns-live-ack-required = Confirmez qu’il s’agit d’un envoi réel avant de publier.
campaigns-review-requested = Revue demandée.
campaigns-approval-recorded = Décision d’approbation enregistrée.
campaigns-delete-confirm = Supprimer définitivement cette campagne ?
campaigns-deleted = Campagne supprimée.
campaigns-delete-failed = Impossible de supprimer la campagne : {message}
campaigns-list-created = Liste créée.
campaigns-list-deleted = Liste supprimée.
campaigns-delete-list-hint = Confirmez depuis le bureau.
campaigns-preview-subject-empty = Objet non défini
campaigns-preview-message-empty = Votre message apparaîtra ici
campaigns-preview-caption-empty = Votre légende apparaîtra ici
campaigns-preview-post-empty = Votre publication apparaîtra ici
campaigns-preview-sms-empty = Votre SMS apparaîtra ici
campaigns-preview-brand = @votre.marque
campaigns-preview-page = Votre page
campaigns-preview-generated-image = Image générée
campaigns-sms-chars = caractères
campaigns-sms-split = caractères — sera divisé

# #3509 — project blockers contextual chat
project-blockers-chat = Summarize the blockers for this milestone
project-blockers-context = Project {project} · milestone {milestone}
project-blockers-question = Summarize the blockers for this milestone. Use only this project and its tasks.
project-blockers-placeholder = Ask about the blockers in this project
project-blockers-stale = The project changed. Select the milestone again; the draft was not created.
project-blockers-no-milestone = Select a milestone before summarizing its blockers.
campaigns-image-need-prompt = Décrivez d’abord l’image.
campaigns-image-applied = Image générée — elle est appliquée automatiquement à l’aperçu {channel}.
campaigns-image-regenerate-prompt = Nouveau prompt pour cette image (régénérer) ?
campaigns-ai-need-input = Décrivez d’abord l’objectif et l’audience.
campaigns-ai-draft-ready = Brouillon IA prêt — vérifiez l’objet et le corps, puis enregistrez.
campaigns-instagram-scheduled = Campagne Instagram planifiée (pipeline de contenu IA).
campaigns-instagram-failed = Échec de la campagne Instagram : {message}

# #3480 — live variable preview in message templates.
templates-live-preview = Aperçu en direct
templates-sample-values = Valeurs synthétiques — rien n'est envoyé
templates-insert-at-caret = Insérer au curseur
templates-ask = Demander pourquoi
templates-ask-question = Proposez une version plus courte en conservant toutes les variables.
templates-unresolved = Champs non résolus : {fields}
templates-missing-count = {count} non résolus
templates-dirty = Modifications non enregistrées
templates-revision = Révision {revision}
templates-preview-empty = Rien à prévisualiser pour l'instant.
templates-context-revision = Révision : {revision}
templates-context-unresolved = Champs non résolus : {fields}
templates-context-body = Corps actuel : {body}
templates-access = Vous n'avez plus accès à ce modèle.
templates-import-title = Importer

# Missing keys restored from the UI fallbacks (#i18n gate)
campaigns-delete-list-title = Delete list?
collab-undo-worksheet = Worksheet { $index }
collab-undo-cell = that cell
collab-undo-element = element
collab-undo-slide = Slide { $index }
collab-undo-present = present
collab-undo-deleted = deleted
collab-undo-element-change = Element change
sheet-open-failed-kept = Le classeur précédent reste ouvert et n'a pas été modifié. Réessayez d'ouvrir le fichier demandé.
sheet-pivot-table = Tableau croisé dynamique
sheet-pivot-stale-sheet = Ce tableau croisé dynamique appartient à une autre feuille. Fermez-le et rouvrez-le.
sheet-ai-stale-workbook = Cette demande d'IA appartient à un autre classeur. Fermez et rouvrez l'assistant.
sheet-ai-change-range = Changer la plage
sheet-ai-range-use = Utiliser la plage
sheet-ai-range-cancel = Annuler la sélection
sheet-ai-select-cells = Sélectionnez les cellules…
sheet-ai-range-updated = Cible de l’IA mise à jour : {range}
sheet-ai-range-invalid = Saisissez une plage valide, par exemple B2:D8.
sheet-ai-waiting = En attente de l’assistant…
sheet-ai-cancel-request = Annuler la demande
sheet-ai-request-cancelled = Demande annulée.
sheet-ai-offline = L’assistant est injoignable. Vérifiez la connexion et réessayez.
sheet-ai-request-error = L’assistant n’a pas pu répondre. Réessayez la demande.
sheet-ai-invalid-proposal = La proposition de l'assistant n'a pas pu être lue.
sheet-ai-unsupported = L'assistant a proposé une modification que ce dialogue ne peut pas appliquer.
sheet-ai-discarded = Proposition ignorée.
sheet-ai-undone = Modification annulée.
sheet-ai-undo-failed = Impossible d'annuler la modification. Réessayez.
sheet-ai-apply-failed = La modification n'a pas été enregistrée. Réessayez.
sheet-ai-applied = Modification appliquée.
sheet-ai-applying = Application de la modification proposée…
sheet-ai-stale-preview = La cellule a changé pendant l'attente. Actualisez la proposition avant de l'appliquer.
sheet-ai-empty-cell = (vide)
sheet-ai-refresh-proposal = Actualiser la proposition
sheet-ai-discard = Ignorer
sheet-ai-proposal = Modification proposée

# Worksheet rename and cell-note dialogs (#3794)
sheet-tab-rename-title = Rename worksheet
sheet-tab-rename-prompt = Worksheet name
sheet-tab-rename-action = Rename
sheet-tab-rename-empty = Enter a worksheet name.
sheet-tab-rename-duplicate = A worksheet with that name already exists.
sheet-tab-rename-error = The worksheet could not be renamed. Try again.
sheet-tab-rename-offline = You are offline. The worksheet was not renamed.
sheet-note-add = Add note
sheet-note-edit = Edit note
sheet-note-clear = Clear note
sheet-note-clear-error = The note could not be cleared. Try again.
sheet-note-comment = Note
sheet-note-empty = No note on this cell.
sheet-note-error = The note could not be saved. Try again.
sheet-note-offline = You are offline. The note was not saved.
sheet-note-prompt = Note text
sheet-note-save = Save note
sheet-note-dialog-title = Note on { $ref }
sheet-panel-back = Retour à la feuille
docs-ai-prompt-required = Écrivez une instruction avant de demander à l’IA.
sheet-cell-update-failed = Impossible de mettre à jour {cell}. La valeur précédente a été conservée.
sheet-cell-update-queued = {cell} n’a pas encore été enregistré — la modification est en attente de la prochaine connexion.
sheet-cell-update-stale = Impossible de mettre à jour {cell}. Le classeur a changé entre-temps ; la valeur précédente a été conservée.

# #3745 — inclusive task duration and the computed schedule values
project-days-value = { $days } j
project-analysis-title = Analyse du calendrier
project-analysis-late-start = Début au plus tard
project-analysis-late-finish = Fin au plus tard
project-analysis-total-float = Marge totale
project-analysis-free-float = Marge libre
project-analysis-elapsed-span = Durée totale
open-chat = Ouvrir le chat
preview-recent-title = Aperçus récents
entity-chat-suggestions-loading = Préparation des suggestions…
entity-chat-suggestions-unavailable = Suggestions indisponibles — utilisez Ouvrir le chat ou écrivez votre propre question.
entity-chat-suggestions-ready = Suggestions
mail-inline-completion = Suggérer les mots suivants
entity-chat-contextual-title = Demander à propos de {app}
entity-chat-open-conversation = Ouvrir le chat
entity-chat-context-label = Contexte utilisé pour cette question
entity-chat-suggestions = Suggestions
mail-inline-insert = Insérer la suggestion
vision-copied = Copié dans le presse-papiers
vision-copy-all = Tout copier
vision-copy-empty = Sélectionnez d'abord du texte
vision-copy-failed = Impossible de copier le texte
vision-copy-selection = Copier la sélection
vision-mode-unavailable = Ce mode n'est pas encore disponible ; utilisez Lire le texte.
vision-recognized-text = Texte reconnu
vision-revert-text = Rétablir
vision-text-reverted = Texte rétabli

vision-word-review-heading = Vérifier les mots incertains
vision-word-review-threshold = Vérifier les mots sous {percent} % de confiance
vision-word-review-threshold-explanation = Seuls les mots notés par le moteur sous ce seuil sont mis en file. Une note absente n'est jamais traitée comme zéro.
vision-word-review-remaining = {count} à vérifier
vision-word-review-done = Plus aucun mot incertain dans cette exécution.
vision-word-review-current = Texte actuel
vision-word-review-original = Texte d'origine
vision-word-review-position = Mot {position} sur {total}
vision-word-review-confidence = Note du moteur : {percent} %
vision-word-review-location = Zone source : gauche {left} %, haut {top} %, largeur {width} %, hauteur {height} %
vision-word-review-no-region = Aucune zone source n'a été enregistrée pour ce mot.
vision-word-review-next = Mot incertain suivant
vision-word-review-keep = Conserver l'original
vision-word-review-correct = Corriger
vision-word-review-undo = Annuler
vision-word-review-redo = Rétablir
vision-word-review-unscored-heading = Mots sans note
vision-word-review-unscored-hint = Ces mots n'ont pas de note du moteur ; ils ne sont donc pas classés. Sélectionnez-en un et vérifiez-le sur la source.
vision-word-review-no-score = Sans note
vision-word-review-trail-heading = Historique des corrections
vision-word-review-trail-count = {count} corrigés
vision-word-review-select = Vérifier ce mot
video-image-to-video-check-status = Vérifier l'état
video-image-to-video-job-restored = Un clip précédent est toujours disponible. Utilisez Vérifier l'état pour le lire.
video-image-to-video-new-clip = Créer un autre clip
video-image-to-video-status-error = Impossible de vérifier ce clip pour l'instant. Réessayez.
vibe-git-no-files-selected = Sélectionnez au moins un fichier avant de valider.
plugins-find-placeholder = Nom ou commande
plugins-find-label = Rechercher un plugin ou une commande
plugins-find-empty = Aucun plugin ou commande installé ne correspond à cette recherche.
o365-empty-folder-title = Le dossier est vide
editor-save-verify-failed = Impossible de vérifier la dernière version du fichier. Aucune modification n'a été écrite.
editor-save-ahead = Enregistré. Des modifications plus récentes restent non enregistrées.
editor-save-project-changed = Le projet actif a changé pendant l’enregistrement. Votre brouillon est conservé.
editor-save-buffer-invalid = Ce fichier n’est plus ouvert pour l’enregistrement. Votre brouillon est conservé.
vibe-deploy-start-failed = Le démarrage du déploiement a échoué pour
vibe-deploy-error = Erreur de déploiement pour
vibe-db-no-table = aucune table sélectionnée
video-image-to-video-history-no-match = Aucun clip terminé ne correspond à cette recherche.
video-image-to-video-history-search = Rechercher un clip terminé
video-image-to-video-history-search-placeholder = Rechercher un modèle ou un prompt
video-image-to-video-history-unknown = Clip animé
video-image-to-video-selection-expired = Le modèle précédent n'est plus disponible. Choisissez un nouveau modèle.
video-image-to-video-history-empty = Aucun clip n'a encore été généré.
video-image-to-video-history-error = Impossible de charger les clips récents. Réessayez.
video-image-to-video-history-failed = Ce clip n'est pas disponible.
video-image-to-video-history-loading = Chargement des clips récents…

# #3799 — Sheet task dialogs: rename worksheet and cell note.
sheet-tab-rename-description = Renommer « { $name } » dans « { $sheet } ». Les cellules, notes et la mise en forme sont conservées.
sheet-tab-rename-field = Nom de la feuille
sheet-tab-rename-hint = Jusqu'à 31 caractères. Les noms doivent être uniques dans ce classeur.
sheet-tab-rename-too-long = Utilisez 31 caractères ou moins.
sheet-tab-rename-duplicate-name = Une feuille nommée « { $name } » existe déjà.
sheet-note-description = La note est attachée à { $ref } et visible par toutes les personnes pouvant ouvrir ce classeur.
sheet-note-field = Note
sheet-note-hint = Restez bref. Utilisez Effacer la note dans le menu de la cellule pour la supprimer.
sheet-note-required = Saisissez une note ou utilisez Effacer la note pour la supprimer.

# #4109 — HR review progress: participant roster, private drafts and agreed follow-ups.

hr-review-progress-title = Progression des évaluations
hr-review-progress-hint = Ouvrez une personne pour lire les preuves datées, ajouter votre contribution et convenir des suivis.
hr-review-roster-title = Liste des évaluations
hr-review-loading = Chargement des évaluations…
hr-review-load-error = Impossible de charger les évaluations.
hr-review-retry = Réessayer
hr-review-count = {done} sur {total} évaluations terminées
hr-review-empty-cycle = Aucun cycle d’évaluation actif. Lancez un cycle pour ouvrir la liste.
hr-review-empty-roster = Aucun employé n’est encore inscrit à ce cycle.
hr-review-stage-self = Auto-évaluation
hr-review-stage-manager = Évaluation du manager
hr-review-stage-revision = Révision demandée
hr-review-stage-completed = Terminée
hr-review-pending-you = En attente de votre contribution
hr-review-employee-id = ID de l’employé
hr-review-reviewer = Évaluateur
hr-review-reviewer-change = Changer d’évaluateur
hr-review-private-restricted = Les notes privées ne sont visibles que par l’employé et l’évaluateur désigné.
hr-review-dated-evidence = Preuves datées
hr-review-evidence-empty = Aucune preuve enregistrée pour l’instant.
hr-review-employee-input = Contribution de l’employé
hr-review-employee-input-hint = Ce brouillon reste privé jusqu’à ce que vous le partagiez.
hr-review-manager-feedback = Retour du manager
hr-review-manager-feedback-hint = Partagez le retour pour que l’employé puisse le lire.
hr-review-private-draft = Brouillon privé
hr-review-shared = Partagé
hr-review-not-shared = Pas encore partagé
hr-review-share = Partager avec l’évaluateur
hr-review-share-feedback = Partager le retour avec l’employé
hr-review-save-draft = Enregistrer le brouillon
hr-review-save-feedback = Enregistrer le retour
hr-review-acknowledge = Accuser réception
hr-review-agree = D’accord
hr-review-disagree = Pas d’accord
hr-review-agreement-separate = Accuser réception ne signifie pas être d’accord.
hr-review-acknowledged = Réception confirmée le {date}
hr-review-followups = Objectifs de suivi convenus
hr-review-followup-title = Objectif de suivi
hr-review-followup-owner = Responsable
hr-review-followup-due = Échéance
hr-review-followup-add = Ajouter un suivi
hr-review-followup-empty = Aucun suivi convenu pour l’instant.
hr-review-followup-required = Un suivi nécessite un objectif, un responsable et une date.
hr-review-followup-open = Ouvert
hr-review-followup-done = Terminé
hr-review-followup-reopen = Rouvrir
hr-review-followup-owned-by = Responsable : {owner}
hr-review-followup-due-on = Échéance : {date}
hr-review-request-revision = Demander une révision
hr-review-finalize = Finaliser l’évaluation
hr-review-stale = Cette évaluation a changé ailleurs. Votre texte est conservé.
hr-review-interrupted = Enregistrement interrompu — votre texte est toujours là.
hr-review-resume = Reprendre l’enregistrement
hr-review-actions-error = L’action d’évaluation n’a pas pu être enregistrée.

# CI i18n remediation
editor-background-conflict = This file has a pending version conflict
editor-recovery-title = RECOVERY
editor-compare-more = Show more
editor-compare-no-changes = No changes
editor-compare-page = Page
editor-conflict-postponed = Conflict postponed
editor-conflict-recheck = Recheck conflict
editor-draft-available = Draft available
editor-draft-base-revision = Base revision
editor-draft-discard = Discard draft
editor-draft-restore = Restore draft
editor-draft-restored = Draft restored
editor-draft-server-changed = The server file changed
editor-draft-unavailable = Draft unavailable

project-load-conflict = { $resource } le { $date } : capacité { $capacity }, alloué { $allocated }, dépassement { $excess }. Tâches contributrices : { $tasks }.
project-load-incomplete = La charge des ressources est incomplète. Les décisions nécessitant des données complètes sont désactivées.
project-load-last-good = Dernière vue complète : { $date }
project-import-unsaved = L'importation n'a pas été enregistrée de façon durable. Le plan actuel est inchangé.
project-import-revision-title = Importation de planning
project-import-compare-help = Choisissez de créer un nouveau projet ou de comparer ce fichier au projet actuel par lignée du plan et UID source.
project-import-as-new = Importer comme nouveau
project-import-compare = Comparer au projet actuel
project-import-preview-loading = Comparaison du planning…
project-import-preview-failed = Impossible de comparer le planning : {error}
project-import-preview-new-title = Aperçu du nouveau projet
project-import-preview-dates = Dates du projet : {start} – {finish}
project-import-preview-counts = {tasks} tâches · {resources} ressources · {assignments} affectations · {calendars} calendriers
project-import-preview-create = Créer le projet
project-import-preview-hierarchy-detail = UID parent {parent} · niveau {level}
project-import-preview-milestone-detail = Jalon
project-import-preview-unsupported = Champs non pris en charge
project-import-lineage-verified = Lignée du plan source vérifiée
project-import-lineage-uncertain = Impossible de vérifier la lignée du plan source
project-import-lineage-mismatch = Plan source différent — importer comme nouveau
project-import-changes-summary = Ajoutés {added} · déplacés {moved} · modifiés {changed} · supprimés {deleted} · en conflit {conflicting}
project-import-already-applied = Cette révision est déjà appliquée ; l'appliquer à nouveau ne crée pas une autre révision.
project-import-duplicate-uids = UID source en double
project-import-unresolved-references = Références non résolues
project-import-entity = Entité
project-import-source-uid = UID source
project-import-row = Ligne
project-import-details = Détails
project-import-change-added = Ajouté
project-import-change-moved = Déplacé
project-import-change-changed = Modifié
project-import-change-deleted = Supprimé
project-import-change-conflicting = En conflit
project-import-change-unchanged = Inchangé
project-import-pending-decisions = Décisions requises
project-import-choose-decision = Choisissez une décision…
project-import-apply-revision = Appliquer la révision
project-import-decision-required = Choisissez une décision pour chaque ligne en conflit ou non résolue avant d'appliquer.
project-import-applied = Révision {revision} appliquée comme une seule modification durable.
project-import-decision-accept-uncertain-lineage = Comparer quand même par UID source
project-import-decision-import-as-new = Importer comme nouveau projet
project-import-decision-skip-duplicates = Ignorer les UID en double suivants
project-import-decision-keep-local = Conserver les avancements locaux
project-import-decision-use-incoming = Utiliser les avancements entrants
project-import-decision-remove = Supprimer le travail approuvé
project-import-decision-keep = Conserver le travail approuvé

# #4278 / #4279 / #4281 — baselines, actuals, earned value and engineering views
project-view-variance = Variance
project-view-earned-value = Earned Value
project-command-bar = Project commands
project-presets-label = Engineering view
project-preset-entry = Entry
project-preset-tracking = Tracking Gantt
project-preset-variance = Variance
project-preset-resource-usage = Resource Usage
project-reset-default = Reset to default
project-task-commands = Task commands
project-cmd-insert = Insert
project-cmd-indent = Indent
project-cmd-outdent = Outdent
project-cmd-link = Link
project-cmd-unlink = Unlink
project-cmd-undo = Undo
project-cmd-redo = Redo
project-tracking-toolbar = Baseline and actuals
project-status-date = Status date
project-baseline-slot = Baseline slot
project-save-baseline = Save approved baseline
project-reschedule-remaining = Move remaining work
project-handover-report = Handover report
project-import-csv = Open
project-col-id = ID
project-col-indicators = Indicators
project-col-mode = Task mode
project-col-wbs = WBS
project-col-start = Start
project-col-finish = Finish
project-col-predecessors = Predecessors
project-col-resources = Resource names
project-select-to-view-variance = Select a project with an approved baseline to view variance
project-select-to-view-earned-value = Select a project to view earned value
project-task-mode-manual = Manual
project-task-mode-auto = Auto scheduled
project-expand-summary = Expand summary
project-collapse-summary = Collapse summary
project-physical-short = phys
project-work-short = work
project-indicator-milestone = Milestone
project-indicator-baseline = Baselined
project-indicator-actual = Actuals recorded
project-indicator-error = Cell error
project-predecessor-parse-error = Use expressions like 7FS+2d or 12SS-4h.
project-predecessor-row-missing = Predecessor row { $id } does not exist.
project-predecessor-duplicate = Predecessor { $id } is listed more than once.
project-predecessor-cycle = That dependency creates a cycle.
project-predecessor-self = A task cannot depend on itself.
project-impact-preview = Preview: finish { $before } → { $after }; { $changed } critical milestone(s) changed.
project-impact-span = Span { $before }d → { $after }d.
project-impact-saved = Saved — { $finish }.
project-duration-invalid = Duration must be a whole number of working days.
project-progress-invalid = Progress must be between 0 and 100.
project-date-invalid = Enter a date as YYYY-MM-DD.
project-date-order = Finish cannot be before start.
project-task-update-failed = Could not save the task change.
project-tasks-label = tasks
project-new-task-name = New task
project-task-inserted = Task inserted.
project-indent-first = The first row cannot be indented.
project-indent-done = Task indented.
project-outdent-done = Task outdented.
project-link-needs-predecessor = Select a task with a previous row to link.
project-undo-failed = Could not undo the change.
project-undo-done = Undo applied as one operation.
project-undo-empty = Nothing to undo.
project-redo-empty = Nothing to redo.
project-baseline-empty = empty
project-baseline-bar-label = Baseline { $slot } r{ $revision }: { $start } → { $end }
project-gantt-bar-aria = { $name }, { $start } to { $finish }, { $percent }% complete
project-status-line-label = Status date { $date }
project-loading-variance = Loading variance…
project-variance-unavailable = Approve a baseline before comparing variance.
project-tracking-variance-title = Tracking variance
project-baseline-summary = Approved baseline { $slot } ({ $name }) revision { $revision } · approved by { $approver } · status date { $status }
project-original-task-count = Original task count (baseline): { $count }
project-current-task-count = Current task count: { $count }
project-total-finish-variance = Finish variance
project-total-work-variance = Work variance
project-total-cost-variance = Cost variance
project-working-days = working days
project-overdue-milestones = Overdue milestones
project-baseline-start = Baseline start
project-baseline-finish = Baseline finish
project-working-day-delta = Working-day delta
project-work-delta = Work delta
project-cost-delta = Cost delta
project-accountable-owner = Accountable owner
project-variance-reason = Approval reason: { $reason }
project-metric-undefined = Undefined
project-evc-chart-label = Cumulative planned and actual cost by reporting period ({ $currency })
project-evc-legend = Planned value / earned value / actual cost
project-evc-revision = Project revision { $revision } · Reporting date { $date }
project-evc-measures-label = Performance measures for Goals
project-evc-goal-key-result = Goal key result ID
project-evc-export-snapshot = Export snapshot
project-evc-exporting = Exporting reporting snapshot…
project-evc-exported = Reporting snapshot exported.
project-evc-export-failed = Could not export the reporting snapshot: { $error }
project-evc-publish-goals = Publish selected to Goals
project-evc-publishing = Publishing selected measures…
project-evc-published = Published { $count } measure(s) at project revision { $revision }, reporting date { $date }.
project-evc-publish-failed = Could not publish measures.
project-evc-select-measure = Select at least one performance measure.
project-evc-published-title = Published measures
project-evc-no-publications = No measures have been published to Goals yet.
project-evc-missing-inputs = Missing inputs
project-evc-work-intervals = Work intervals
project-evc-published-measure = Measure
project-evc-published-value = Value
project-evc-published-unit = Unit
project-evc-published-revision = Project revision
project-evc-published-date = Reporting date
project-evc-published-baseline = Baseline revision
project-loading-earned-value = Loading earned value…
project-earned-value-unavailable = Earned value is unavailable for this project.
project-earned-value-title = Earned value report
project-evc-source = Status date { $status } · Approved baseline { $slot } r{ $revision } · Currency { $currency } · Method { $method }
project-evc-missing-baseline = No approved baseline is available; planned value and baseline-based figures are incomplete.
project-evc-bac = Budget at completion
project-evc-pv = Planned value
project-evc-ev = Earned value
project-evc-ac = Actual cost
project-evc-sv = Schedule variance (cost units)
project-evc-cv = Cost variance
project-evc-spi = Schedule performance index
project-evc-cpi = Cost performance index
project-evc-eac = Estimate at completion (constant CPI)
project-evc-etc = Estimate to complete
project-evc-vac = Variance at completion
project-calendar-delay = Calendar delay
project-source-completeness = Source completeness
project-report-warnings = Warnings
project-report-no-warnings = No warnings.
project-evc-packages-title = WBS packages (aggregate amounts)
project-package = Package
project-evc-detail-title = Task, resource and accrual drill-down
project-actual-work = Actual work
project-fixed-cost-accrual = Fixed cost accrual
project-resources-and-rates = Resources / rates
project-save-baseline-title = Save approved baseline: { $slot }
project-save-baseline-hint = Capturing a baseline records a dated, approved revision. Rescheduling later will not overwrite it.
project-baseline-author = Author
project-baseline-reason = Reason
project-baseline-approver = Approved by
project-save-baseline-confirm = Approve and save baseline
project-baseline-fields-required = Enter a reason and an approver to save the baseline.
project-baseline-saving = Saving approved baseline…
project-baseline-save-failed = Could not save the baseline.
project-baseline-saved = Baseline { $slot } revision { $revision } saved.
project-reschedule-title = Move remaining work
project-reschedule-hint = Incomplete work moves to the target working day. Actual work and approved baselines are preserved.
project-move-remaining-to = Move remaining work to
project-reschedule-confirm = Move remaining work
project-status-date-required = Set a status date first.
project-reschedule-saving = Moving remaining work…
project-reschedule-failed = Could not move remaining work.
project-reschedule-done = Moved remaining work on { $count } task(s).
project-handover-exported = Handover report exported for { $slot }.
project-handover-failed = Could not export the handover report: { $error }
project-reset-default-done = Default Entry split view restored.
project-status-date-failed = Could not set the status date.
project-status-date-saved = Status date set to { $date }.
project-edit-conflict = Le projet a été modifié ailleurs. Votre brouillon est conservé ; rechargez avant d’enregistrer.
project-edit-conflict-revisions = Révision attendue { $expected }, révision actuelle { $current }.
project-predecessor-conflict = La dépendance entre en conflit avec une contrainte ou une échéance de la tâche.
project-row-label = Ligne { $row }
project-redo-done = Rétablissement appliqué.
project-paste-done = { $rows } ligne(s) collée(s).
project-zoom-day = Jour
project-gantt-week-label = Sem. { $date }
project-gantt-quarter-label = T{ $quarter } { $year }
project-gantt-keyboard-hint = Alt+Gauche/Droite déplace la barre ; Entrée sélectionne la tâche.

# #4287 — saisie de planification de Projet en langage naturel
project-intake-open = Monter un planning avec l’IA
project-intake-short = IA
project-intake-title = Monter un planning avec l’IA
project-intake-hint = Décrivez le projet en langage naturel. Le planificateur crée un brouillon modifiable ; rien n’est validé dans Projet, les affectations ou les notifications avant votre publication.
project-intake-suggestions-label = Exemples de demande
project-intake-example-schedule = Créer un planning
project-intake-example-schedule-prompt = Monte un planning de développement d’un avion commercial avec 200 ingénieurs en 36 mois.
project-intake-example-allocate = Affecter une équipe
project-intake-example-allocate-prompt = Affectez l’équipe par rôle et montrez qui est surchargé.
project-intake-example-delay = Expliquer un retard
project-intake-example-delay-prompt = Expliquez le retard du projet et ce qui bloque l’échéance.
project-intake-example-compare = Comparer une échéance révisée
project-intake-example-compare-prompt = Comparez l’échéance révisée à la prévision actuelle et montrez l’écart.
project-intake-brief-label = Résumé du projet
project-intake-brief-placeholder = Exemple : Monte un planning de développement d’un avion commercial avec 200 ingénieurs en 36 mois.
project-intake-submit = Créer le brouillon
project-intake-manual = Continuer manuellement avec ce résumé
project-intake-drafts = Brouillons
project-intake-resume = Reprendre
project-intake-no-drafts = Aucun brouillon de planification pour l’instant.
project-intake-nothing-committed = La saisie ne crée aucune ligne Projet, affectation ou notification.
project-intake-constraints = Contraintes connues
project-intake-name = Nom du brouillon
project-intake-start-date = Date de début
project-intake-target-finish = Date de fin
project-intake-horizon = Horizon (mois)
project-intake-headcount = Plafond d’effectif
project-intake-budget = Budget
project-intake-currency = Devise
project-intake-calendar = Calendrier du site
project-intake-calendar-none = Calendrier standard
project-intake-calendar-site = Calendrier du site
project-intake-save-constraints = Enregistrer les contraintes
project-intake-roster = Équipe
project-intake-roster-count = { $count } membre(s) dans l’équipe
project-intake-roster-missing = Aucune équipe fournie : planifiez par rôle ; les affectations nominatives sont indisponibles.
project-intake-missing-title = Ce que le planificateur doit encore vérifier
project-intake-no-missing = Aucun manque ne change le résultat.
project-intake-assumptions = Hypothèses et limites
project-intake-tasks = Tâches du brouillon
project-intake-followup = Suivi ou modification
project-intake-followup-placeholder = Ajoutez une contrainte ou affinez le brouillon sans le valider.
project-intake-send = Mettre à jour le brouillon
project-intake-cancel = Annuler le brouillon
project-intake-question-label = Demander sans modifier le plan
project-intake-question-placeholder = Qui est surchargé ?
project-intake-ask = Demander
project-intake-status = État du brouillon
project-intake-cancelled = Brouillon annulé. Rien n’a été validé dans Projet.
project-intake-loading = Chargement du brouillon…
project-intake-saving = Mise à jour du brouillon…
project-intake-asking = Vérification du brouillon…
project-intake-error = Impossible de mettre à jour le brouillon de planification.
project-intake-unavailable = La planification est indisponible. Votre résumé est conservé ; continuez manuellement.
project-intake-disabled = L’automatisation est désactivée. Votre résumé est conservé ; continuez manuellement.
project-intake-viewer = Les permissions de lecture sont en lecture seule. Votre résumé est conservé ; continuez manuellement.
project-intake-conflict = Le projet ou le brouillon a changé. Rechargez le brouillon et réessayez.
project-intake-question-readonly = Réponse en lecture seule ; le plan n’a pas été modifié.
project-intake-suggest-schedule = Monter un planning avec l’IA
project-intake-suggest-allocate = Affecter une équipe
project-intake-suggest-delay = Expliquer un retard
project-intake-suggest-deadline = Comparer une échéance révisée
project-intake-suggest-overloaded = Qui est surchargé ?
project-intake-suggest-missing = Montrer ce qui manque avant publication

# #4278 — actuals entry, baseline revision comparison and export loss decision
project-record-actuals = Saisir les réalisés
project-actuals-title = Saisir les réalisés : { $task }
project-actuals-hint = Saisissez l’avancement réel, le travail restant et les heures réelles par période. Les valeurs incohérentes sont signalées avant l’enregistrement.
project-actuals-task = Tâche
project-actuals-status-date = Date d’état
project-actuals-start = Début réel
project-actuals-finish = Fin réelle
project-actuals-remaining-duration = Durée restante (jours)
project-actuals-remaining-work = Travail restant (heures)
project-actuals-physical = Pourcentage physique terminé
project-actuals-percent-work = Pourcentage de travail terminé
project-actuals-percent-complete = Pourcentage terminé
project-actuals-work = Travail réel par période (une ligne : AAAA-MM-JJ=heures)
project-actuals-work-placeholder = 2026-03-02=8
project-actuals-work-invalid = La ligne { $line } du travail réel doit être au format AAAA-MM-JJ=heures.
project-actuals-number-invalid = { $field } doit être un nombre.
project-actuals-select-task = Sélectionnez d’abord un projet avec une tâche.
project-actuals-saving = Enregistrement des réalisés…
project-actuals-saved = Réalisés enregistrés pour { $task }.
project-actuals-failed = Impossible d’enregistrer les réalisés.
project-actuals-confirm = Enregistrer les réalisés
project-baseline-compare-title = Comparaison des révisions de référence
project-baseline-compare-summary = Précédente r{ $previous } ({ $previousApprover }) → dernière r{ $latest } ({ $latestApprover })
project-baseline-compare-changed = { $count } tâche(s) modifiée(s) entre les révisions
project-baseline-compare-none = Aucune valeur de tâche n’a changé entre les deux révisions.
project-baseline-compare-work = Travail
project-baseline-compare-cost = Coût
project-export-csv-loss = Ce format ne peut pas conserver les références approuvées ni les champs de suivi. Lignes concernées : { $rows }
project-export-csv-ack = Exporter quand même le CSV réduit
project-total-baseline-work = Travail de référence
project-total-forecast-work = Travail prévu

# #4276 — task scheduling, constraints and Task Inspector
project-schedule-direction = Sens de planification
project-schedule-direction-forward = Depuis le début du projet
project-schedule-direction-backward = Depuis la fin du projet
project-schedule-direction-failed = Impossible de modifier le sens de planification : { $error }
project-task-inspector = Inspecteur de tâche
project-task-scheduling = Planification
project-task-constraint = Contrainte
project-task-constraint-date = Date de contrainte
project-task-deadline = Échéance
project-task-scheduling-save = Enregistrer la planification
project-task-scheduling-saving = Enregistrement de la planification…
project-task-scheduling-saved = Planification enregistrée.
project-task-scheduling-failed = Impossible d'enregistrer la planification : { $error }
project-schedule-rules-ack = Je comprends ces règles de planification
project-schedule-rules-confirm = Vérifiez et confirmez les règles de planification avant d'appliquer cette modification.
project-constraint-asap = Dès que possible
project-constraint-alap = Le plus tard possible
project-constraint-snet = Début au plus tôt le
project-constraint-snlt = Début au plus tard le
project-constraint-fnet = Fin au plus tôt le
project-constraint-fnlt = Fin au plus tard le
project-constraint-mso = Doit commencer le
project-constraint-mfo = Doit se terminer le
project-link-fs = Fin → Début
project-link-ss = Début → Début
project-link-ff = Fin → Fin
project-link-sf = Début → Fin
project-dependency-state-upcoming = À venir
project-dependency-state-satisfied = Satisfaite
project-dependency-state-blocking = Bloquante
project-conflict-cycle = Cycle de dépendances
project-conflict-constraint = Conflit de contrainte
project-conflict-start-no-later = Le début dépasse la contrainte de début au plus tard
project-conflict-finish-no-later = La fin dépasse la contrainte de fin au plus tard
project-conflict-deadline = Échéance dépassée
project-conflict-negative-float = Marge négative
project-conflict-constraint-date-missing = Date de contrainte manquante
project-conflict-manual-constraint = Une tâche manuelle ignore la contrainte
project-conflict-manual-link = Une tâche manuelle ignore le lien
project-conflict-project-finish = Conflit de fin de projet
project-conflict-generic = Conflit de planification
project-analysis-negative-float = Marge négative
project-inspector-no-conflicts = Aucun conflit de planification.
project-inspector-none = Aucun prédécesseur déterminant
project-inspector-delays = Retardé par cette tâche
project-inspector-no-milestones = Aucun jalon en aval.
project-inspector-driving-predecessor = Prédécesseur déterminant
project-inspector-restriction = Restriction déterminante
project-inspector-calendar = Calendrier déterminant
project-inspector-remaining-float = Marge restante
project-inspector-dates = Début / fin planifiés
project-inspector-conflicts = Conflits
project-inspector-dependencies = États des dépendances
project-inspector-downstream-milestones = Impact sur les jalons en aval
project-task-calendar-task = Calendrier de tâche { $uid }
project-task-calendar-project = Calendrier du projet

project-accelerate-action = Simulate earlier delivery
project-accelerate-months = Months earlier
project-accelerate-title = Earlier delivery scenario
project-accelerate-select-project = Select a project to simulate earlier delivery.
project-accelerate-loading = Simulating earlier delivery…
project-accelerate-unavailable = Simulation unavailable: { $error }
project-accelerate-stale = The preview was discarded because the project changed.
project-accelerate-move-staff = { $task }: { $from } → { $to } ({ $hours }h)
project-accelerate-move-date = { $task }: { $from } → { $to }
project-accelerate-pin = Pin package
project-accelerate-pinned = Pinned: { $tasks }
project-accelerate-goal-line = { $title }: { $baseline } → { $projected }
project-accelerate-gap = Residual gap: { $days } working days (~{ $months } months)
project-accelerate-driving-path = Driving path
project-accelerate-bottleneck = Bottleneck
project-accelerate-peak-load = Peak load
project-accelerate-before = before
project-accelerate-cost-delta = Cost delta
project-accelerate-roster = Roster: { $count } existing people, no headcount increase
project-accelerate-moves = People moved / package changes
project-accelerate-risks = Residual risks
project-accelerate-assumptions = Evidence and assumptions
project-accelerate-goals = Linked Goals milestones
project-accelerate-compare = Compare in Tracking Gantt
project-accelerate-why = Why not earlier?
project-accelerate-approve = Approve selected revision
project-accelerate-reject-all = Reject all alternatives
project-accelerate-revision = Bound to revision { $revision }
project-accelerate-month-rule = Month-end rule: { $rule }
project-accelerate-original = Current finish
project-accelerate-requested = Requested finish
project-accelerate-feasible = Target feasible
project-accelerate-infeasible = Target infeasible
project-accelerate-baseline = Approved baseline
project-accelerate-earliest = Earliest legal finish: { $date }
project-accelerate-controlling = Controlling activities
project-accelerate-approve-required = Explicit approval is required before any change is saved.
project-accelerate-no-candidates = No legal alternative meets the requested date.
project-accelerate-compare-status = Showing { $candidate } against the unchanged plan in Tracking Gantt.
project-accelerate-no-gap = The requested date is already feasible within the existing roster.
project-accelerate-approve-confirm = Apply the selected alternative to the project? The original baseline and actuals are preserved.
project-accelerate-saving = Saving approved revision…
project-accelerate-approve-failed = Could not approve the selected alternative.
project-accelerate-approved = Approved and applied to revision { $revision }.
project-accelerate-rejected = All proposed alternatives rejected; the unchanged plan is kept.

# #4291 — generated Project plan review and exactly-once publication
project-planning-actions = Actions
project-planning-add-recipient = Add recipient
project-planning-approved-revision = Approving revision { $revision }
project-planning-approve-publish = Approuver et publier
project-planning-assignments = Assignments
project-planning-assumptions = Assumptions
project-planning-before-after = Before { $beforeFinish } / { $beforeCost } → after { $afterFinish } / { $afterCost }
project-planning-binding = Bound to project { $project }, source revision { $source }, availability snapshot { $snapshot }
project-planning-booked = Booked (h)
project-planning-cancel = Cancel draft
project-planning-cancelled = Draft cancelled; nothing was published.
project-planning-capacity = Capacity (h)
project-planning-change-counts = +{ $added } added · -{ $removed } removed · ~{ $changed } changed
project-planning-change-summary = Change summary
project-planning-committed-ids = Committed tasks: { $tasks } · assignments: { $assignments } · resources: { $resources }
project-planning-committed-list = Committed IDs
project-planning-confirm-external = I have separate authorization to send external communications
project-planning-confirm-review = I reviewed the changed proposal and its conflicting rows.
project-planning-conflicts = The plan changed and needs review before publishing:
project-planning-cost-detail = Partial: { $unrated }h unrated, { $unstaffed }h unstaffed
project-planning-critical-path = Critical path
project-planning-dates = Dates
project-planning-dates-affected = Dates affected
project-planning-dates-value = { $start } → { $finish } (target { $target })
project-planning-downstream = Downstream actions
project-planning-draft-meta = Draft revision { $revision } · { $status }
project-planning-edit-failed = Could not update the row: { $error }
project-planning-edit-saved = Plan draft updated.
project-planning-effort = Effort range (h)
project-planning-empty = No generated plan drafts to review.
project-planning-empty-rows = No rows.
project-planning-estimate-cost = Estimated cost
project-planning-estimate-work = Estimated work
project-planning-existing-project = Existing project { $id }
project-planning-export = Export capabilities
project-planning-gantt = Gantt
project-planning-goal-id = Goal ID
project-planning-goal-link = Goal { $goal } (milestone { $milestone })
project-planning-goal-required = Enter a Goal ID for every selected milestone link.
project-planning-goals-links = Goals links
project-planning-goals-preview = Selected milestone links: { $count }. Publishing never accepts a gate, changes a KPI or replaces an approved target.
project-planning-hours = Hours
project-planning-load-failed = Could not load the plan draft.
project-planning-loading = Loading plan draft…
project-planning-locked = Locked
project-planning-milestones = Dated milestones
project-planning-missing = Missing evidence and invalid inputs
project-planning-mpp-label = Native MPP: { $state }
project-planning-new-project = New project
project-planning-no-assumptions = No assumptions recorded.
project-planning-no-overloads = No capacity overloads.
project-planning-notification-queued = Queued after publication.
project-planning-notifications = Optional notifications
project-planning-open = Review plan
project-planning-open-project = Open project
project-planning-overload = Overload (h)
project-planning-overloads = Overloads
project-planning-people = People
project-planning-picker-title = Generated plan drafts
project-planning-pinned = Pinned
project-planning-preview-only = Preview only; not queued.
project-planning-project = Project
project-planning-published = Published revision { $revision } to project { $project }.
project-planning-publish-failed = Could not publish the plan: { $error }
project-planning-publish-progress = Publishing plan…
project-planning-recipient-email = Email
project-planning-recipient-message = Message
project-planning-recipient-name = Name
project-planning-recipient-preview = Preview recipients and content
project-planning-reconciliation = Reconciliation: { $state }
project-planning-remaining = Remaining (h)
project-planning-rerun-done = Selected packages rerun.
project-planning-rerun-failed = Could not rerun packages: { $error }
project-planning-rerun-hint = Selected packages rerun; pinned decisions stay locked.
project-planning-rerun-selected = Rerun selected packages
project-planning-resource = Resource
project-planning-resource-usage = Resource Usage
project-planning-retry-done = Downstream work retried without recreating the project.
project-planning-retry-downstream = Retry failed downstream work
project-planning-role = Role
project-planning-row-error = Row { $row }: { $message }
project-planning-scope = Scope
project-planning-select-goal = Link milestone { $name } to Goal
project-planning-shortfall = Shortfall: { $days } working day(s)
project-planning-supported = supported
project-planning-title = Plan review
project-planning-unfilled = Unfilled roles
project-planning-units = Units
project-planning-unsupported = unsupported
project-planning-week = Week
project-planning-xml-label = Project XML (.xml): { $state }
project-link-filtered = Cette tâche ou jalon est masqué par les filtres actuels.
project-link-archived = Cette tâche ou jalon est archivé.
project-link-removed = Cette tâche ou jalon ne fait plus partie de ce projet.
project-link-inaccessible = Vous ne pouvez pas ouvrir cette tâche ou ce jalon.

# #4442 — publication des postes, formulaire de candidature et sitemap.

## Contrôles de publication RH
hr-vacancy-public-page = Page publique
hr-vacancy-publish = Publier la page publique
hr-vacancy-update-public = Mettre à jour la page publique
hr-vacancy-withdraw-public = Retirer la page publique
hr-vacancy-publish-title = Publier un poste public
hr-vacancy-edit-public-title = Modifier le poste public
hr-vacancy-public-state = Page publique
hr-vacancy-public-published = Page publique publiée
hr-vacancy-public-closed = Retirée du site public
hr-vacancy-public-internal = Interne uniquement — aucune page publique
hr-vacancy-public-create-hint = Publiez ce poste uniquement lorsque vous êtes prêt à l'afficher sur la page carrières publique.
hr-vacancy-public-url = URL publique
hr-vacancy-public-open = Ouvrir la page publique
hr-vacancy-public-saved = Page publique enregistrée.
hr-vacancy-public-save-failed = Impossible d'enregistrer la page publique.
hr-vacancy-public-withdrawn = Page publique retirée. Les nouvelles candidatures sont fermées.
hr-vacancy-public-withdraw-failed = Impossible de retirer la page publique.
hr-vacancy-public-withdraw-confirm = Retirer cette page publique ? Les nouvelles candidatures cesseront immédiatement.
hr-vacancy-employer-label = Employeur
hr-vacancy-description-label = Description
hr-vacancy-duties-label = Missions
hr-vacancy-location-label = Lieu
hr-vacancy-work-mode-label = Organisation du travail
hr-vacancy-work-mode-onsite = Sur site
hr-vacancy-work-mode-hybrid = Hybride
hr-vacancy-work-mode-remote = À distance
hr-vacancy-employment-type-label = Type de contrat
hr-vacancy-employment-temporary = Temporaire
hr-vacancy-language-label = Langue de la page publique
hr-vacancy-deadline-label = Date limite de candidature
hr-vacancy-deadline-hint = Facultatif. Les candidatures s'arrêtent après cette date.
hr-vacancy-employer-required = Indiquez le nom de l'employeur.
hr-vacancy-description-required = Indiquez une description.
hr-vacancy-duties-required = Indiquez les missions.
hr-vacancy-location-required = Indiquez un lieu ou choisissez à distance.
hr-vacancy-publish-note = La publication crée une page publique. Les notes RH internes restent privées.
hr-vacancy-internal-note-public = Enregistré comme poste interne. Aucune page publique n'est créée avant votre publication explicite.
hr-vacancy-applications-title = Candidatures
hr-vacancy-applications-count = { $count } candidatures
hr-vacancy-applications-empty = Aucune candidature reçue pour le moment.
hr-vacancy-applications-restricted = Les candidatures nécessitent un accès administrateur RH.
hr-vacancy-applications-load-failed = Impossible de charger les candidatures.
hr-vacancy-applications-derived-note = Les compteurs proviennent des candidatures enregistrées pour ce poste. Les étapes présélection, entretien et recrutement ne sont pas stockées.
hr-vacancy-applications-col-name = Candidat
hr-vacancy-applications-col-email = E-mail
hr-vacancy-applications-col-date = Reçue

## Pages carrières publiques
hr-careers-open-positions = Postes ouverts
hr-careers-list-description = Postes ouverts disponibles dans cette organisation.
hr-careers-list-empty-note = Aucun poste publié pour cette organisation.
hr-careers-no-openings = Aucun poste ouvert pour le moment.
hr-careers-back = Tous les postes ouverts
hr-careers-employer = Employeur
hr-careers-department = Département
hr-careers-location = Lieu
hr-careers-location-remote = À distance
hr-careers-work-mode = Organisation du travail
hr-careers-work-mode-onsite = Sur site
hr-careers-work-mode-hybrid = Hybride
hr-careers-work-mode-remote = À distance
hr-careers-employment-type = Type de contrat
hr-careers-employment-full-time = Temps plein
hr-careers-employment-part-time = Temps partiel
hr-careers-employment-contractor = Prestataire
hr-careers-employment-intern = Stagiaire
hr-careers-employment-temporary = Temporaire
hr-careers-posted = Publié le
hr-careers-deadline = Candidater avant le
hr-careers-about = À propos du poste
hr-careers-duties = Missions
hr-careers-apply-title = Candidater à ce poste
hr-careers-contact-hint = Nous utilisons vos coordonnées uniquement pour examiner et répondre à cette candidature.
hr-careers-privacy = Votre nom, e-mail, téléphone et message sont stockés uniquement pour ce poste et visibles uniquement par les relecteurs RH autorisés.
hr-careers-label-name = Nom complet
hr-careers-label-email = E-mail
hr-careers-label-phone-optional = Téléphone (facultatif)
hr-careers-label-message-optional = Lettre de motivation (facultative)
hr-careers-form-errors = Veuillez corriger les champs indiqués.
hr-careers-submit = Envoyer la candidature
hr-careers-confirmation = Merci — votre candidature a été reçue.
hr-careers-confirmation-note = Vous pouvez fermer cette page. Nous vous contacterons avec les coordonnées fournies.
hr-careers-closed-title = Poste fermé
hr-careers-closed-message = Ce poste n'accepte plus de candidatures.
hr-careers-not-found-title = Poste introuvable
hr-careers-not-found-message = Ce poste n'existe pas ou n'est pas disponible.
hr-careers-rate-limited-title = Trop de requêtes
hr-careers-rate-limited-message = Veuillez patienter avant de renvoyer.
hr-careers-unavailable-title = Temporairement indisponible
hr-careers-unavailable-message = La page carrières n'a pas pu être chargée pour le moment.
hr-careers-error-name = Indiquez votre nom complet.
hr-careers-error-email = Indiquez une adresse e-mail valide.
hr-careers-error-phone = Indiquez un numéro de téléphone valide.
hr-careers-error-message = La lettre de motivation est trop longue.
hr-careers-error-long = Ce champ est trop long.

# Missing user-facing strings added for UI coverage
editor-shared-leave-recovery = Quittez l’édition partagée avant de restaurer un brouillon local.
project-intake-summary = { $tasks } tâche(s), fin prévue { $finish }, révision { $revision }
slides-files-new = Nouvelle présentation
slides-open-device = Ouvrir depuis l’appareil
slides-open-drive = Ouvrir depuis Drive
slides-open-recent = Récents
slides-files-actions = Actions de présentation
slides-files-search-label = Rechercher des présentations
slides-files-search-placeholder = Rechercher des présentations
slides-files-empty-recent = Aucune présentation récente.
slides-files-browse = Parcourir
slides-files-empty = Aucune présentation pour l’instant. Créez-en une ou ouvrez un fichier PowerPoint depuis cet appareil ou Drive.
slides-files-permission = Connectez-vous pour voir vos présentations.
slides-files-unavailable = Les présentations sont indisponibles pour le moment. Vérifiez votre connexion et réessayez.
slides-files-read-failure = Impossible de lire la liste des présentations. Réessayez.
slides-file-last-opened-unknown = inconnu
slides-file-meta = Source : Drive · Dernière ouverture : {when} · Emplacement : Mon Drive
slides-file-actions-menu = Actions de fichier
slides-files-search-empty = Aucune présentation ne correspond à votre recherche.
slides-drive-loading = Chargement des fichiers depuis Drive…
slides-drive-empty = Aucun fichier PowerPoint dans Drive.
slides-drive-file-meta = Drive · {location}
slides-zoom-reset = 100%
slides-filmstrip-save-order = Enregistrer l’ordre
campaigns-action-pause = Pause
campaigns-action-download-eml = Télécharger l’EML
campaigns-eml-unavailable = Aucun instantané EML n’est enregistré pour cette campagne.
campaigns-action-resume = Reprendre
campaigns-action-stop = Arrêter
campaigns-add-recipients = Ajouter des destinataires
campaigns-add-recipients-prompt = Ajoutez des e-mails de destinataires séparés par des virgules ou des lignes
campaigns-add-recipients-empty = Saisissez au moins une adresse e-mail.
campaigns-recipients-added = {added} destinataires ajoutés ; {skipped} doublons ignorés.
campaigns-add-recipients-failed = Impossible d’ajouter des destinataires : {message}
campaigns-add-recipients-invalid = Ces adresses e-mail ne sont pas valides : {list}
campaigns-control-failed = Impossible de mettre à jour la campagne : {message}
campaigns-paused = Campagne en pause.
campaigns-resumed = Campagne reprise.
campaigns-stopped = Campagne arrêtée.
campaigns-control-done = Campagne mise à jour.
project-import-preview-source-kind = Type de source
project-import-preview-schedule-precision = Précision du planning
project-import-preview-save-status = État d’enregistrement interne
project-import-preview-output-filename = Nom du fichier de sortie
project-import-preview-affected-tasks = Tâches concernées prévues
project-import-preview-blocked = Cette révision ne peut pas être appliquée
project-import-restore-action = Restaurer la révision précédente
project-import-restored = Révision précédente restaurée en tant que révision {revision}.
project-import-preview-stale = L’aperçu est obsolète. Prévisualisez à nouveau la révision avant de l’appliquer.
project-import-approval-required = Prévisualisez à nouveau la révision pour obtenir une approbation à jour avant de l’appliquer.
docs-comment = Commentaire
docs-compare-failed = Échec de la comparaison : {error}
docs-compare-ids-required = Les deux identifiants de document sont requis.
docs-compare-no-differences = Aucune différence trouvée.
docs-compare-running = Comparaison…
docs-export-replacements = Remplacements appliqués : {count}
docs-open-from-drive-failed = Échec de l’ouverture depuis Drive : {error}
docs-opened-from-drive = Ouvert depuis Drive
docs-page-count = {count} page(s)
docs-status-offline = hors ligne
docs-status-online = en ligne
docs-word-count = {count} mot(s)
sheet-advanced-ranges = Actions avancées
sheet-ai-assistant = Assistant IA
sheet-array-formulas = Formules matricielles
sheet-bold = Gras
sheet-charts = Graphiques
sheet-comments = Commentaires
sheet-conditional-format = Mise en forme conditionnelle
sheet-custom-format = Format numérique personnalisé
sheet-data-validation = Validation des données
sheet-external-links = Liens externes
sheet-find-replace = Rechercher et remplacer
sheet-insert-chart = Insérer un graphique
sheet-invalid-value = Valeur non valide
sheet-italic = Italique
sheet-loading = Chargement...
sheet-merge-cells = Fusionner les cellules
sheet-merge-refresh-failed = Impossible d’actualiser la feuille après la fusion
sheet-my-sheets = Mes feuilles
sheet-named-ranges = Plages nommées
sheet-new = + Nouveau
sheet-none = Aucune feuille pour le moment. Créez-en une pour commencer.
sheet-panel-load-error = Erreur lors du chargement du panneau.
sheet-print = Imprimer
sheet-protection = Protection
sheet-sheets-count = {count} feuille(s)
sheet-sidebar-load-error = Erreur lors du chargement des feuilles.
sheet-sidebar-load-first = Chargez d’abord une feuille.
sheet-strikethrough = Barré
sheet-tab-add = Nouvelle feuille de calcul
sheet-tab-confirm-delete = Supprimer la feuille {name} ?
sheet-tab-delete = Supprimer la feuille
sheet-underline = Souligné
sheet-untitled = Feuille de calcul sans titre
sheet-validations = Validations
slides-save-failed = Échec de l’enregistrement : {error}
slides-saving = Enregistrement…
tasks-status-awaiting = En attente
tasks-status-blocked = Bloqué
tasks-status-complete = Terminé
tasks-status-paused = En pause
tasks-status-running = En cours
slides-ai-failed = Impossible de générer les diapositives. Réessayez.
slides-ai-generating = Génération des diapositives…
slides-ai-prompt-required = Décrivez la présentation avant de continuer.
slides-input-destination = la présentation de diapositives
slides-default-title = Présentation sans titre
slides-opened = Présentation ouverte
slides-deck-not-found = Présentation introuvable
slides-open-file = Le fichier
slides-open-permission = Connectez-vous pour ouvrir { $file }. Votre présentation actuelle n’a pas été modifiée.
slides-open-too-large = { $file } est trop volumineux pour être importé. Votre présentation actuelle n’a pas été modifiée.
slides-open-drive-missing = { $file } est introuvable dans Drive. Votre présentation actuelle n’a pas été modifiée.
slides-open-offline = Vous semblez être hors ligne. { $file } n’a pas été ouvert et votre présentation actuelle n’a pas été modifiée — réessayez une fois connecté.
slides-open-invalid = { $file } n’a pas pu être ouvert. Il est peut-être endommagé, protégé par mot de passe ou ne s’agit pas d’un fichier de présentation pris en charge. Votre présentation actuelle n’a pas été modifiée.
slides-open-temporary = { $file } ne peut pas être ouvert pour le moment. Votre présentation actuelle n’a pas été modifiée — réessayez.
slides-open-failed = { $file } n’a pas pu être ouvert. Votre présentation actuelle n’a pas été modifiée.
slides-open-unsupported = { $file } n’est pas un fichier de présentation pris en charge. Choisissez un fichier .pptx.
slides-open-cancelled = Ouverture annulée — votre présentation actuelle a été conservée.
slides-open-importing = Importation de { $file }…
slides-opened-from-drive = Ouvert depuis Drive

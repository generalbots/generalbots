# =============================================================================
# General Bots — fr — espace de traduction (#3096)
#
# English is the source of truth: botlib/locales/en/translation.ftl owns the
# keys; this file only translates them, never invents one.
# =============================================================================

# -----------------------------------------------------------------------------
# Structure
# -----------------------------------------------------------------------------
translation-title = Traduction
translation-subtitle = Traduisez un document, relisez chaque segment et approuvez une version.
translation-refresh = Actualiser
translation-new-draft = Nouveau brouillon
translation-review = Relecture
translation-drafts = Brouillons
translation-drafts-empty = Aucun brouillon pour l'instant.
translation-segments = Segments
translation-segments-empty = Ce brouillon n'a aucun segment.
translation-segments-count = Segments : { $count }
translation-review-empty = Commencez un brouillon ou choisissez-en un dans la liste.
translation-versions = Versions
translation-versions-empty = Aucune version approuvée pour l'instant.
translation-export-empty = Rien à exporter pour l'instant.

# -----------------------------------------------------------------------------
# Panneau de composition
# -----------------------------------------------------------------------------
translation-field-title = Titre
translation-field-title-placeholder = Brouillon sans titre
translation-field-source = Texte source
translation-field-source-placeholder = Collez le texte à traduire
translation-field-source-language = Langue source
translation-field-target-language = Langue cible
translation-field-strategy = Stratégie
translation-field-mode = Mode
translation-field-glossaries = Glossaires
translation-field-glossary-name = Nom du glossaire
translation-field-glossary-terms = Termes
translation-field-glossary-terms-placeholder = Un terme par ligne : source = cible
translation-mode-fast = Rapide
translation-mode-faithful = Fidèle
translation-mode-hint = Rapide traduit en une passe. Fidèle applique le glossaire à chaque segment.
translation-glossary-new = Ajouter de la terminologie
translation-glossary-none = Aucun glossaire pour l'instant.
translation-glossary-required = Le mode fidèle exige un glossaire ou au moins un terme.
translation-glossary-skipped = Lignes ignorées : { $count }
translation-source-lang-auto = Détecter automatiquement

# -----------------------------------------------------------------------------
# Actions
# -----------------------------------------------------------------------------
translation-action-detect = Détecter la langue
translation-action-start = Créer le brouillon
translation-action-translate = Traduire
translation-action-cancel = Annuler l'exécution
translation-action-approve = Approuver la version
translation-action-save = Enregistrer
translation-action-restore = Restaurer
translation-action-create-glossary = Enregistrer le glossaire
translation-action-export-csv = Exporter en CSV
translation-action-export-text = Exporter le texte

# -----------------------------------------------------------------------------
# Relecture
# -----------------------------------------------------------------------------
translation-col-position = Position
translation-col-source = Source
translation-col-target = Cible
translation-col-status = État
translation-detected = Détecté : { $language } ({ $confidence }%)
translation-detected-none = Langue pas encore détectée.
translation-approve-note = Note d'approbation
translation-approve-note-placeholder = Ce qui a changé, pour l'historique
translation-meta-pair = { $source } vers { $target }
translation-meta-version = Version { $version }
translation-meta-cost = Coût : { $cost } { $unit }
translation-unit-usd = USD

# -----------------------------------------------------------------------------
# Budget
# -----------------------------------------------------------------------------
translation-budget-unlimited = Budget : illimité
translation-budget-left = Budget restant : { $amount }
translation-budget-reached = Budget épuisé

# -----------------------------------------------------------------------------
# États des segments et des exécutions
# -----------------------------------------------------------------------------
translation-status-pending = En attente
translation-status-translated = Traduit
translation-status-edited = Modifié
translation-status-draft = Brouillon
translation-status-approved = Approuvé
translation-run-queued = En file d'attente
translation-run-running = En cours
translation-run-done = Terminé
translation-run-failed = Échec
translation-run-cancelled = Annulé

# -----------------------------------------------------------------------------
# Avis et refus
# -----------------------------------------------------------------------------
translation-notice-started = Brouillon créé.
translation-notice-translating = Traduction en cours. Chaque segment apparaît dès qu'il est prêt.
translation-notice-translated = Traduction terminée.
translation-notice-approved = Version approuvée.
translation-notice-restored = Version restaurée.
translation-notice-saved = Segment enregistré.
translation-notice-glossary = Glossaire enregistré.
translation-empty-source = Collez d'abord un texte à traduire.
translation-empty-glossary = Aucune paire de termes n'a pu être lue dans ce texte.
translation-error-generic = L'espace de travail n'a pas pu terminer cette demande.
translation-error-access-denied = Vous n'avez pas accès à cet espace de traduction.
translation-error-no-provider = Aucun fournisseur de traduction n'est configuré pour ce bot.
translation-error-budget = Le budget de traduction de cette exécution est épuisé.
translation-error-nothing-pending = Tous les segments de ce brouillon sont déjà traduits.

# -----------------------------------------------------------------------------
# Révision du glossaire (#3544)
# -----------------------------------------------------------------------------
translation-glossary-differences = Différences de glossaire
translation-glossary-difference = { $source } doit être { $target }
translation-action-resolve = Appliquer le terme
translation-notice-resolved = Terme du glossaire appliqué.
translation-error-difference = Cette différence de glossaire ne s'applique plus.

# ---------------------------------------------------------------------------
# #3533-#3547 utility app interaction improvements
# ---------------------------------------------------------------------------
translation-next-unreviewed = Suivant non relu
translation-direction = { $source } → { $target }
translation-estimate-done = Aucune opération payante en attente.
translation-estimate-usage = Utilisation estimée : ~{ $tokens } jetons pour { $count } segment(s)
translation-review-complete = Revue terminée. Aucun segment non relu ne reste.
translation-review-wrap = Fin de la revue atteinte. Retour au premier segment non relu.

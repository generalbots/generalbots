# #4001 — Vision : rouvrir une numérisation multipage par ID de tâche

vision-scan-heading = Numériser un document
vision-scan-subtitle = Rouvrez une numérisation multipage par ID de tâche sans la téléverser à nouveau.
vision-scan-choose = Numériser un document
vision-scan-new = Nouvelle numérisation…
vision-scan-new-hint = Téléverse à nouveau le fichier et démarre une nouvelle tâche sur le serveur.
vision-scan-hint = PDF, PNG, JPEG, GIF, WEBP ou TIFF jusqu'à 32 Mo. Les numérisations multipages s'exécutent sur le serveur ; rouvrez-en une par ID de tâche sans la téléverser à nouveau.
vision-scan-reopen-label = Rouvrir une tâche par ID
vision-scan-reopen-placeholder = Collez un ID de tâche
vision-scan-reopen = Rouvrir
vision-scan-retry-status = Réessayer l'état
vision-scan-recent-heading = Tâches de documents récentes
vision-scan-status-queued = En file d'attente
vision-scan-status-running = Numérisation des pages
vision-scan-status-completed = Numérisation terminée
vision-scan-complete-with-failures = Terminée avec des pages en échec
vision-scan-status-failed = Numérisation échouée
vision-scan-status-expired = Plus disponible
vision-scan-status-read-failed = État indisponible
vision-scan-status-unknown = Non enregistré
vision-scan-status-waiting = En attente de la tâche
vision-scan-status-submitting = Envoi…
vision-scan-status-submit-failed = Échec de l'envoi
vision-scan-status-submit-unknown = Envoi non confirmé
vision-scan-status-invalid-id = ID de tâche invalide
vision-scan-page-status-completed = Couche de texte
vision-scan-page-status-ocr-completed = OCR
vision-scan-page-status-failed = En échec
vision-scan-output-text = Texte
vision-scan-output-markdown = Markdown
vision-scan-output-json = JSON
vision-scan-pages = {reported} sur {total} pages
vision-scan-pages-heading = Pages
vision-scan-page = Page {page}
vision-scan-page-blocks = {count} bloc(s)
vision-scan-failed-pages = Pages en échec : {pages}
vision-scan-total-pages = {count} page(s)
vision-scan-failed-count = {count} en échec
vision-scan-no-outputs = Aucun texte, Markdown ou JSON n'a encore été renvoyé pour cette tâche.
vision-scan-copy = Copier
vision-scan-copied = Copié dans le presse-papiers
vision-scan-copy-failed = Impossible de copier la sortie
vision-scan-job-id = Tâche {id}
vision-scan-untitled = Document
vision-scan-partial = Certaines pages ont échoué. Les sorties ci-dessous ne couvrent que les pages réussies ; ce document n'est pas complet.
vision-scan-expired = La tâche {id} n'est plus disponible.
vision-scan-expired-hint = Le serveur conserve en mémoire un nombre limité de tâches de documents et les supprime au redémarrage ou lorsque la file est pleine. Rien n'a été retraité automatiquement ; choisissez Nouvelle numérisation pour téléverser à nouveau le document.
vision-scan-read-failed = L'état de la tâche n'a pas pu être lu. Aucun nouvel envoi n'a été effectué.
vision-scan-waiting-hint = L'envoi est encore en cours de confirmation. Cette page continue de consulter la liste des tâches sans téléverser à nouveau le fichier.
vision-scan-submit-unknown-hint = Le réseau a été coupé avant que le serveur confirme la tâche. Elle est peut-être toujours en cours ; Réessayer l'état consulte les tâches récentes sans téléverser à nouveau.
vision-scan-recent-failed = Impossible de charger les tâches de documents récentes.
vision-scan-empty = Aucune numérisation de document enregistrée.
vision-scan-file-type = Choisissez un PDF ou une image (PNG, JPEG, GIF, WEBP, TIFF).
vision-scan-file-size = Fichier trop volumineux (max. 32 Mo).
vision-scan-file-read-failed = Impossible de lire le fichier.
vision-scan-reading = Lecture du fichier…
vision-scan-invalid-id = ID de tâche invalide

# CI i18n remediation
vision-tab-barcodes = Read codes

# #4788 — Vision MVP: explicit unsupported modes and honest permission/error states
vision-mode-notice-unsupported = La reconnaissance pour ce mode n'est pas encore disponible sur ce serveur. Téléversez une image pour enregistrer des preuves vérifiables et un résultat non pris en charge explicite.
vision-analysis-sign-in = Connectez-vous pour analyser des images.
vision-analysis-forbidden = Vous n'avez pas l'autorisation d'analyser des images.
vision-analysis-invalid-image = Le serveur n'a pas pu lire ce fichier comme une image prise en charge.
vision-analysis-rate-limited = Trop de requêtes. Patientez un instant et réessayez.
vision-history-sign-in = Connectez-vous pour voir votre historique d'analyse.
vision-history-forbidden = Vous n'avez pas l'autorisation de voir cet historique d'analyse.
vision-review-sign-in = Connectez-vous pour rouvrir cette analyse.
vision-review-forbidden = Vous n'avez pas l'autorisation de rouvrir cette analyse.
vision-review-not-found = Cette analyse n'est plus disponible.
vision-review-load-failed = Impossible de rouvrir cette analyse. Vérifiez votre connexion et réessayez.

# Barcode list labels (#4788)
vision-barcode-list-label = Codes détectés
vision-barcode-empty = Aucun code-barres trouvé dans l'image

# Import de plan JSON (#3996) — validation, confirmation et refus.
plan-import-error-read = Impossible de lire ce fichier. Choisissez-le à nouveau.
plan-import-error-json = Ce fichier n'est pas un JSON valide. Choisissez le fichier corrigé et réessayez.
plan-import-error-tasks = Le fichier du plan doit contenir une liste de tâches. Choisissez le fichier corrigé et réessayez.
plan-import-error-task = La tâche {index} ne peut pas être importée : {reason}. Corrigez-la et choisissez à nouveau le fichier.
plan-import-reason-shape = ce n'est pas un objet tâche
plan-import-reason-title = elle n'a pas de titre
plan-import-reason-id = son identifiant manque ou est dupliqué
plan-import-reason-dates = sa date de début ou de fin n'est pas valide
plan-import-reason-range = sa date de fin précède sa date de début
plan-import-reason-progress = sa progression n'est pas un nombre de 0 à 100
plan-import-reason-status = son statut ne correspond à aucune colonne du tableau
plan-import-reason-priority = sa priorité est inconnue
plan-import-reason-lists = ses étiquettes ou dépendances ne sont pas des listes
plan-import-confirm = Importer {count} tâche(s) ? Cela remplace le plan actuel et ses {current} tâche(s). Annuler conserve le plan actuel.
plan-import-confirm-title = Remplacer le plan actuel ?
plan-import-cancelled = Importation annulée. Le plan actuel a été conservé.

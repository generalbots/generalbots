# =============================================================================
# General Bots — fr — Résultat d'enregistrement/export de la suite bureautique (#3270)
# Les jetons ({path}, {count}, {reason}, {code}, {fidelity}) sont conservés.
# =============================================================================

office-save-title-saved = Enregistré
office-save-title-degraded = Enregistré avec un avertissement
office-save-title-failed = Échec de l'enregistrement
office-save-title-exported = Exporté
office-save-title-export-degraded = Exporté avec un avertissement

office-save-target-in-place = Écrit dans le fichier lui-même : {path}
office-save-target-copy = Écrit comme copie : {path} (le fichier ouvert reste inchangé)
office-save-target-model-only = Enregistré uniquement dans General Bots — cet élément n'a pas de fichier Drive à mettre à jour.
office-save-target-unknown = Le serveur n'a pas indiqué quel fichier a été écrit.
office-save-export-file = Fichier : {path}

office-save-fidelity-preserved = Fidélité : préservée — le paquet d'origine a été conservé
office-save-fidelity-regenerated = Fidélité : régénérée — reconstruit à partir du modèle de l'éditeur
office-save-fidelity-regenerated-theme = Fidélité : régénérée — reconstruit, thème d'origine conservé
office-save-fidelity-in-place = Fidélité : dans le fichier — le fichier ouvert a été modifié
office-save-fidelity-model-only = Fidélité : modèle de l'éditeur uniquement
office-save-fidelity-not-written = Fidélité : non écrit dans Drive
office-save-fidelity-unknown = Fidélité : {fidelity}

office-save-reason = Raison : {reason}
office-save-reason-structural-change = la structure des diapositives a changé
office-save-reason-text-patch-failed = le paquet d'origine n'a pas pu être modifié
office-save-reason-source-unreadable = le paquet d'origine n'a pas pu être lu
office-save-reason-no-source-package = aucun paquet d'origine n'a été conservé
office-save-reason-write-failed = le fichier Drive n'a pas pu être écrit
office-save-reason-export-failed = l'export n'a pas pu être produit
office-save-reason-bucket-not-writable = le bucket source n'est pas accessible en écriture
office-save-reason-no-snapshot = aucun classeur source n'a été conservé
office-save-reason-non-ooxml-source = le fichier source n'est pas un paquet OOXML

office-save-cells-preserved = Cellules conservées à l'identique : {count}
office-save-cells-reemitted = Cellules réémises : {count}

office-save-warning-degraded = Une partie de la mise en forme d'origine peut être perdue.
office-save-warning-not-written = Le contenu de l'éditeur a été enregistré, mais le fichier Drive n'a pas été mis à jour.
office-save-warning-rich-text-flattened = Le texte enrichi a été aplati en texte brut.
office-save-warning-formula-structure-lost = La structure partagée/matricielle de la formule a été perdue.
office-save-warning-worksheet-not-patched = Une partie de la feuille n'a pas été modifiée ; ses cellules peuvent différer de l'éditeur.
# #3301 — a refused write-back: the untouched file, the reason and the
# change that could not be preserved.
office-save-target-untouched = Le fichier ouvert n'a pas été modifié : {path}
office-save-reason-doc-save-fidelity-refused = le fichier n'a pas pu être réécrit sans perdre sa mise en forme
office-save-reason-package-not-refreshed = le paquet Word stocké n'a pas pu être actualisé
office-save-reason-not-representable = Docs ne peut réécrire que des fichiers .docx et .html
office-save-reason-regenerate-failed = le document n'a pas pu être reconstruit à partir du texte
office-save-patch-not-preserved = Modifications qui n'ont pas pu être conservées :
office-save-patch-paragraph-count-drift = Le fichier contient {source} paragraphe(s) et l'éditeur en contient {model} : les faire correspondre par position corromprait le fichier.
office-save-patch-unpatchable-paragraph = Le paragraphe {paragraph} n'a aucun texte réinscriptible sans détruire sa mise en forme.
office-save-patch-package-unreadable = Le paquet stocké n'a pas pu être lu ({detail}).
office-save-patch-table-style-change = Le tableau {table} a modifié son style ou sa mise en forme, qui ne peut pas être réécrit en toute sécurité.
office-save-patch-table-structure-change = Le tableau {table} a modifié ses lignes, colonnes, fusions ou cellules (y compris les lignes vides), qui ne peuvent pas être réécrits en toute sécurité.
office-save-patch-docx-source-read-failed = Le paquet Word stocké n'a pas pu être lu ({detail}).
office-save-patch-docx-source-missing = Le paquet Word stocké est manquant ({detail}).
office-save-patch-docx-preservation-conflict = La modification détacherait du contenu protégé, le paquet Word stocké n'a donc pas été modifié ({detail}).
office-save-rebuild-copy-action = Enregistrer une copie reconstruite
office-save-rebuild-copy-detail = Le fichier Drive ouvert sera reconstruit à partir du texte de l’éditeur ; la mise en forme de tableau non prise en charge ne sera pas conservée.
office-save-warning-unknown = Avertissement : {code}
office-save-more-warnings = et {count} autre(s) avertissement(s)

office-save-dismiss = Fermer l'avis d'enregistrement
office-save-no-report = Le serveur n'a pas indiqué le résultat de l'enregistrement.

office-save-classification-export = Classification : {label}
office-save-classification-downgrade = Classification : {label} — le filigrane n'a pas été appliqué à cette exportation.
office-save-reason-source-conflict = le fichier ouvert a changé sur Drive depuis son ouverture
# #4690/#4691/#4693 — Sheets typed refusal reasons, next steps and localized failure.
office-save-reason-write-denied = le fichier ouvert est en lecture seule ou ne peut pas être écrasé par ce compte
office-save-reason-derived-reference = le classeur n’a pas pu être réécrit en toute sécurité car une formule modifiée atteint une référence dérivée ou non traçable (nom défini, tableau structuré, plage de propagation/matrice, cycle, classeur externe ou feuille manquante)
office-save-reason-untraceable-reference = un nom défini ou une référence de tableau structuré ne peut pas être tracé hors ligne
office-save-reason-link-revoke-failed = les liens de partage du fichier n’ont pas pu être révoqués avant l’actualisation
office-save-reason-storage-unavailable = le stockage du classeur est temporairement indisponible
office-save-reason-access-denied = ce compte n’a pas l’autorisation pour cette action
office-save-reason-not-found = le classeur est introuvable
office-save-reason-preview-incomplete = le classeur est encore un aperçu de la première fenêtre et n’est pas entièrement chargé
office-save-reason-resource-limit = la demande dépasse une limite de mémoire, de taille ou de plage du tableur
office-save-reason-server-busy = le serveur est occupé par une autre exportation Office
office-save-reason-destination-exists = la destination de la copie existe déjà
office-save-reason-destination-mismatch = la destination de la copie n’est pas le chemin frère canonique
office-save-reason-destination-unsafe = la destination de la copie n’est pas un chemin frère sûr
office-save-reason-copy-unavailable = Enregistrer une copie n’est pas disponible pour cet état du classeur
office-save-reason-copy-invalid = la copie produite n’était pas un classeur OOXML valide
office-save-reason-worksheet-protected = la feuille ou la plage est protégée contre cette modification
office-save-reason-calculation-not-checked = la fraîcheur du calcul n’a pas été vérifiée pour le classeur enregistré
office-save-failure-keeps-edits = Le fichier Drive n’a pas été mis à jour ; vos modifications restent dans le modèle de travail.
office-save-next-step = Étape suivante : {step}
office-save-next-step-write-denied = Utilisez Enregistrer une copie pour écrire le classeur frère, ou demandez l’autorisation de modification au propriétaire.
office-save-next-step-derived-reference = Supprimez ou simplifiez la formule ou la référence concernée, puis réessayez ; vos modifications restent dans le modèle de travail.
office-save-next-step-link-revoke-failed = Réessayez l’enregistrement ; s’il échoue encore, demandez à un administrateur de vérifier les liens de partage du fichier.
office-save-next-step-source-conflict = Rechargez le dernier fichier Drive ou utilisez Enregistrer une copie avant d’enregistrer à nouveau ; vos modifications restent dans le modèle de travail.
office-save-next-step-write-failed = Attendez la nouvelle tentative automatique ou enregistrez à nouveau lorsque la connexion est rétablie ; vos modifications restent dans le modèle de travail.
office-save-next-step-storage-unavailable = Réessayez lorsque la connexion est rétablie ; vos modifications restent dans le modèle de travail.
office-save-next-step-access-denied = Demandez l’autorisation de modification au propriétaire du classeur ou connectez-vous avec le bon compte, puis réessayez.
office-save-next-step-not-found = Rechargez la liste des classeurs ou enregistrez à nouveau le classeur avant de réessayer.
office-save-next-step-preview-incomplete = Attendez la fin du chargement complet du classeur, puis enregistrez à nouveau.
office-save-next-step-resource-limit = Réduisez la taille du classeur, le nombre de cellules ou la plage demandée, puis réessayez.
office-save-next-step-server-busy = Attendez quelques secondes et réessayez ; vos modifications restent dans le modèle de travail.
office-save-next-step-destination-exists = Choisissez une autre destination ou supprimez le fichier existant, puis réessayez.
office-save-next-step-destination-mismatch = Utilisez la destination frère canonique .gbsheet.xlsx proposée par l’état d’enregistrement.
office-save-next-step-destination-unsafe = Utilisez la destination frère canonique .gbsheet.xlsx proposée par l’état d’enregistrement.
office-save-next-step-copy-unavailable = Enregistrez à nouveau le classeur et utilisez l’action de copie proposée après un refus en lecture seule.
office-save-next-step-copy-invalid = Réessayez la copie ; si elle échoue encore, simplifiez le classeur ou contactez le support.
office-save-next-step-worksheet-protected = Déverrouillez la feuille ou la plage protégée dans le compte propriétaire, puis réessayez.
office-save-next-step-generic = Vérifiez l’erreur, rechargez la dernière version si nécessaire et réessayez ; vos modifications restent dans le modèle de travail.
# #4721 Q05 — localized release-gate refusal reasons and explicit next steps.
office-save-reason-release-rollback = le nouvel éditeur Rust d’Office est arrêté par l’interrupteur de retour arrière de la version
office-save-reason-release-config-invalid = la configuration de version d’Office est invalide et les nouvelles écritures Rust échouent en mode fermé
office-save-reason-release-feature-disabled = l’interrupteur de fonctionnalité Rust Office pour cette opération n’est pas activé
office-save-reason-release-tenant-not-opted-in = cet espace de travail n’est pas inscrit au nouvel éditeur Rust d’Office
office-save-reason-release-shadow-read-only = le mode ombre compare la sortie en lecture seule et ne peut pas enregistrer de modifications
office-save-reason-release-capability-unavailable = cette nouvelle écriture Rust d’Office n’est pas disponible pour le format ou l’opération sélectionnés
office-save-reason-mpp-native-write-disabled = l’écriture native de Microsoft Project (.mpp) est désactivée
office-save-next-step-release-rollback = Votre modification a été conservée. Utilisez la route d’enregistrement existante ou demandez à un administrateur de réactiver le nouvel éditeur ; elle n’est pas réessayée automatiquement.
office-save-next-step-release-config-invalid = Votre modification a été conservée. Demandez à un administrateur de corriger la configuration de version ; le nouvel éditeur n’a pas été utilisé.
office-save-next-step-release-feature-disabled = Votre modification a été conservée. Utilisez la route d’enregistrement existante ou demandez à un administrateur d’activer la fonctionnalité pour les espaces de travail de test.
office-save-next-step-release-tenant-not-opted-in = Votre modification a été conservée. Utilisez la route d’enregistrement existante ou demandez à un administrateur d’inscrire cet espace de test.
office-save-next-step-release-shadow-read-only = Votre modification a été conservée. Utilisez la route d’enregistrement existante ; le mode ombre n’écrit jamais.
office-save-next-step-release-capability-unavailable = Votre modification a été conservée. Utilisez la route d’enregistrement existante ; le nouvel éditeur refusé n’est pas réessayé automatiquement.
office-save-next-step-mpp-native-write-disabled = Exportez plutôt Microsoft Project XML ; votre modification a été conservée et aucun fichier .mpp n’a été écrit.
office-save-reason-block-patch-invalid = la modification compacte par blocs ne correspond pas à la révision enregistrée du document
office-save-next-step-block-patch-invalid = Rechargez la dernière révision et réessayez votre modification ; vos changements locaux restent dans l’éditeur.
office-save-reason-timing-change = la temporisation des animations et transitions a changé

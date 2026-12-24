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
office-save-fidelity-html = Fidélité : copie HTML — aucun paquet Office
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
office-save-warning-html-only = Le fichier Office ouvert n'a pas été mis à jour ; seule la copie General Bots a changé.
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

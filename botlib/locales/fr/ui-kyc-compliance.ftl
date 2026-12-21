# =============================================================================
# General Bots — fr — KYC & compliance review (#3080)
#
# One catalogue for the XRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

xrm-kyc-heading = KYC et conformité
xrm-kyc-risk-score = Score de risque
xrm-kyc-risk-low = Faible
xrm-kyc-risk-medium = Moyen
xrm-kyc-risk-high = Élevé
xrm-kyc-reasons = Motifs
xrm-kyc-no-reasons = Aucun signal de risque
xrm-kyc-reason-missing-legal-name = Nom légal manquant
xrm-kyc-reason-missing-tax-id = Identifiant fiscal manquant
xrm-kyc-reason-no-documents = Aucun document d'identité enregistré
xrm-kyc-reason-pending-documents = Documents en attente de vérification
xrm-kyc-reason-under-review = Dossier en cours d'examen
xrm-kyc-reason-previous-rejection = Un dossier précédent a été rejeté
xrm-kyc-reason-stored-score = L'évaluation enregistrée a augmenté le score
xrm-kyc-reason-stored-risk-score = L'évaluation enregistrée a augmenté le score
xrm-kyc-reason-unknown = Signal de risque

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
xrm-kyc-legal-name = Nom légal
xrm-kyc-tax-id = Identifiant fiscal
xrm-kyc-documents = Documents
xrm-kyc-no-documents = Aucun document d'identité enregistré
xrm-kyc-cases = Vérifications
xrm-kyc-empty = Aucun dossier KYC pour ce contact
xrm-kyc-request = Demander une vérification d'identité
xrm-kyc-request-document = Référence du document (facultatif)
xrm-kyc-attach-image = Joindre l'image du document
xrm-kyc-upload-hint = L'image est stockée dans le Drive du bot et liée à ce contact.
xrm-kyc-open-document = Ouvrir le fichier
xrm-kyc-open-failed = Le fichier n'a pas pu être ouvert.
xrm-kyc-upload-failed = L'image n'a pas pu être téléversée.
xrm-kyc-reviewer-unknown = Réviseur

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
xrm-kyc-approve = Approuver
xrm-kyc-reject = Rejeter
xrm-kyc-decided-by = Décidé par
xrm-kyc-decision-history = Historique des décisions
xrm-kyc-confirmation-note = Une décision exige une confirmation explicite et est enregistrée dans la piste d'audit.
xrm-kyc-confirm-approve = Approuver ce dossier KYC ? La décision est enregistrée dans la chronologie du client.
xrm-kyc-reason-prompt = Motif du rejet de ce dossier KYC :
xrm-kyc-reason-required = Un rejet nécessite un motif.
xrm-kyc-approved = Utilisateur approuvé
xrm-kyc-rejected = Utilisateur rejeté
xrm-kyc-request-failed = Impossible de demander la vérification.
xrm-kyc-decision-failed = Impossible d'enregistrer la décision.
xrm-kyc-loading = Chargement des données KYC…
xrm-kyc-unavailable = Données KYC indisponibles

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Score
xrm-kyc-history = Historique des décisions
xrm-kyc-history-empty = Aucune décision enregistrée pour ce dossier.

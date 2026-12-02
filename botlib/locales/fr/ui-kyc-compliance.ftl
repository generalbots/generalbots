# =============================================================================
# General Bots — fr — KYC & compliance review (#3080)
#
# One catalogue for the CRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

crm-kyc-heading = KYC et conformité
crm-kyc-risk-score = Score de risque
crm-kyc-risk-low = Faible
crm-kyc-risk-medium = Moyen
crm-kyc-risk-high = Élevé
crm-kyc-reasons = Motifs
crm-kyc-no-reasons = Aucun signal de risque
crm-kyc-reason-missing-legal-name = Nom légal manquant
crm-kyc-reason-missing-tax-id = Identifiant fiscal manquant
crm-kyc-reason-no-documents = Aucun document d'identité enregistré
crm-kyc-reason-pending-documents = Documents en attente de vérification
crm-kyc-reason-under-review = Dossier en cours d'examen
crm-kyc-reason-previous-rejection = Un dossier précédent a été rejeté
crm-kyc-reason-stored-score = L'évaluation enregistrée a augmenté le score
crm-kyc-reason-unknown = Signal de risque

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
crm-kyc-legal-name = Nom légal
crm-kyc-tax-id = Identifiant fiscal
crm-kyc-documents = Documents
crm-kyc-no-documents = Aucun document d'identité enregistré
crm-kyc-cases = Vérifications
crm-kyc-empty = Aucun dossier KYC pour ce contact
crm-kyc-request = Demander une vérification d'identité
crm-kyc-request-document = Référence du document (facultatif)
crm-kyc-attach-image = Joindre l'image du document
crm-kyc-upload-hint = L'image est stockée dans le Drive du bot et liée à ce contact.
crm-kyc-open-document = Ouvrir le fichier
crm-kyc-open-failed = Le fichier n'a pas pu être ouvert.
crm-kyc-upload-failed = L'image n'a pas pu être téléversée.
crm-kyc-reviewer-unknown = Réviseur

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
crm-kyc-approve = Approuver
crm-kyc-reject = Rejeter
crm-kyc-decided-by = Décidé par
crm-kyc-decision-history = Historique des décisions
crm-kyc-confirmation-note = Une décision exige une confirmation explicite et est enregistrée dans la piste d'audit.
crm-kyc-confirm-approve = Approuver ce dossier KYC ? La décision est enregistrée dans la chronologie du client.
crm-kyc-reason-prompt = Motif du rejet de ce dossier KYC :
crm-kyc-reason-required = Un rejet nécessite un motif.
crm-kyc-approved = Utilisateur approuvé
crm-kyc-rejected = Utilisateur rejeté
crm-kyc-request-failed = Impossible de demander la vérification.
crm-kyc-decision-failed = Impossible d'enregistrer la décision.
crm-kyc-loading = Chargement des données KYC…
crm-kyc-unavailable = Données KYC indisponibles

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Score

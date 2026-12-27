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

# -----------------------------------------------------------------------------
# KYC MVP flows: create case, review documents, signatures and certificates (#4749)
# -----------------------------------------------------------------------------
kyc-mvp-total = Total
kyc-mvp-new-verification = Nouvelle vérification
kyc-mvp-create-verification-title = Nouvelle demande de vérification
kyc-mvp-legal-name = Nom légal
kyc-mvp-tax-id = Identifiant fiscal
kyc-mvp-email = E-mail
kyc-mvp-workflow-name = Nom du flux
kyc-mvp-document-type = Type de document
kyc-mvp-document-number = Numéro du document
kyc-mvp-document-name = Nom du document
kyc-mvp-document-expiry = Date d'expiration
kyc-mvp-document-image = Chemin de preuve
kyc-mvp-document-status = État du document
kyc-mvp-doc-none = Aucun document
kyc-mvp-doc-passport = Passeport
kyc-mvp-doc-national-id = Pièce d'identité nationale
kyc-mvp-doc-drivers-license = Permis de conduire
kyc-mvp-doc-proof-of-address = Justificatif de domicile
kyc-mvp-doc-selfie = Selfie
kyc-mvp-doc-business-registration = Registre du commerce
kyc-mvp-doc-tax-id = Document fiscal
kyc-mvp-doc-other = Autre
kyc-mvp-doc-contract = Contrat
kyc-mvp-doc-status-pending = En attente
kyc-mvp-doc-status-verified = Vérifié
kyc-mvp-doc-status-missing = Manquant
kyc-mvp-doc-status-expired = Expiré
kyc-mvp-create = Créer
kyc-mvp-legal-name-required = Le nom légal est obligatoire.
kyc-mvp-required-fields = Le nom légal et le numéro du document sont obligatoires lorsqu'un document est joint.
kyc-mvp-created = Demande de vérification créée.
kyc-mvp-create-failed = Impossible de créer la demande de vérification.
kyc-mvp-add-document = Ajouter un document
kyc-mvp-add-document-title = Ajouter un document de vérification
kyc-mvp-document-number-required = Le numéro du document est obligatoire.
kyc-mvp-document-added = Document ajouté.
kyc-mvp-document-failed = Impossible d'ajouter le document.
kyc-mvp-flag = Signaler
kyc-mvp-flag-prompt = Motif de signalement de ce dossier :
kyc-mvp-flag-reason-required = Un signalement nécessite un motif.
kyc-mvp-flagged = Dossier signalé pour examen.
kyc-mvp-flag-failed = Impossible de signaler le dossier.
kyc-mvp-flagged-badge = Signalé
kyc-mvp-flag-reason = Motif du signalement
kyc-mvp-liveness-score = Score de liveness
kyc-mvp-no-documents = Aucun document enregistré
kyc-mvp-expires = Expire
kyc-mvp-open-evidence = Ouvrir la preuve
kyc-mvp-new-signature = Nouvelle demande de signature
kyc-mvp-create-signature-title = Nouvelle demande de signature
kyc-mvp-signer-name = Nom du signataire
kyc-mvp-signer-email = E-mail du signataire
kyc-mvp-signer-required = Le nom du signataire est obligatoire.
kyc-mvp-signature-created = Demande de signature créée.
kyc-mvp-signature-create-failed = Impossible de créer la demande de signature.
kyc-mvp-sign = Signer
kyc-mvp-status-pending = En attente
kyc-mvp-status-signed = Signé
kyc-mvp-status-declined = Refusé
kyc-mvp-status-valid = Valide
kyc-mvp-status-revoked = Révoqué
kyc-mvp-status-expired = Expiré
kyc-mvp-status-rejected = Rejeté
kyc-mvp-status-failed = Échec
kyc-mvp-status-active = Actif
kyc-mvp-issue-certificate = Émettre un certificat
kyc-mvp-issue-certificate-title = Émettre un certificat
kyc-mvp-subject = Sujet
kyc-mvp-issuer = Émetteur
kyc-mvp-serial = Numéro de série
kyc-mvp-issued = Émis
kyc-mvp-valid-until = Valide jusqu'au
kyc-mvp-validity-days = Durée de validité (jours)
kyc-mvp-days-30 = 30 jours
kyc-mvp-days-90 = 90 jours
kyc-mvp-days-180 = 180 jours
kyc-mvp-days-365 = 365 jours
kyc-mvp-subject-required = Le sujet est obligatoire.
kyc-mvp-certificate-issued = Certificat émis.
kyc-mvp-certificate-failed = Impossible d'émettre le certificat.
kyc-mvp-verify = Vérifier
kyc-mvp-verify-valid = Le certificat est valide.
kyc-mvp-verify-invalid = Le certificat n'est pas valide : {reason}
kyc-mvp-verify-failed = Impossible de vérifier le certificat.
kyc-mvp-revoke = Révoquer
kyc-mvp-revoke-confirm = Révoquer ce certificat ? Il ne pourra plus être vérifié comme valide.
kyc-mvp-revoked = Certificat révoqué.
kyc-mvp-revoke-failed = Impossible de révoquer le certificat.
kyc-mvp-certificate-renewed = Certificat renouvelé.
kyc-mvp-certificate-renew-failed = Impossible de renouveler le certificat.
kyc-mvp-reason-expired = expiré
kyc-mvp-reason-revoked = révoqué
kyc-mvp-reason-invalid = invalide

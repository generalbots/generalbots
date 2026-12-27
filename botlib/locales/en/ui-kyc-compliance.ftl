# =============================================================================
# General Bots — en — KYC & compliance review (#3080)
#
# One catalogue for the XRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

xrm-kyc-heading = KYC & compliance
xrm-kyc-risk-score = Risk score
xrm-kyc-risk-low = Low
xrm-kyc-risk-medium = Medium
xrm-kyc-risk-high = High
xrm-kyc-reasons = Reasons
xrm-kyc-no-reasons = No risk signals
xrm-kyc-reason-missing-legal-name = Legal name missing
xrm-kyc-reason-missing-tax-id = Tax id missing
xrm-kyc-reason-no-documents = No identity document on file
xrm-kyc-reason-pending-documents = Documents awaiting verification
xrm-kyc-reason-under-review = Case is under review
xrm-kyc-reason-previous-rejection = A previous case was rejected
xrm-kyc-reason-stored-score = Stored assessment raised the score
xrm-kyc-reason-stored-risk-score = Stored assessment raised the score
xrm-kyc-reason-unknown = Risk signal

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
xrm-kyc-legal-name = Legal name
xrm-kyc-tax-id = Tax id
xrm-kyc-documents = Documents
xrm-kyc-no-documents = No identity document on file
xrm-kyc-cases = Checks
xrm-kyc-empty = No KYC case for this contact yet
xrm-kyc-request = Request identity check
xrm-kyc-request-document = Document reference (optional)
xrm-kyc-attach-image = Attach ID image
xrm-kyc-upload-hint = The image is stored in the bot Drive and linked to this contact.
xrm-kyc-open-document = Open file
xrm-kyc-open-failed = The file could not be opened.
xrm-kyc-upload-failed = The image could not be uploaded.
xrm-kyc-reviewer-unknown = Reviewer

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
xrm-kyc-approve = Approve
xrm-kyc-reject = Reject
xrm-kyc-decided-by = Decided by
xrm-kyc-decision-history = Decision history
xrm-kyc-confirmation-note = A decision requires explicit confirmation and is recorded in the audit trail.
xrm-kyc-confirm-approve = Approve this KYC case? The decision is recorded on the customer timeline.
xrm-kyc-reason-prompt = Reason for rejecting this KYC case:
xrm-kyc-reason-required = A rejection needs a reason.
xrm-kyc-approved = User approved
xrm-kyc-rejected = User rejected
xrm-kyc-request-failed = Could not request the check.
xrm-kyc-decision-failed = Could not record the decision.
xrm-kyc-loading = Loading KYC data…
xrm-kyc-unavailable = KYC data unavailable

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Score
xrm-kyc-history = Decision history
xrm-kyc-history-empty = No decisions recorded for this case.

# -----------------------------------------------------------------------------
# KYC MVP flows: create case, review documents, signatures and certificates (#4749)
# -----------------------------------------------------------------------------
kyc-mvp-total = Total
kyc-mvp-new-verification = New verification
kyc-mvp-create-verification-title = New verification request
kyc-mvp-legal-name = Legal name
kyc-mvp-tax-id = Tax ID
kyc-mvp-email = Email
kyc-mvp-workflow-name = Workflow name
kyc-mvp-document-type = Document type
kyc-mvp-document-number = Document number
kyc-mvp-document-name = Document name
kyc-mvp-document-expiry = Expiry date
kyc-mvp-document-image = Evidence path
kyc-mvp-document-status = Document state
kyc-mvp-doc-none = No document yet
kyc-mvp-doc-passport = Passport
kyc-mvp-doc-national-id = National ID
kyc-mvp-doc-drivers-license = Driver's licence
kyc-mvp-doc-proof-of-address = Proof of address
kyc-mvp-doc-selfie = Selfie
kyc-mvp-doc-business-registration = Business registration
kyc-mvp-doc-tax-id = Tax ID document
kyc-mvp-doc-other = Other
kyc-mvp-doc-contract = Contract
kyc-mvp-doc-status-pending = Pending
kyc-mvp-doc-status-verified = Verified
kyc-mvp-doc-status-missing = Missing
kyc-mvp-doc-status-expired = Expired
kyc-mvp-create = Create
kyc-mvp-legal-name-required = Legal name is required.
kyc-mvp-required-fields = Legal name and document number are required when a document is attached.
kyc-mvp-created = Verification request created.
kyc-mvp-create-failed = Could not create the verification request.
kyc-mvp-add-document = Add document
kyc-mvp-add-document-title = Add verification document
kyc-mvp-document-number-required = Document number is required.
kyc-mvp-document-added = Document added.
kyc-mvp-document-failed = Could not add the document.
kyc-mvp-flag = Flag
kyc-mvp-flag-prompt = Reason for flagging this case:
kyc-mvp-flag-reason-required = A flag needs a reason.
kyc-mvp-flagged = Case flagged for review.
kyc-mvp-flag-failed = Could not flag the case.
kyc-mvp-flagged-badge = Flagged
kyc-mvp-flag-reason = Flag reason
kyc-mvp-liveness-score = Liveness score
kyc-mvp-no-documents = No documents on file
kyc-mvp-expires = Expires
kyc-mvp-open-evidence = Open evidence
kyc-mvp-new-signature = New signature request
kyc-mvp-create-signature-title = New signature request
kyc-mvp-signer-name = Signer name
kyc-mvp-signer-email = Signer email
kyc-mvp-signer-required = Signer name is required.
kyc-mvp-signature-created = Signature request created.
kyc-mvp-signature-create-failed = Could not create the signature request.
kyc-mvp-sign = Sign
kyc-mvp-status-pending = Pending
kyc-mvp-status-signed = Signed
kyc-mvp-status-declined = Declined
kyc-mvp-status-valid = Valid
kyc-mvp-status-revoked = Revoked
kyc-mvp-status-expired = Expired
kyc-mvp-status-rejected = Rejected
kyc-mvp-status-failed = Failed
kyc-mvp-status-active = Active
kyc-mvp-issue-certificate = Issue certificate
kyc-mvp-issue-certificate-title = Issue certificate
kyc-mvp-subject = Subject
kyc-mvp-issuer = Issuer
kyc-mvp-serial = Serial
kyc-mvp-issued = Issued
kyc-mvp-valid-until = Valid until
kyc-mvp-validity-days = Validity Period (days)
kyc-mvp-days-30 = 30 days
kyc-mvp-days-90 = 90 days
kyc-mvp-days-180 = 180 days
kyc-mvp-days-365 = 365 days
kyc-mvp-subject-required = Subject is required.
kyc-mvp-certificate-issued = Certificate issued.
kyc-mvp-certificate-failed = Could not issue the certificate.
kyc-mvp-verify = Verify
kyc-mvp-verify-valid = Certificate is valid.
kyc-mvp-verify-invalid = Certificate is not valid: {reason}
kyc-mvp-verify-failed = Could not verify the certificate.
kyc-mvp-revoke = Revoke
kyc-mvp-revoke-confirm = Revoke this certificate? It can no longer be verified as valid.
kyc-mvp-revoked = Certificate revoked.
kyc-mvp-revoke-failed = Could not revoke the certificate.
kyc-mvp-certificate-renewed = Certificate renewed.
kyc-mvp-certificate-renew-failed = Could not renew the certificate.
kyc-mvp-reason-expired = expired
kyc-mvp-reason-revoked = revoked
kyc-mvp-reason-invalid = invalid

# =============================================================================
# General Bots — en — KYC & compliance review (#3080)
#
# One catalogue for the CRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

crm-kyc-heading = KYC & compliance
crm-kyc-risk-score = Risk score
crm-kyc-risk-low = Low
crm-kyc-risk-medium = Medium
crm-kyc-risk-high = High
crm-kyc-reasons = Reasons
crm-kyc-no-reasons = No risk signals
crm-kyc-reason-missing-legal-name = Legal name missing
crm-kyc-reason-missing-tax-id = Tax id missing
crm-kyc-reason-no-documents = No identity document on file
crm-kyc-reason-pending-documents = Documents awaiting verification
crm-kyc-reason-under-review = Case is under review
crm-kyc-reason-previous-rejection = A previous case was rejected
crm-kyc-reason-stored-score = Stored assessment raised the score
crm-kyc-reason-unknown = Risk signal

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
crm-kyc-legal-name = Legal name
crm-kyc-tax-id = Tax id
crm-kyc-documents = Documents
crm-kyc-no-documents = No identity document on file
crm-kyc-cases = Checks
crm-kyc-empty = No KYC case for this contact yet
crm-kyc-request = Request identity check
crm-kyc-request-document = Document reference (optional)
crm-kyc-attach-image = Attach ID image
crm-kyc-upload-hint = The image is stored in the bot Drive and linked to this contact.
crm-kyc-open-document = Open file
crm-kyc-open-failed = The file could not be opened.
crm-kyc-upload-failed = The image could not be uploaded.
crm-kyc-reviewer-unknown = Reviewer

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
crm-kyc-approve = Approve
crm-kyc-reject = Reject
crm-kyc-decided-by = Decided by
crm-kyc-decision-history = Decision history
crm-kyc-confirmation-note = A decision requires explicit confirmation and is recorded in the audit trail.
crm-kyc-confirm-approve = Approve this KYC case? The decision is recorded on the customer timeline.
crm-kyc-reason-prompt = Reason for rejecting this KYC case:
crm-kyc-reason-required = A rejection needs a reason.
crm-kyc-approved = User approved
crm-kyc-rejected = User rejected
crm-kyc-request-failed = Could not request the check.
crm-kyc-decision-failed = Could not record the decision.
crm-kyc-loading = Loading KYC data…
crm-kyc-unavailable = KYC data unavailable

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Score

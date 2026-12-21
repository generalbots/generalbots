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

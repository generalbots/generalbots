# Know your customer (KYC)

Open **KYC** at `/suite/kyc/kyc.html` to review identity checks, collect
signatures and manage certificates. Use synthetic details and sample evidence
when exploring the app. A user who can read the dashboard may still lack
permission to create records or decide cases. The review panel checks the roles
on the signed-in account. Reviewers and auditors can inspect evidence. Only
administrators and superadministrators can record decisions. Document expiry
dates use the calendar day entered on the form, regardless of time zone.

## Create a verification

1. Select **New verification** and enter the customer's legal name.
2. Choose **No document yet** to start with a profile alone. To include a
   document, select its type, enter its number and add an expiry date if known.
3. Select **Create**. Find the customer in **Verifications** and reopen the
   case after refreshing the page. Turn off **Pending only** to see closed cases.

## Review evidence and record a decision

Select a case and compare the customer's details with the evidence. Check
document status and expiry, the risk score and the reasons for review.
If evidence is missing, use **Add document** to enter its type, number,
state and evidence path. Confirm each checklist item after reviewing it.
A checked missing-document checklist row cannot substitute for evidence.

- Select **Approve** and confirm only when the checks are complete.
- Select **Reject** and enter the reason for refusing the request.
- Select **Flag** and explain what needs further review.

Reopen the case to check **Decision history**. If history fails to load,
retry before drawing conclusions. An empty history means the request
succeeded and returned no decisions.

## Capture a signature

In **Signatures**, select **New signature request**. Enter a document name
and signer name, then select **Create**. On the pending request, select
**Sign**, draw the signature and select **Submit Signature**. Check the
document revision and signer. Choose **Back to signing** to make changes,
or tick the review confirmation and select **Confirm and sign**. Refresh
the list and check that the request appears as signed.

## Issue and verify a certificate

Issuing a certificate is a separate action. Under **Certificates**, select
**Issue certificate**, enter the subject, choose the validity period and
select **Issue certificate** again. Refresh the list and select **Verify**
on the new certificate. Check the result for expiry or revocation.

## If a form fails

The verification, document, signature request and certificate forms keep
your entries when a submission fails. Read the message inside the form.
Sign in again if the session expired. If permission was denied, ask an
administrator to check your access. For other errors, check the list before
retrying to avoid creating a duplicate.

## Sample workspace

The KYC sample pack can initialize its certificate table on first use. Other missing identity tables still prevent the pack from loading.

The common branch sample pack includes two synthetic profiles, five document records covering valid, expired and missing evidence, two face scores and a rejection. It also includes a signed agreement, a pending signature request and a sample certificate. The previews are local sample files. The sample certificate has no external trust authority.

Changes require Admin or SuperAdmin access.

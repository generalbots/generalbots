# Know your customer (KYC)

Open **KYC** at `/suite/kyc/kyc.html` to review identity checks, collect
signatures and manage certificates. Use synthetic details and sample evidence
when exploring the app. A user who can read the dashboard may still lack
permission to create records or decide cases.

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

The common sample pack creates **Sample Profile**, a **Sample Onboarding**
workflow and a decision. It does not populate the full two-customer example.
The separate KYC fixture defines verified, expired and missing documents,
face scores, a rejection, signed and pending requests and a certificate.
The sample ID card, proof of address, selfie and agreement are synthetic
files under `/suite/kyc/samples/`. Their presence alone does not mean the
corresponding cases have been loaded into your branch.

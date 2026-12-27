# KYC 🟡 PREVIEW - Identity Verification

> **Know Your Customer verification**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/kyc-screen.svg" alt="KYC Interface Screen" width="960" height="600"></div></figure>

---

## Overview

KYC is the identity verification module of General Bots Suite. Manage customer verification workflows, request and collect digital signatures, issue and verify certificates, and track the status of every verification request end to end.

---

## Features

### Verification Requests

Submit and track identity verifications:

- **Submit** — **New verification** (or shortcut `N`) opens the profile form, creates or reuses the legal profile, opens a pending case and can attach the first document with its type, number and expiry.
- **Track** — Monitor verification progress in real time from the branch-scoped case list.
- **Review** — Open a case, inspect its structured documents, liveness score and decision history, then approve, reject or flag it.
- **Add document** — Attach or refresh a document on an open case; an expired date becomes `expired`, while a reviewer can mark it `verified` or `missing`.
- **Re-Request** — Add a document marked `missing` to ask for the missing evidence.
- **Flag** — Record an explicit reason without closing the case; the flag stays visible until a later approve/reject decision.

**Verification Statuses:**

| Status | Description |
|--------|-------------|
| **Pending** | Request created, awaiting document submission |
| **Documents Submitted** | Customer uploaded documents |
| **Under Review** | Being reviewed by compliance team |
| **Approved** | Identity verified successfully |
| **Rejected** | Verification failed or documents invalid |
| **Expired** | Verification window has passed |

### Guided review

The Verifications panel groups the review queue by state and by queue age. Selecting a case opens a review detail beside the queue with a checklist built from the case facts:

- **Identity profile** — whether the legal name and tax id are present.
- **Document evidence** — one row per document on file with its own state (verified/valid, pending, expired, missing or failed), expiry date and optional sample-evidence link; the document rows drive the checklist instead of the case status alone.
- **Liveness score** — the latest face quality score shows beside the case summary so the reviewer sees the stored liveness signal.
- **Risk signals** — one row per stored reason code behind the risk score.
- **Liveness challenge** — an outstanding challenge when the case is in `liveness_required`.
- **Decision readiness** — the explicit point at which a decision may be recorded.

Each row shows its state (verified, pending, needs attention, missing, failed or expired) and a short guidance line. A reviewer must confirm every required row before **Approve** is enabled; **Reject** still requires a reason and **Flag** requires a flag reason. A closed case is shown read-only. Flagging keeps the case open, records the actor/reason in the decision history, and shows a **Flagged** badge until the next decision.

### Loading and empty states

Verifications, documents awaiting signature and certificates use the shared suite state renderer. A request in flight shows skeleton cards or rows announced as a status region; an empty collection names what is missing; a denied request shows a permission message with **Try again**; retrying repeats only the failed request and keeps the active tab.

### Restricted evidence

Evidence is separated from the review card. A reviewer whose role can view evidence sees an opaque reference per document (`restricted://kyc/case/<case>/<n>`) and the document label; the original file stays in the separate documents view. Other authenticated roles see a restriction notice with no document labels, previews or decision controls, and the checklist uses neutral item labels. The decision itself is still appended to the case decision history and the contact timeline.

**Document Types Accepted:**

| Document | Use Case |
|----------|----------|
| **Government ID** | Passport, national ID, driver's license |
| **Proof of Address** | Utility bill, bank statement |
| **Selfie** | Live photo for liveness check |
| **Business Registration** | Company incorporation documents |
| **Tax ID** | CPF, CNPJ, SSN, EIN |

### Digital Signatures

Request and manage electronic signatures:

- **Request** — **New signature request** (shortcut `S`) creates a branch-scoped pending request for a document; when no existing document is chosen, a document row is created for the request.
- **Sign** — Draw on the pad or use keyboard strokes, review the exact document revision and confirm before submitting. Signing stores the stroke image, marks the request `signed`, verifies its document and appends a signed-document hash record. Repeating the action is idempotent.
- **Decline** — Decline an open request; a signed request cannot be declined.
- **Status** — Track who has signed and who is pending; signing actions appear only for pending requests.

**Signature Statuses:**

| Status | Description |
|--------|-------------|
| **Draft** | Signature request being prepared |
| **Sent** | Request sent to signer |
| **Viewed** | Signer opened the document |
| **Signed** | Document electronically signed |
| **Declined** | Signer declined to sign |
| **Expired** | Signature request expired |

### Certificates

Issue and verify digital certificates:

- **Issue** — **Issue certificate** (shortcut `C`) creates a branch-scoped certificate for a subject with an issuer, serial and bounded validity window (1–3650 days).
- **Verify** — Validate an existing certificate; the result reports valid or a localized reason (`expired`, `revoked`, `invalid`).
- **Revoke** — Revoke a certificate after confirmation; the revoked state is shown on reload and can no longer verify as valid.
- **Renew** — Extend a certificate with the existing renewal dialog.
- **Expiry Tracking** — Cards show issued/valid-until dates and an expired/revoked badge.

**Certificate Types:**

| Type | Description |
|------|-------------|
| **Identity Verified** | Confirms identity check passed |
| **Business Verified** | Confirms business registration verified |
| **Accredited Investor** | Confirms investor accreditation |
| **Compliance Cleared** | Confirms regulatory compliance |

### Document Upload

Secure document management for verification:

- **Add document** — Reviewers add a branch-scoped document with type, number, expiry, state and optional evidence path from the review detail.
- **Formats** — PDF, JPEG, PNG, TIFF (evidence paths are relative bot Drive keys or the shipped sample paths).
- **Validation** — Expiry dates classify new documents as expired; states are validated against pending, verified, expired, missing, rejected and failed.
- **Encryption** — TLS in transit; documents are not encrypted at rest by the platform
- **Retention** — Configurable retention policies per document type

### Sample fixture

The sample tenant ships a deterministic KYC fixture (fixed UUID namespace, branch/bot scoped, `ON CONFLICT (id) DO NOTHING`):

- **Two synthetic profiles** (`Sample Customer One`, `Sample Customer Two`) with workflows in `under_review` and `rejected`.
- **Documents** with `verified`/valid, `expired` and `missing` states (`SAMPLE-ID-0001`, `SAMPLE-POA-0002`, `SAMPLE-AGREEMENT-0003`, `SAMPLE-SIGNATURE-0005`, `SAMPLE-SELFIE-0004`).
- **Liveness scores** (`0.92`, `0.41`), one rejection decision with reason, one signed signature with a signed-document hash, one pending signature request, and one valid certificate (`GB-KYC-SAMPLE-0001`).
- **Synthetic evidence files** under `/suite/kyc/samples/` (`sample-id-card.svg`, `sample-proof-of-address.svg`, `sample-selfie.svg`, `sample-agreement.svg`); no real PII, secrets, outbound sends or paid calls. Rerunning the seeder never duplicates rows.

### Status Tracking

End-to-end visibility on every request:

- **Timeline** — Visual timeline of each verification step
- **Audit Trail** — Complete log of all actions taken
- **Notifications** — Alerts for status changes
- **Bulk View** — See all pending verifications at a glance

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `N` | Open the new verification request dialog |
| `S` | Open the new signature request dialog |
| `C` | Open the issue certificate dialog |
| `Escape` | Close the open modal |

---

## KYC via Chat

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Show pending verifications</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Pending verifications: <strong>12 requests</strong></p>
      <p>| ID | Customer | Status | Submitted |</p>
      <p>| KYC-1024 | Acme Corp | Documents Submitted | 2h ago |</p>
      <p>| KYC-1025 | Jane Doe | Pending | 5h ago |</p>
      <p>| KYC-1026 | TechStart Inc. | Under Review | 1d ago |</p>
      <p>Showing 3 of 12. Would you like to review a specific one?</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Request a signature</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Let's send a signature request. Please provide:</p>
      <p>1. <strong>Document</strong> — Which document needs signing?</p>
      <p>2. <strong>Signer</strong> — Email address of the signer</p>
      <p>3. <strong>Message</strong> — Optional message to include</p>
      <p>What document would you like to send for signature?</p>
      <div class="wa-time">10:31</div>
    </div>
  </div>
</div>

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/kyc/verifications` | GET | List verification requests |
| `/api/kyc/verifications` | POST | Create verification request/profile |
| `/api/kyc/verifications/:id` | GET | Get verification details with documents |
| `/api/kyc/verifications/:id` | PUT | Update verification status |
| `/api/kyc/verifications/:id/verify` | POST | Approve verification (`confirmed: true`) |
| `/api/kyc/verifications/:id/reject` | POST | Reject verification (`confirmed: true` + reason) |
| `/api/kyc/verifications/:id/flag` | POST | Flag an open case with a reason |
| `/api/kyc/verifications/:id/documents` | POST | Add or refresh a verification document |
| `/api/kyc/verifications/:id/decisions` | GET | Decision history |
| `/api/kyc/verifications/:id/timeline` | GET | Created, document and decision timeline |
| `/api/kyc/contacts/:contact_id` | GET | Customer KYC pack from CRM |
| `/api/kyc/contacts/:contact_id/request` | POST | Open a check from CRM |
| `/api/kyc/signatures` | GET | List signature requests |
| `/api/kyc/signatures` | POST | Create signature request |
| `/api/kyc/signatures/:id` | GET | Get signature request details |
| `/api/kyc/signatures/:id/sign` | POST | Submit reviewed signature |
| `/api/kyc/signatures/:id/decline` | POST | Decline signature request |
| `/api/kyc/certificates` | GET | List certificates |
| `/api/kyc/certificates` | POST | Issue new certificate |
| `/api/kyc/certificates/:id` | GET | Get certificate details |
| `/api/kyc/certificates/:id/verify` | POST | Verify a certificate |
| `/api/kyc/certificates/:id/revoke` | POST | Revoke a certificate |
| `/api/kyc/certificates/:id/renew` | POST | Renew a certificate |

---

## Related Pages

- [CRM](./crm.md) — Customer data linked to verification records
- [Billing](./billing.md) — Invoice verification-related fees
- [Analytics](./analytics.md) — KYC dashboards and verification metrics

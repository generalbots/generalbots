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

- **Submit** — Start a new verification for a customer
- **Track** — Monitor verification progress in real time
- **Review** — Approve or reject submitted documents
- **Re-Request** — Ask for additional documents if needed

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
- **Document evidence** — one row per document on file, with its state and the requirement to confirm that it belongs to this customer.
- **Risk signals** — one row per stored reason code behind the risk score.
- **Liveness challenge** — an outstanding challenge when the case is in `liveness_required`.
- **Decision readiness** — the explicit point at which a decision may be recorded.

Each row shows its state (verified, pending, needs attention, missing, failed or expired) and a short guidance line. A reviewer must confirm every required row before **Approve** is enabled; **Reject** still requires a reason. A closed case is shown read-only.
Marking the missing-document checklist row cannot substitute for evidence; **Approve** stays unavailable until a document is on file.

### Loading and empty states

Verifications, documents awaiting signature and certificates use the shared suite state renderer. A request in flight shows skeleton cards or rows announced as a status region; an empty collection names what is missing; a denied request shows a permission message with **Try again**; retrying repeats only the failed request and keeps the active tab.
Decision history distinguishes an empty record set from a failed request; a load error is announced separately instead of claiming there are no decisions.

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

- **Request** — Send a signature request to a customer or partner
- **Sign** — Provide your electronic signature on documents
- **Status** — Track who has signed and who is pending
- **Templates** — Use predefined signature templates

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

- **Issue** — Generate certificates for verified customers
- **Verify** — Validate an existing certificate by ID
- **Revoke** — Revoke a compromised or invalid certificate
- **Expiry Tracking** — Monitor certificate expiration dates

**Certificate Types:**

| Type | Description |
|------|-------------|
| **Identity Verified** | Confirms identity check passed |
| **Business Verified** | Confirms business registration verified |
| **Accredited Investor** | Confirms investor accreditation |
| **Compliance Cleared** | Confirms regulatory compliance |

### Document Upload

Secure document management for verification:

- **Upload** — Accept documents via drag-and-drop or file picker
- **Formats** — PDF, JPEG, PNG, TIFF
- **Validation** — Automatic format and size checks
- **Encryption** — TLS in transit; documents are not encrypted at rest by the platform
- **Retention** — Configurable retention policies per document type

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
| `N` | New verification request |
| `S` | Request signature |
| `C` | Issue certificate |
| `Escape` | Close modal |
| `/` | Focus search |
| `Ctrl+F` | Filter verification list |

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
| `/api/kyc/verifications` | POST | Create verification request |
| `/api/kyc/verifications/:id` | GET | Get verification details |
| `/api/kyc/verifications/:id/approve` | POST | Approve verification |
| `/api/kyc/verifications/:id/reject` | POST | Reject verification |
| `/api/kyc/verifications/:id/documents` | POST | Upload verification documents |
| `/api/kyc/verifications/:id/timeline` | GET | Get verification timeline |
| `/api/kyc/signatures` | GET | List signature requests |
| `/api/kyc/signatures` | POST | Create signature request |
| `/api/kyc/signatures/:id` | GET | Get signature request details |
| `/api/kyc/signatures/:id/sign` | POST | Submit signature |
| `/api/kyc/signatures/:id/decline` | POST | Decline signature request |
| `/api/kyc/certificates` | GET | List certificates |
| `/api/kyc/certificates` | POST | Issue new certificate |
| `/api/kyc/certificates/:id` | GET | Get certificate details |
| `/api/kyc/certificates/:id/verify` | POST | Verify a certificate |
| `/api/kyc/certificates/:id/revoke` | POST | Revoke a certificate |

---

## Related Pages

- [CRM](./crm.md) — Customer data linked to verification records
- [Billing](./billing.md) — Invoice verification-related fees
- [Analytics](./analytics.md) — KYC dashboards and verification metrics

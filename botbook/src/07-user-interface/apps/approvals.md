# Approvals 🟡 PREVIEW

Approvals routes a document through reviewers, records decisions against the
exact document revision, and keeps a signed trail through publication. It is a
preview app and is not the chat-level `HUMAN APPROVAL` keyword.

## MVP workflow

The app supports three bounded flows:

1. Create an approval and route parallel reviewers, a sequential approver, and
   an optional electronic signer.
2. Review the bound document revision, then approve, reject, request changes,
   or delegate the current step with a required reason.
3. Sign, publish, verify, and inspect the immutable signed audit trail.

The New approval form sends only populated route steps. A comma-separated
reviewer list becomes the parallel review step; the approver and signer fields
add their respective sequential steps. At least one assignee is required.

## Sample fixture and browser fixture

The deterministic sample fixture covers a draft, an approval in review, an
approval awaiting signature, a signed record, a published records copy, and an
invalidated record whose content changed after signing. Record, decision, and
artifact IDs are derived from the tenant branch and fixture key. Seeding is
idempotent and branch-scoped, and uses synthetic actors only.

The dedicated sample tenant is seeded automatically when the approvals queue is
read. An administrator can seed the signed-in workspace with **Load sample
data**, `?fixture=1`, or `POST /api/approvals/fixture`. The route returns
inserted/skipped counts and record IDs; rerunning it inserts nothing. A
non-administrator receives an explicit forbidden response. The fixture creates
no outbound messages, payments, model calls, or other external side effects.

## Routes and data scope

The app uses authenticated `POST/GET /api/approvals`,
`POST /api/approvals/fixture`, and per-record routes for revision, review,
route, delegate, decide, sign, content updates, SLA checks, publish, and audit
verification. Approval records are scoped to the caller's tenant and active
branch; private review notes are additionally scoped to the reviewer.

The document revision panel compares the exact revision bound to the approval
with the current document hash. Approve, sign, and publish are blocked when
the content changed; reject and request-changes remain available. Published
records are immutable audit copies, not editable documents.

## Limits

The approval store is in memory for the process lifetime. User-created records
are lost on restart; the sample fixture is recreated on the next sample-queue
read. A signature is a signed application record, not a certificate authority.

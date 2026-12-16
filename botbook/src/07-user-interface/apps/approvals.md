# Approvals 🟡 PREVIEW

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/approvals-screen.svg" alt="Approvals Interface Screen" width="960" height="600"></div></figure>

> **Preview application.** Usable today, not yet part of the supported surface.

Approvals routes a document through reviewers, records every decision against
the exact version it was made on, and keeps a signed trail from draft to
publication.

## The document lifecycle

| State | Meaning |
|---|---|
| **Draft** | Created, content hash bound, not yet sent |
| **In review** | Parallel reviewers and/or a sequential approver are working |
| **Approved** | Review passed; the content hash is still the approved one |
| **Awaiting signature** | Ready for the signer |
| **Signed** | Signature recorded |
| **Published** | Copied into the records entry |
| **Invalidated** | Content changed after approval or signature, so the trail no longer matches |

## What the screen does

| Panel | Behaviour |
|---|---|
| **New approval** | Document id, title, class, owner, content, parallel reviewers, sequential approver, signer and step SLA |
| **Pending approvals** | Every approval visible to the caller with its state and current step |
| **Selected approval** | Detail, the exact document revision beside the route, the signed decision trail and the actions valid for that state |
| **Delegate** | Reassigns the current step with a required reason |
| **SLA sweep** | Emits the reminder/escalation events for overdue steps on the server clock; a preview is read-only |

The sweep runs on the server clock: the toolbar sends no timestamp, so only
steps already past their deadline emit a reminder or escalation, each marked
once. **Simulate SLA breach** is a separate read-only preview — it asks what
would be due at +30 days without changing any flag or timestamp.

The queue is grouped by due date (overdue, today, this week, later, no due
date), and the detail shows the active reviewer step with its approvers beside
the exact document revision. The **document revision** panel first reads the
revision bound to the approval (`/api/approvals/{id}/revision`) — the bytes a
decision signs against — and then reads the live document (`/api/docs/{id}`),
hashes it with SHA-256 and compares that hash with the approved
`version_hash`. When the bound revision is readable but the live document is
not, the panel still shows the exact approved text and says the comparison is
unavailable. When the document changed after the route was created, the
panel says *Revision changed*, lists the lines that differ from the reviewer's
previous comparison and blocks approve, sign and publish; reject and request
changes remain available, and **Refresh comparison** re-reads the document.
Approving sends the observed revision hash, so the server refuses a stale
version even if the controls were bypassed.

Opening a case is one navigation at a time. **View** and **Refresh** share a
navigation generation: when a reviewer opens a second case before the first
detail answers, the newer case stays selected, focused and remembered, and a
late response or error from the case they left changes nothing. Decision
controls stay disabled until the requested case has resolved.

Decisions are typed: approve, reject, request changes, sign and publish. A
rejection or a change request requires a reason. Approving or signing a version
whose content hash no longer matches is refused, which is why editing content
invalidates the approval instead of silently keeping a stale signature. A
failed decision keeps the typed actor, reason, comment and hash in the form.

**Edit content** opens a dedicated editor for the selected approval. It loads
the live document (`/api/docs/{id}`) or, when that read is unavailable, the
revision captured with the approval, and names the revision it is bound to.
Saving re-reads the record, refuses a revision that moved meanwhile and sends
only the text in the editor; the New approval draft is never read. Opening,
cancelling or saving unchanged content sends no `update-content` request. On a
routed approval the editor states before the save that the current review and
signatures will no longer apply.

## Private review workspace

The review point keeps three kinds of text apart:

| Text | Audience | Stored where |
|---|---|---|
| **Private working note** | The signed-in reviewer only | `reviewer` state keyed by tenant, case and actor |
| **Decision reason** | The signed trail, requester and auditors | Inside the signed decision |
| **Outward message** | Requester and anyone allowed to read the trail | Inside the signed decision |

The private note has its own audience badge, the case revision it was written
against and the actions the caller may take. It is not sent to Chat, not copied
into the decision, and cannot be read through another case or another reviewer.
A session refresh restores it for the same case; switching cases clears the
visible text immediately.

When a peer acts or the document changes, the note is preserved and the panel
shows the note revision beside the current revision and the peer's signed
decisions. Consequential actions stay blocked until the reviewer acknowledges
the current revision. The panel also states whether the work is merely saved or
the reviewer's decision was accepted and signed.

## Routes

The app uses `POST/GET /api/approvals`, the exact revision at
`GET /api/approvals/{id}/revision`, the private review point at
`GET /api/approvals/{id}/review`, `PUT/DELETE /api/approvals/{id}/review/note`
and `POST /api/approvals/{id}/review/acknowledge`, then the per-approval
`route`, `delegate`, `decide`, `sign`, `update-content`, `check-sla`, `publish`
and `verify` routes. The generated list is
[API / approvals](../../08-rest-api-tools/generated/api-approvals.md) and the
state machine lives in `botserver/crates/botconsent/src/approvals/`.

## Opening it

Approvals is a **preview** application. Turn on the **Preview** switch in the
left sidebar, then open **Approvals** from the app menu.

## Limits

- This is the document approval workflow; it is not the chat-level
  `HUMAN APPROVAL` keyword or the marketing campaign approval path.
- A signature covers the canonical content; it is not a certificate authority.
- Published records are an audit copy, not a second editable document.

## See Also

- [Admin](./admin.md) — Compliance controls and evidence (API)
- [Docs](./docs.md) - The documents under review
- [Consent system](../../13-ai-os/consent-system.md) - Consent and audit storage
- [Apps overview](./) - Stability classification for the whole suite

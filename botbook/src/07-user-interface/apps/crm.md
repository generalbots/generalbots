# XRM — MVP sample contract

XRM is the customer relationship workspace for accounts, contacts, leads and
deals. The sample tenant provides a deterministic, branch-scoped dataset so a
new workspace can exercise the three MVP flows without external services or
real customer data.

## MVP sample data

The boot-time `botsampledata` fixture retains the two existing sample accounts
and contacts, then adds:

- the `Sample business pipeline` with New, Qualified, Proposal, Negotiation,
  Won and Lost stages;
- two leads linked to the sample accounts and contacts;
- open, won and lost deals with stage probabilities and a lost reason;
- follow-up activities, account/lead notes, one Needs You task and the proposal
  attachments registry.

Rows are derived from the sample branch and use stable UUIDs. Re-running the
seed reuses natural-key records or the same deterministic IDs, so it does not
duplicate the fixture. The attachment is only a registry row under the
branch-scoped `xrm/<deal>/` Drive path; it does not upload, send or publish
anything.

## Three browser flows

1. Open Accounts or Contacts, inspect a seeded record, and create or edit a
   record. The list and detail state must survive reload.
2. Open Pipeline, move the open deal between persisted stages, and reload the
   board. The stage probability and weighted forecast must reflect the saved
   state; terminal Won and Lost stages retain their terminal semantics.
3. Open Leads or Needs You, inspect the two seeded leads, review the activity
   and note, and open the proposal attachment registration. Empty, failed and
   permission-denied states remain explicit and localized.

The fixture is synthetic only: it contains no credentials, real PII, outbound
messages, payments, VM starts or paid model calls.

## Selling-organization customer timeline

XRM also includes a provider workspace for authorized seller staff. It lists
the selling organizations granted to the signed-in user and can filter the
commercial timeline by customer. Events include signup, quote, order, payment,
renewal, refund, provisioning and subscription changes. Each entry shows its
date, owner, source and offer revision when available, with quote, invoice and
service links only when the server supplies an allowed Suite path.

Timeline access follows the seller grant and operating-branch scope. It does
not expose a buyer's private CRM, documents, prompts or conversations. Missing
projection state appears as a review item. An authorized operator can request a
retry with an audit reason. The retry queues synchronization work and does not
repeat a payment. Empty, denied and unavailable states are visible in the app.

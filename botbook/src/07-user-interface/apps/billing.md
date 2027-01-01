# Billing

Billing's invoice balance review shows manual payments and eligible imported
bank credits together. Opening the review, previewing a match, or canceling it
does not change the invoice. A reviewer must explicitly select a posted credit
and confirm the allocation; the preview shows the before and after balance.

Imported credits keep their masked account, booking date, safe payer/reference
evidence and review history. Provider-feed references are preserved for
matching an existing payment without recording a second receipt. Pending,
outgoing, cross-branch, incompatible-currency and overpayment candidates are
not posted. A failed credit load announces the unavailable state to assistive technology while leaving manual balance review available.

## Check a subscription payment

Compare the amount due today and the currency on the accepted quote with the
processor receipt. A completed checkout can still be waiting for payment.
Refresh the invoice before retrying a charge.

When a trial includes a setup fee, the first payment covers only that fee.
The invoice shows a partial payment and the remaining balance. Check the
recurring amount and next charge date separately. The setup fee should appear
only once. If the receipt belongs to a different seller, order or subscription,
keep it for review and avoid collecting a second payment.

## Check a renewal or refund

Match the provider invoice ID to the seller branch and subscription before
recording a manual adjustment. A buyer may use the same email with multiple
sellers. Check the payment currency and full invoice total when a signed
renewal payment has not appeared. A mismatched payment leaves the balance
unchanged.

For a partial refund, compare the individual refund ID and amount with the
provider record. The charge's cumulative refund total includes earlier
refunds. For example, a new JPY 250 refund after a JPY 200 refund reduces
the paid balance by JPY 250. A delayed payment notification must leave
that refund in place.

## Seller reconciliation

The Reconciliation tab summarizes the signed-in seller branch by currency and
period. It displays opening balance, invoices, credits, payments, returned
payments and closing balance using the report's stated sign convention. CSV
and ledger PDF exports use the same filters. The unmatched provider-event
queue shows event state and settlement context. Reviewers can inspect audit
history, save a correction with a reason, retry a ready event, or hold it for
review. These actions are scoped to the current seller branch and record an
audit entry. A reconciliation retry writes an idempotent ledger posting. It
does not charge a payment method.

## Cloud checkout and settlement

A Cloud checkout review shows the seller, legal issuer, offer revision,
itemized lines, amount due now, recurring amount and next charge from the
server quote. Confirming uses that quote revision and a per-quote idempotency
key, so a retry or reload keeps one order and invoice. Each seller's quote is
bound to that seller's settlement account and environment; returning from the
processor verifies the same seller, account, offer revision and invoice before
the invoice changes state. Missing settlement configuration blocks paid sales.

## Partner quota revisions

A pinned partner quota belongs to the customer organization and, when
specified, its branch. Publishing a new offer revision leaves existing pins
unchanged. Repeating a pin for another customer or branch fails. An approved
operator tier still has finite limits, including a concurrency ceiling.
Branch quota settings can lower a pinned limit. A higher or unlimited branch
setting cannot raise the allowance on the pinned partner revision.

A partner offer revision can carry a structured quota policy validated against
the platform safety ceilings when it is published. On quote checkout, both the
browser return and the webhook settlement store the accepted
`partner:<offer_id>:<revision>` plan key on the customer subscription and pin
that revision's immutable quota snapshot to the contract. Later revisions do
not change the pinned limits. Provider staff with Products read access can
review the offer-publication and contract-pin audit history at
`GET /api/cloud/provider/workspaces/:provider_org_id/plans/audit`.

The organization creation guard counts pending reservations against the
pinned allowance for bots, users, apps and knowledge base documents.
Workspace creation uses the bot allowance. A missing or mismatched partner
pin prevents creation.

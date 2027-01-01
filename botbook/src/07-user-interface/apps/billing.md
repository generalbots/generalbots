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

Test events stay visible in the review queue and audit history. Their postings
do not change invoice balances or contribute to the financial totals in the
report, CSV or ledger PDF. An applied test event does not confirm a payment.

After changing the date range or currency, choose **Check reconciliation**.
The new filter clears the selected event and any unsaved review fields.
Select an event from the refreshed queue and verify its ID before entering
a correction. Two payments can have the same amount and currency.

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

The pinned snapshot is also enforced by runtime metering: the Drive storage
ledger resolves the active contract pin and caps writes at the pinned
`storage_bytes` limit (falling back to the catalog plan only when no partner
pin exists), and the LLM budget ledger reserves turns against the pinned
token/day, token/month, spend/day and spend/month limits. Unknown, tampered or
unpinned partner contracts and missing pins fail closed instead of falling back
to Free or unlimited capacity. Provider staff define the structured
`quota_policy` in the provider workspace offer form, review the validated
policy and its SHA-256 on each offer, and load the publication/pin audit
entries from the workspace Products panel.

## Plan entitlement overages

The entitlement reconciliation job runs at boot and every 15 minutes. It
recomputes each organization's plan identity from the explicit `plan_key`,
counts bots, users, workspaces, apps and knowledge-base documents (including
legacy KB rows), and persists over-limit organizations in
`organization_entitlement_overages` as grandfathered rows so they cannot add
another unit. Missing or unknown contract plan keys are recorded in
`entitlement_plan_review` for operator follow-up instead of being guessed from
the free-text description.

When overages or plan reviews exist, the job emits a warning log line
`entitlement_reconciliation ...` followed by one stable line per row:
`org=<uuid> branch=<uuid|org> plan=<plan> resource=<key> used=<n> limit=<n|unlimited> excess=<n>`
and `plan_review org=<uuid> branch=<uuid|org> subscription=<uuid|none> reason=<reason> description=<text>`.
Operators can also read the persisted list through
`botbilling::entitlements::list_entitlement_overages_with_pool` and serialize a
reconciliation result with `overage_report_json` or render it with
`operator_report`. A later run clears rows that are back within limits, and
re-running the job is idempotent.

## AI subscription usage and credits

Seller AI offers publish immutable rate revisions. A customer subscription
locks its sold revision, so a later seller price change never re-rates an
existing subscription, and a quote from another seller or offer cannot be
confirmed against it. The customer ledger keeps the seller organization and
branch on every usage entry; a seller only reads aggregate settled usage for
its own organization, while detailed balances remain restricted to the
customer's exact branch.

A hosted inference attempt reserves units before the provider call. Settling
uses the stored allocation order (included, then prepaid, then consented
overage) and the stored rate, and a repeated confirmation on the same
operation does not consume or charge twice. When the final unit is contested,
only one reservation succeeds. When provider usage is unknown, the entry stays
in pending review so the hold is neither billed nor silently dropped; review
can confirm the actual units and release the rest. Failed, cancelled or
stopped attempts release their full hold with zero charge and restore active
credits.

Top-ups post only from verified payments. Replaying the same processor,
environment, settlement account and payment ID returns the original settlement
instead of creating a second bucket. Refunds and corrections carry an
idempotency key tied to the exact customer, seller, subscription, bucket,
currency and units; changing the refund amount or scope conflicts instead of
replaying or adding credits. Refunds cannot exceed the remaining balance.
Period rollover expires only due buckets that are not held by an active
reservation; the held units settle or release against the expired bucket
without becoming spendable in the new period. Usage summaries and ledger views
exclude prompts, responses, attachments, keys and other secret material.

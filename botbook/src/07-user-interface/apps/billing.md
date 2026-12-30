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

## Partner quota revisions

A pinned partner quota belongs to the customer organization and, when
specified, its branch. Publishing a new offer revision leaves existing pins
unchanged. Repeating a pin for another customer or branch fails. An approved
operator tier still has finite limits, including a concurrency ceiling.
Branch quota settings can lower a pinned limit. A higher or unlimited branch
setting cannot raise the allowance on the pinned partner revision.

The organization creation guard counts pending reservations against the
pinned allowance for bots, users, apps and knowledge base documents.
Workspace creation uses the bot allowance. A missing or mismatched partner
pin prevents creation.

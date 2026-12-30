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

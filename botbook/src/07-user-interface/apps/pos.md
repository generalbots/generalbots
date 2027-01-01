# Point of Sale

Point of Sale (POS) is the branch-scoped register at
`/suite/pos/pos.html`. It sells catalog or standalone register products,
records the payment method, links a named sale to an existing XRM customer or
account, and hands the sale to XRM/Billing without ever creating a customer or
charging a second time.

## Checkout and recovery

1. Pick products from the branch catalog or scan a SKU, select a payment method
   (`cash`, `card` or `pix`) and confirm the order.
2. A confirmation uses one `client_reference`. Repeating it after a lost
   response returns the recorded sale instead of inserting another order.
3. A named sale selects an existing branch-scoped contact and/or account; an
   empty selection stays an anonymous walk-in and is never invoiced.
4. A named sale shows the XRM order, Billing invoice and recorded receipt links
   on the receipt. A pending link can be retried from the receipt or order
   history with **Retry linking**.

The receipt also shows **Method recorded; settlement not confirmed**. A POS
sale stores a `billing_payments` row with status `recorded`; it does not claim
the money settled and does not change the invoice balance (`amount_paid` stays
unchanged until Billing posts an allocation).

## Order history and lifecycle trace

The **Order history** panel lists branch orders with status, payment method,
total and handoff state. **View receipt** restores the stored receipt.

The receipt shows **Lifecycle trace** and loads
`GET /api/pos/orders/:id/lifecycle`, a branch-scoped trace of the sale's real
downstream state:

- **sale** — status, total, tax, currency and timestamp.
- **customer** — linked contact/account or walk-in.
- **handoff** — XRM order, Billing invoice, payment receipt and pending step.
- **settlement** — `method_recorded`, never confirmed by the register.
- **receipt** — Billing payment status (`recorded`) and reference.
- **invoice** — invoice status, total, `amount_paid` and `amount_due`.
- **banking** — `not_posted`; bank credits are matched explicitly in Billing
  credit review and POS never posts a credit.
- **fiscal** — `not_integrated`; this sale path issues no fiscal document.
- **returns** — locally recorded return lines and totals.
- **reversals** — local reversal status.
- **shift_close** — linked shift summary when closed.

## Returns, reversals and shift close

These lifecycle actions are local POS records with explicit boundaries. They
never mutate a settled invoice balance, post a bank transaction or issue a
fiscal document.

- **Record full return** posts the sold lines to
  `POST /api/pos/orders/:id/returns`. The endpoint also accepts partial line
  quantities, rejects returns beyond the remaining sold quantity, records an
  idempotent `client_reference`, moves the order to `partially_returned` or
  `returned`, and returns `not_posted` boundaries for the Billing credit note,
  payment refund, bank and fiscal document. Inventory restock is not performed
  by this lifecycle path.
- **Record reversal** posts to `POST /api/pos/orders/:id/reversals`. Cash
  reversals record status `recorded`; card/Pix reversals record
  `pending_settlement` because no payment provider is connected from POS. The
  Billing payment and invoice `amount_paid` stay unchanged; bank posting and
  fiscal documents are not performed.
- **Close shift** posts to `POST /api/pos/shifts/close`. It summarizes orders
  created since the last closed shift (counts, gross, unreversed completed net
  and totals by payment method), links those orders to the shift and records
  `summary_only_no_bank_or_fiscal_posting`. No bank deposit or fiscal receipt
  is posted.

Localized lifecycle strings live in `botlib/locales/*/pos.ftl` for all ten
locales.

## API contract

| Route | Purpose |
|---|---|
| `GET /api/pos/products`, `POST /api/pos/products` | Branch catalog |
| `GET /api/pos/orders?client_reference=…`, `POST /api/pos/orders` | History/recovery and checkout |
| `GET /api/pos/orders/:id` | Order receipt |
| `POST /api/pos/orders/:id/handoff` | Idempotent XRM/Billing link retry |
| `GET /api/pos/orders/:id/lifecycle` | Sale-through-fiscal trace and boundaries |
| `POST /api/pos/orders/:id/returns` | Local full/partial return record |
| `POST /api/pos/orders/:id/reversals` | Local payment reversal record |
| `POST /api/pos/shifts/close` | Local shift summary |

Every route requires an authenticated session and filters by the verified
workspace branch. Anonymous callers are refused. Cross-branch orders,
customers, invoices and returns are not visible.

## Sample data

The POS sample fixture is deterministic, branch-scoped and idempotent. It seeds
two sellable products (not `gb-sample-*`), open and closed sessions, and three
sample orders covering walk-in/cash, pending handoff/card and failed
handoff/Pix. Real tenants receive no sample rows. Sample data performs no
outbound calls, payment capture or VM start.

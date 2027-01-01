# Retail

Retail manages branch stock, prices, promotions, suppliers and replenishment
work. It is a branch-scoped business app; the stock and inventory tabs use the
same branch selector as the dashboard.

## Supported flows

In **Branches**, use **Edit** on the branch row. The button follows the suite language, including **Editar** in Portuguese and **Modifier** in French.

1. **View branch stock and low-stock status** — choose a branch, inspect on-hand,
   reserved and available quantities, and follow a low-stock alert to the stock
   row.
2. **Manage pricing rules and promotions** — edit a branch pricing rule, create
   or update a promotion, and reload the app to verify the saved values.
3. **Track inventory movement, supplier and reorder** — record an inbound or
   outbound movement, review the movement history, create a reorder for a
   supplier, and update its status.

The app keeps loading, empty, unavailable and permission-denied states distinct;
an unavailable inventory source is never shown as zero stock.

## Sample data and scope

The dedicated sample tenant is seeded during normal `botsampledata` startup by
the Retail fixture hook. The fixture is branch-scoped, synthetic and idempotent:
it contains two retail branches, four stock rows with one low-stock item, three
price rows, active and expired promotions, one supplier, two movements and one
planned reorder. Stable row IDs and conflict-safe inserts make a rerun safe and
allow an interrupted seed to repair its missing rows. No real PII, credentials,
payments, outbound messages or external calls are used.

When an operator enables the branch sample pack, it prepares the Retail and
point-of-sale tables even if nobody has opened either app yet. The pack
contains 14 Retail rows and five point-of-sale rows. Running it again reuses
the existing sample bot, including on a Free plan at its bot limit.

The fixture's rows are owned by these tables:

- `retail_branches`, `retail_product_stock`, `retail_product_prices`
- `retail_promotions`, `retail_suppliers`, `retail_stock_movements`
- `retail_reorders`

All reads and writes resolve the signed-in workspace first. A selected retail
branch must belong to that workspace; cross-branch requests return a clear
authorization error.

## API contract

The suite uses authenticated routes for branches, stock, top products, order
summary, promotions, suppliers, prices, movements and reorders. Branch and
promotion edits use their per-record `PUT` routes; movement and reorder creation
use `POST`, and reorder status changes use `PUT`. Request validation rejects
empty identifiers, invalid quantities, invalid dates and negative prices.

Retail mutations do not charge a payment method, send a message or call a paid
provider. The fixture is for local/sample data only; production tenants receive
no rows from it.

## POS and settlement boundary

Retail shares the branch sample pack with the Point of Sale register (see
`pos.md`). Inventory movements recorded by a POS sale use
`reference_type = 'pos_order'`; standalone register stock stays mirrored on
`pos_products` and managed Products stock stays authoritative in `products`.

A named POS sale hands off to an XRM order, a Billing invoice and a
`billing_payments` receipt with status `recorded`. The register records the
payment method only: `amount_paid` remains unchanged until Billing explicitly
posts an allocation or bank credit. Returns, reversals and shift close are
recorded locally by POS with explicit `not_posted` / `not_integrated`
boundaries; Retail does not post Billing credit notes, bank deposits or fiscal
documents either. The POS lifecycle trace is available at
`GET /api/pos/orders/:id/lifecycle`.

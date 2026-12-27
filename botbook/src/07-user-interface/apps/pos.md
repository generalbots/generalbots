# POS 🟡 PREVIEW - Point of Sale

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/pos-screen.svg" alt="POS Interface Screen" width="960" height="600"></div></figure>

> **Retail checkout inside the suite.**

POS is the point-of-sale surface: a product grid, a cart, and a confirm step
that posts an order. It is not a payment gateway — cash, card and Pix are
method labels carried on the order, not an integration that moves money.

## Products

The product list is read from `/api/pos/products` for the authenticated
branch; SKUs are unique per branch, not across branches. Each register row
(`pos_products`) is mapped to a sellable Products item by its stored
`product_id` or, while that link is not stored, by an exact SKU inside the same
branch. Names are never matched. A register row whose stored mapping is missing,
or whose SKU matches more than one Products item in the branch, is shown as
**Unavailable** rather than sold from a guess. A register row with no Products
match stays a standalone register item whose stock is the branch-local
`pos_products.stock`. Branch Products of type `physical`, `product` or
`service` that have no register row are also offered in the grid.

The toolbar has a search input and category chips derived from each product's
`category`. Stock labels show **Sample data**, **Unavailable**, **Unlimited**
(negative stock), **Out of stock** (zero stock), `{count} left` (up to five) or
`{count} in stock`. Out-of-stock, unavailable and sample rows cannot be added.
Clicking a product adds it to the cart. The goal button on a product opens the
shared goal picker and links the product to a goal.

Search stays focused after it starts, and `Enter` adds the product whose SKU
matches the typed or scanned code exactly; if no SKU matches, the first visible
product is added when it is sellable. A keyboard-wedge barcode scanner works
without a driver: it types the code and presses `Enter`. When focus has left the
field, a printable key drops it back into search, `/` or `F2` focuses search,
and `Escape` clears the query. Sample, unavailable and out-of-stock rows are
refused with their reason. There is no camera or dedicated scanner integration.

Creating a register product (`POST /api/pos/products`) accepts an explicit
`product_id` (aliases `products_item_id` and `linked_product_id`) or, without
one, stores an exact same-branch SKU match. A duplicate SKU in the branch, an
ambiguous SKU, or a mapping to a Products item outside the branch is refused
with `409 Conflict`.

## Cart and checkout

| Control | Behaviour |
|---|---|
| Quantity +/− | increments or decrements while stock allows; going below one removes the line |
| Quantity field | type a whole quantity inside the current stock range and press Enter or leave the field; an invalid, blank, fractional or over-stock entry keeps the committed line, total and Undo history, and shows the allowed range inline; `Escape` restores the committed value; an explicit zero removes the line |
| Remove | drops the line |
| Undo | restores the previous cart state (up to 20 changes) |
| Totals | subtotal, the configured **tax rate** and the total, computed in the browser for display and recomputed by the server before commitment |
| Tax rate | editable percentage (default 0), remembered in the browser for the next session; for carts made only of Products-mapped items the server checks the submitted tax against each item's `tax_rate` (values above 1 are treated as a percentage, otherwise as a fraction) |
| Payment method | **Cash**, **Card** or **Pix** |
| Customer / Account | optional existing branch-scoped XRM records; empty values keep an anonymous walk-in |
| Confirm Order | `POST /api/pos/orders` with `items[]`, `subtotal`, `tax`, `total`, `payment_method`, `client_reference`, `contact_id`, `account_id`, `currency` |
| Clear Cart | empties the cart without posting |

A quantity edit is validated as a whole value before it can change the cart
(`botui/ui/suite/pos/pos-quantity.js`). While an entry is unresolved, the input
carries `aria-invalid` and an inline message naming the item and the accepted
range, and **Confirm Order** is refused with that explanation. The committed
line, the total, the `sessionStorage` recovery record and the Undo stack do not
change until a valid number is committed.

Checkout is server-authoritative. In one transaction the server locks each
selected branch row, maps it to the sellable Products item, and validates price,
active state, sample status, finite stock and (for managed items) tax against
the stored catalog. Several register rows that map to the same Products item
with the same price are merged before stock is checked, so the combined quantity
is compared with and decremented from stock once; alias rows with different
prices are not merged and fail the price check. A managed sale decrements
`products.stock_quantity`, mirrors `pos_products.stock`, and records a stock
movement; negative stock means unlimited and is left unchanged. A standalone
register item decrements its branch-local `pos_products.stock`. Any rejection
rolls back the whole transaction: no order, stock change or movement is written.

The server refuses a stale or invalid cart with a stable code (`409` except
where noted):

| Code | Meaning |
|---|---|
| `pos-stale-price` | product price changed, or one item was submitted with two prices |
| `pos-stale-tax` | submitted tax differs from the managed items' tax |
| `pos-stale-total` | submitted total differs from the authoritative subtotal plus tax |
| `pos-out-of-stock` | stock is zero |
| `pos-insufficient-stock` | requested quantity exceeds remaining stock |
| `pos-item-inactive` | register row or Products item is inactive |
| `pos-item-unavailable` | mapping is missing or unreadable, or the item is unavailable |
| `pos-item-ambiguous` | more than one Products item in the branch has the row's SKU |
| `pos-sample-item` | the row is sample data and cannot be sold |
| `pos-invalid-quantity`, `pos-invalid-price`, `pos-invalid-tax`, `pos-invalid-total`, `pos-invalid-reference`, `pos-invalid-request` | malformed request (`400`) |

A recoverable `4xx` response leaves the cart unchanged, clears the pending
marker, announces the reason (including the current price or available
quantity) and reloads the catalog for review. A successful post clears the cart,
reloads the product list and shows a receipt with a toast confirmation. A post
with no response keeps the cart and pending marker and asks the server whether
the sale exists before allowing another charge, so a lost reply cannot create a
second order.

A named sale keeps its selected XRM customer/account, branch, currency, lines,
tax and total, and links to one XRM order, one Billing invoice with the POS
lines and a recorded Billing receipt reference. Retrying the same
`client_reference` returns the same linked records. If a downstream handoff
fails the sale stays recorded with the pending step named in the receipt and a
**Retry linking** action; completed payments are never replayed. A walk-in has
no customer, XRM order or invoice, and is never invoiced automatically. Cash,
Card and Pix only record the payment method; settlement stays unconfirmed and a
bank credit is reconciled against the receipt rather than creating a second
sale. Returns, reversals and shift close are not linked to this sale path yet.

## Sample data

POS has no local sample mode. Sample products come from **Settings › Sample**:
enabling the **Store** group activates the branch-scoped `botsampledata` POS
pack in the owner's branch. The pack creates `gb-sample-*` register products
(category `sample`) and sample orders in the branch; `/api/pos/products` marks
the products with `sample: true` so the grid shows **Sample data**, and the
sample orders appear in order history. The sample products are display-only:
clicking or scanning them is refused, and checkout rejects them with
`pos-sample-item` until sample data is cleared in Settings.

Turning the Store group off, or turning all samples off, clears only the
registered POS sample rows and leaves edited rows and other sample groups
untouched. The POS pack remains while another active sample run in the same
branch still has the Store group enabled. Separately, the dedicated sample
branch seeds its own deterministic fixture of sellable `POS-DEMO-*` products and
sample orders when that branch exists; those rows are scoped to the sample
branch and deliberately do not use the `gb-sample-*` prefix.

## Recovery

The cart is saved in `sessionStorage` for the current window after every change.
Reloading the POS fragment restores the cart and the chosen payment method. A
confirmation with no response is stored with the cart too; on reload the POS
queries `GET /api/pos/orders?client_reference=…` and shows the receipt if the
sale was recorded. Every retry sends the same `client_reference`, and the server
returns the existing order instead of inserting a duplicate; reusing a reference
with different lines, quantities, prices, payment method, tax or total is
refused with `pos-reference-conflict`. Cart changes are locked while an
unconfirmed sale waits for its status check.

## What it does not do

- **No printable or emailed receipt** — the sale receipt is an on-screen status with its Billing receipt reference and can be reopened from the branch **Order history**; there is no print or email action.
- **No split or partial payment** — one method per order.
- **No card/Pix gateway call** — choosing Pix or Card only records the method.
- **No POS returns, payment reversals or shift close** — those paths are not linked to a sale yet.

## API

| Method | Path | Purpose |
|---|---|---|
| GET, POST | `/api/pos/products` | list the branch catalog (mapped register rows, standalone rows and sellable Products; marks sample rows) / create a register product with optional Products mapping |
| GET, POST | `/api/pos/orders` | list branch orders (optionally `?client_reference=…`) / create an order with authoritative price, stock, tax and total validation |
| GET | `/api/pos/orders/:id` | one branch-scoped order |
| POST | `/api/pos/orders/:id/handoff` | retry the pending XRM/Billing handoff for a named order |

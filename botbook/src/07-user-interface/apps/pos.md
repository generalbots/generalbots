# POS 🟡 PREVIEW - Point of Sale

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/pos-screen.svg" alt="POS Interface Screen" width="960" height="600"></div></figure>

> **Retail checkout inside the suite.**

POS is the point-of-sale surface: a product grid, a cart, and a confirm step
that posts an order. It is not a payment gateway — cash, card and Pix are
method labels carried on the order, not an integration that moves money.

## Products

The product list is read from `/api/pos/products`. The toolbar has a search
input and category chips derived from each product's `category`; a product with
zero stock is marked out of stock and cannot be added. Clicking a product adds
it to the cart. The goal button on a product opens the shared goal picker and
links the product to a goal.

Search stays focused after it starts, and `Enter` adds the product whose SKU
matches the typed or scanned code exactly; if no SKU matches, the first visible
product is added. A keyboard-wedge barcode scanner works without a driver: it
types the code and presses `Enter`. When focus has left the field, a printable
key drops it back into search, `/` or `F2` focuses search, and `Escape` clears
the query. There is no camera or dedicated scanner integration.

## Cart and checkout

| Control | Behaviour |
|---|---|
| Quantity +/− | increments or decrements while stock allows; going below one removes the line |
| Quantity field | type a whole quantity inside the current stock range and press Enter or leave the field; an invalid, blank, fractional or over-stock entry keeps the committed line, total and Undo history, and shows the allowed range inline; `Escape` restores the committed value; an explicit zero removes the line |
| Remove | drops the line |
| Undo | restores the previous cart state (up to 20 changes) |
| Totals | subtotal, the configured **tax rate** and the total, all computed in the browser |
| Tax rate | editable percentage (default 0), remembered in the browser for the next session |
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

After a successful post the cart is cleared, the product list is reloaded and a
toast confirms the order. A post with no response keeps the cart and asks the
server whether the sale exists before allowing another charge, so a lost reply
cannot create a second order.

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

## Sample mode

**Load sample products** swaps the product grid for two synthetic products. The
demonstration starts from an empty cart with its own undo history; the working
basket, totals, payment selection and checkout reference are parked while it
runs. **Exit sample mode** restores them as they were, and no demo line, undo
step or saved cart can reach a normal checkout. Confirm stays disabled during
the demonstration and refuses a cart that still contains a demo line. Switching
is refused while an order is submitting or waiting for its status check.

## Recovery

The cart is saved in `sessionStorage` for the current window after every change.
Reloading the POS fragment restores the cart and the chosen payment method. A
demonstration cart is never saved: reloading while sample mode is on restores
the pre-demo basket. A confirmation with no response is stored with the cart
too; on reload the POS queries `GET /api/pos/orders?client_reference=…` and
shows the receipt if the sale was recorded. Every retry sends the same
`client_reference`, and the server returns the existing order instead of
inserting a duplicate. Cart changes are locked while an unconfirmed sale waits
for its status check.

## What it does not do

- **No printable or emailed receipt** — the sale receipt is an on-screen status with its Billing receipt reference; there is no print, email or receipt history.
- **No split or partial payment** — one method per order.
- **No card/Pix gateway call** — choosing Pix or Card only records the method.
- **No POS returns, payment reversals or shift close** — those paths are not linked to a sale yet.

## API

| Method | Path | Purpose |
|---|---|---|
| GET, POST | `/api/pos/products` | list / create products |
| GET, POST | `/api/pos/orders` | list (optionally `?client_reference=…`) / create orders |
| GET | `/api/pos/orders/:id` | one order |
| POST | `/api/pos/orders/:id/handoff` | retry the pending XRM/Billing handoff for a named order |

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
| Quantity +/− | increments or decrements while stock allows |
| Quantity field | type a quantity and press Enter; zero removes the line |
| Remove | drops the line |
| Undo | restores the previous cart state (up to 20 changes) |
| Totals | subtotal, the configured **tax rate** and the total, all computed in the browser |
| Tax rate | editable percentage (default 0), remembered in the browser for the next session |
| Payment method | **Cash**, **Card** or **Pix** |
| Confirm Order | `POST /api/pos/orders` with `items[]`, `subtotal`, `tax`, `total`, `payment_method`, `client_reference` |
| Clear Cart | empties the cart without posting |

After a successful post the cart is cleared, the product list is reloaded and a
toast confirms the order. A post with no response keeps the cart and asks the
server whether the sale exists before allowing another charge, so a lost reply
cannot create a second order.

## Recovery

The cart is saved in `sessionStorage` for the current window after every change.
Reloading the POS fragment restores the cart and the chosen payment method. A
confirmation with no response is stored with the cart too; on reload the POS
queries `GET /api/pos/orders?client_reference=…` and shows the receipt if the
sale was recorded. Every retry sends the same `client_reference`, and the server
returns the existing order instead of inserting a duplicate. Cart changes are
locked while an unconfirmed sale waits for its status check.

## What it does not do

- **No receipt generation** — no print, email or receipt history.
- **No split or partial payment** — one method per order.
- **No card/Pix gateway call** — choosing Pix or Card only records the method.

## API

| Method | Path | Purpose |
|---|---|---|
| GET, POST | `/api/pos/products` | list / create products |
| GET, POST | `/api/pos/orders` | list (optionally `?client_reference=…`) / create orders |
| GET | `/api/pos/orders/:id` | one order |

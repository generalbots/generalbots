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

## Cart and checkout

| Control | Behaviour |
|---|---|
| Quantity +/− | increments or decrements while stock allows |
| Remove | drops the line |
| Totals | subtotal, the configured **tax rate** and the total, all computed in the browser |
| Tax rate | editable percentage (default 0), remembered in the browser for the next session |
| Payment method | **Cash**, **Card** or **Pix** |
| Confirm Order | `POST /api/pos/orders` with `items[]`, `subtotal`, `tax`, `total`, `payment_method` |
| Clear Cart | empties the cart without posting |

After a successful post the cart is cleared, the product list is reloaded and a
toast confirms the order. A post with no response keeps the cart and asks the
server whether the sale exists before allowing another charge, so a lost reply
cannot create a second order.

## What it does not do

- **No receipt generation** — no print, email or receipt history.
- **No split or partial payment** — one method per order.
- **No barcode scanner** and no keyboard-shortcut layer.
- **No card/Pix gateway call** — choosing Pix or Card only records the method.

## API

| Method | Path | Purpose |
|---|---|---|
| GET, POST | `/api/pos/products` | list / create products |
| GET, POST | `/api/pos/orders` | list / create orders |
| GET | `/api/pos/orders/:id` | one order |

# Retail 🟡 PREVIEW

> **Preview application.** Usable today, not yet part of the supported surface.


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/retail-screen.svg" alt="Retail Interface Screen" width="960" height="600"></div></figure>

Retail is the operations view for shops that hold stock in more than one place: store branches, stock levels and movements, pricing rules and product prices, promotions, suppliers and reorder planning in one screen.

## What it does

| Capability | Detail |
|---|---|
| **Branches** | Create and edit store branches with a code (for example `BR-01`), name, address, manager, status and stock value; each branch carries its own pricing rules |
| **Stock** | On-hand, reserved, available and minimum quantities per branch and SKU, with status and a SKU/product search; Retail stock rows are merged with POS inventory, with the Retail row taking precedence for the same store/SKU |
| **Stock movements** | Record **Inbound**, **Outbound**, **Transfer**, **Adjustment** or **Return** movements with a signed quantity, reason and reference; the stock reading and movement log change in one transaction |
| **Pricing and product prices** | Branch pricing rules are created and edited from the Pricing tab; **Product Prices** lists tier prices with minimum quantity, price and validity window |
| **Promotions** | Create and edit a promotion with percent, fixed or BOGO type, discount, validity dates, status and optional branch scope; **Pause**/**Activate** toggles an existing promotion |
| **Suppliers** | Create and list suppliers with CNPJ, name, contact, email, lead time in days and a 0–5 rating |
| **Reorders** | Create a reorder for a branch, SKU, optional supplier and quantity in Planned, Ordered, Received or Cancelled status, and change its status from the table |
| **Stock alerts** | Low-stock and unverified rows are surfaced on the dashboard; opening a warning drills into the matching stock row and **Back to stock alerts** returns to the dashboard |
| **Replenishment** | A read-only planner derives target cover, usable supply, shortfall and a rounded proposed purchase from the current stock snapshot; it does not write a purchase, contact a supplier or change stock |
| **Product search** | Find a stock item by SKU or product name in the Stock tab |

## Where the data comes from

Retail persists its own branches, stock rows, price list, stock movements, promotions, suppliers, pricing rules and reorders, scoped to the caller's workspace; a selected store must belong to that workspace. The stock view merges those Retail rows with POS inventory, and the top-products and orders-summary reads use confirmed POS orders only (`completed`, `confirmed`, `paid`, `approved`); returned, refunded, cancelled, voided and unconfirmed orders do not count. When POS inventory is not initialized and Retail has no stock rows, the stock endpoint reports unavailable; when POS orders are not initialized, top-products reports unavailable instead of zero demand. Retail is therefore not only a reporting layer over [Products](./products.md) and [POS](./pos.md): its inventory, price list and reorder records are written and read by Retail itself. Product prices and branch pricing rules are stored separately from the Products catalog.

## Opening it

Retail is a **preview** application. Turn on the **Preview** switch in the left sidebar, then open **Retail** from the app menu.

## Loading and empty states

Retail uses the shared suite state renderer for every table and card grid. A request in flight shows a skeleton announced as a status region; an empty collection names what is missing; a denied branch request keeps the branch filter empty and disabled and shows the denied state with **Try again** instead of offering branch options. Selecting a branch whose stock has no matching rows shows **No matching results**, whose **Clear filters** action resets the scope to All branches. A period with no ranked products shows **No top products for this branch and period.** Failed loads offer **Try again**, which repeats the original request and keeps the active tab.

## Limits

- Stock readings never expose the negative unlimited sentinel: rows with unlimited availability show **Unlimited** for on-hand and available quantities, and unavailable or missing readings are classified as unverified (**Reading missing**). The low-stock counter shows a dash instead of a false zero when no low row can be confirmed, a mixed set reports low and unverified counts together, and **All stock OK** appears only for a nonempty set where every row was assessed and none is low.
- Movement validation accepts only the five kinds above, rejects a zero quantity, requires positive quantities for Inbound/Return and negative quantities for Outbound, and rejects a movement that would make stock negative. A non-Inbound movement for an SKU that does not exist in the branch answers `404`; an Inbound movement creates the stock row. The movement list returns at most 500 rows.
- A branch accepts at most 25 pricing rules; each rule needs a name, `margin` and `min_margin` between 0 and 100 with `min_margin` not above `margin`, and a `markup` above 0 and at most 20. Product price tiers are Retail, Wholesale, Reseller, Vip and Promo; price is non-negative, minimum quantity is 1–1,000,000 (default 1), currency defaults to BRL, and the validity end cannot precede its start. The Product Prices panel lists entries; it has no create or edit control in the app, although the price API can create entries. Branch pricing rules are edited through the branch form, so the Pricing grid shows skeleton/loading text until branches load and the shared empty state when no rule exists.
- Promotion names are required; percent discounts are 0–100, fixed discounts cannot be negative, and non-numeric promotion types require a discount specification containing a digit. The validity end cannot precede the start, and the API accepts `percent`, `fixed`, `bogo`, `bundle` and `pay_for_nm` types. The UI exposes percent, fixed and BOGO, and no delete action.
- Supplier email is optional but must be a valid address, lead time is 0–3650 days and rating is 0–5. Reorder quantity is 1–1,000,000; supplier and store ids must belong to the workspace. Supplier and reorder rows have no delete action in the UI.

## See Also

- [POS](./pos.md) - Point of sale
- [Products](./products.md) - Catalog, services and price lists
- [Sales](./sales.md) - Pipeline and forecasting
- [Apps overview](./) - Stability classification for the whole suite

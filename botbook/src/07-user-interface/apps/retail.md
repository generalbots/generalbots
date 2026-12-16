# Retail 🟡 PREVIEW

> **Preview application.** Usable today, not yet part of the supported surface.


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/retail-screen.svg" alt="Retail Interface Screen" width="960" height="600"></div></figure>

Retail is the operations view for shops that hold stock in more than one place: branch performance, promotions, suppliers and stock alerts in one screen.

## What it does

| Capability | Detail |
|---|---|
| **Branches** | Store branches with their own identifiers (for example `BR-01`) and performance figures |
| **Stock alerts** | Items that need attention, surfaced rather than searched for |
| **Top products** | Best-performing items by branch |
| **Promotions** | Active promotions and the pricing rules behind them |
| **Suppliers** | Supplier records associated with the branch |
| **Product search** | Find an item by SKU or product name |

## Where the data comes from

Retail reads the catalog and pricing configured in [Products](./products.md) and the sales recorded through [POS](./pos.md). It is a reporting and operations layer over those, not a separate inventory system — which means discrepancies here usually originate upstream.

## Opening it

Retail is a **preview** application. Turn on the **Preview** switch in the left sidebar, then open **Retail** from the app menu.

## Loading and empty states

Retail uses the shared suite state renderer for every table and card grid. A request in flight shows a skeleton announced as a status region; an empty collection names what is missing; a denied branch request keeps the filter empty and offers only **Try again**. Filtering to a branch or period with no rows shows **No matching results** with **Clear filters**, which resets the scope and reloads once. Retry repeats the original request and keeps the active tab.

## Limits

- Pricing rules are loaded from the backend; the panel shows skeleton rows while the request is in flight and the shared empty state when no rule exists.
- Branch-level reporting assumes products are associated with branches in the catalog.
- A stock row without both an available count and a minimum is reported as needing verification. The low-stock counter shows a dash instead of zero, and **All stock OK** appears only for a nonempty set where every row was checked.

## See Also

- [POS](./pos.md) - Point of sale
- [Products](./products.md) - Catalog, services and price lists
- [Sales](./sales.md) - Pipeline and forecasting
- [Apps overview](./) - Stability classification for the whole suite

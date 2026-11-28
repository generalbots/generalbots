# Sales 🟡 PREVIEW - CRM Pipeline

<img src="../../../assets/suite/sales-screen.svg" alt="Sales pipeline screen">

<img src="../../../assets/guides/desktop-map.svg" alt="Where the CRM pipeline appears in the General Bots desktop">

> **Not a launcher app.** There is no `sales` id in `all_apps()`; the shipped page points to CRM, whose registry id is `crm`.

<!-- botbook:not-an-app reason="no registry entry for sales; the shipped view is CRM → Quotes & Orders" -->

## What it is

Sales documents the CRM pipeline vocabulary; the only shipped surface is the **CRM → Quotes & Orders** view.

## Open it

Open [CRM](./crm.md) from the launcher — CRM is always visible — then choose **Quotes & Orders**. This page has no tile of its own.

## Do this

| Task | Label you will see (in CRM) |
|---|---|
| Open the pipeline | **Pipeline**, **Deals**, **Opportunities** |
| Follow a deal | **Lead**, **Qualified**, **Proposal**, **Negotiation**, **Won**, **Lost** |
| Handle orders | **Quotes & Orders** |
| Find a record | **Search deals, accounts...** |
| Start a deal | **Add Lead**, **New Opportunity** |

1. Open CRM and choose **Pipeline**.
2. Use **Search deals, accounts...** to find a deal, then move it through **Lead**, **Qualified**, **Proposal**, **Negotiation** to **Won** or **Lost**.
3. Open **Quotes & Orders** for the order side of the pipeline.

## Limits

- There is no registry entry, launcher tile or `botui/ui/suite/sales/` module with further controls; the page's own UI string is **CRM → Quotes & Orders**.
- Stage names and actions above are CRM labels, not a separate Sales implementation.

## Related

- [CRM](./crm.md) — the shipped pipeline app

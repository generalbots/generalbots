# Billing Migration (historical) 🟡 BETA

> **Historical chapter.** Retired on 2026-12-10. Competitor capabilities change;
> this page is not a support statement, and the absence of a capability here is
> not a product limitation.

This chapter used to describe moving billing data into General Bots. The
current product has **Billing** and **Products** apps and the
`/api/products/*` and `/api/billing/*` route families; the code does not assert
a Stripe, Chargebee or other provider importer.

Current owner page (ledger): **Standard edition → Billing and Products**
(`standard/06-business/billing-products`). The live product, plan, invoice and
payment surfaces are documented there.

The provider-specific migration steps below are historical. Import only through
the current API surface, and do not assume a provider integration that the
registry and connector catalog do not list.

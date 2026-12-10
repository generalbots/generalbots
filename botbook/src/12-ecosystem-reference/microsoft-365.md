# Microsoft 365 Migration (historical) 🟡 BETA

> **Historical chapter.** Retired on 2026-12-10. Competitor capabilities change;
> this page is not a support statement, and the absence of a capability here is
> not a product limitation.

This chapter used to describe a full Microsoft 365 migration. The current
product is narrower and is documented on its owner page:

**o365** (preview) is one Microsoft connection with three resource views —
SharePoint sites and lists, calendar events, and OneDrive files. It is backed
by the `o365` app and the `/api/o365/*` namespace, which aliases the canonical
`/api/m365/*` backend. It is not a Teams, Exchange or full-suite mirror.

Current owner page (ledger): **Standard edition → O365**
(`standard/07-mail/o365`). The live capabilities, connection flow and API
surface are there; the migration advice below is historical.

Tenant-wide migration is not a product feature. Move only what the o365 views
actually expose, and keep the Microsoft tenant as the source of truth for
everything else.

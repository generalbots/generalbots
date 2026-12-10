# Google Workspace Migration (historical) 🟡 BETA

> **Historical chapter.** Retired on 2026-12-10. Competitor capabilities change;
> this page is not a support statement, and the absence of a capability here is
> not a product limitation.

This chapter used to describe moving a Google Workspace tenant into General
Bots. The current product does not register a Google Workspace app and does not
claim a Workspace suite mirror.

Google OAuth 2.0 is an **auth profile** used by connectors whose actions need
Google scopes; that is a connector contract, not a Workspace product. Mail,
Drive and Calendar are the platform's own apps, and Google data enters only
through a connector action that the generated catalog lists as implemented.

Current owner page (ledger): **Standard edition → O365**
(`standard/07-mail/o365`). That page documents the live Microsoft 365
integration, not a Google one; the ledger has no better owner for this legacy
chapter. Treat the Google migration advice below as historical.

There is no generic Google Workspace importer in the code. Keep the source
tenant until a connector's implemented actions have carried the data you need.

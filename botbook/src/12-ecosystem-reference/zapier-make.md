# Zapier and Make Migration (historical) 🟡 BETA

> **Historical chapter.** Retired on 2026-12-10. Competitor capabilities change;
> this page is not a support statement, and the absence of a capability here is
> not a product limitation.

This chapter used to describe a migration from Zapier or Make. Zapier or Make is not a
registered app in this repository, and the code does not contain a native
Zapier or Make importer.

The current product integrates external providers through the **Integrations**
app. Its connector catalog is generated from the integration seeds and the
adapter registry; each entry states the auth style, the actions advertised and
which of those are implemented. There is no separate Zapier or Make surface to
document.

Current owner page (ledger): **Standard edition → Connectors and webhooks**
(`standard/09-automate/connectors-webhooks`). The live facts are there; this
legacy URL keeps a pointer so old links do not 404.

Migrate data through the vendor's own export and the connector actions that the
generated catalog actually implements, or keep the source system. Do not assume
a workflow, page or record type can be imported just because this page once
said so.

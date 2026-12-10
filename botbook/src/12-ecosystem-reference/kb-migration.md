# Knowledge Base Migration (historical) 🟡 BETA

> **Historical chapter.** Retired on 2026-12-10. Competitor capabilities change;
> this page is not a support statement, and the absence of a capability here is
> not a product limitation.

This chapter used to be a generic document-migration checklist. The current
product supports one ingestion path: documents placed in a bot's `.gbkb`
folders are indexed automatically. The knowledge-base chapter records the
split (1,000-character chunks with 200-character overlap) and the Drive/office
path that embeds a file as one record.

There is no general SharePoint, Confluence, Notion or Google Workspace
importer in the code. Export from the source, place the files in `.gbkb`, and
verify retrieval with the bot's `USE KB` flow.

Current owner page (ledger): **Ops edition → Migrations**
(`ops/08-data/migrations`). That page owns database migrations, not knowledge
base ingestion; the live knowledge-base facts are in the Standard edition's
Knowledge base and Sources/indexing chapters.

The platform-specific steps below are historical. Keep the source copy until a
sample query returns the migrated documents.

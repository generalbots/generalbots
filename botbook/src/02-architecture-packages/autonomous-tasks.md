# Autonomous Task AI 🟡 BETA

`CREATE SITE` turns a natural-language description into an HTMX site that calls botserver's `/api/db/*` routes directly.

<img src="../assets/02-architecture-packages/chapter-07/autonomous-task-flow.svg" alt="Flow from a described intent to a generated site and its API calls.">

## Mechanism

| Stage | Source |
|---|---|
| Keyword registration | `botserver/crates/botbasic_system/src/keywords/create_site/`; the implementation is compiled only with the `llm` feature. |
| Prompt and HTML generation | `create_site/llm_impl/create_site.rs`. |
| Output location | `config.site_path` from botserver configuration. |
| Data routes | `/api/db/table`, `/api/db/table/record`, `/api/db/table/count`, `/api/db/table/search` in `botbasic_core/src/config.rs`. |
| Tables | Declared in the bot's `tables.bas` and materialized by `sync_bot_tables()`. |

Without a configured LLM provider the keyword writes placeholder HTML rather than generating content. Generated pages use HTMX verbs for CRUD: `hx-get` to list, `hx-post` to create, `hx-put` to update and `hx-delete` to remove records.

## Flow

```
describe site → CREATE SITE → generated HTML in site_path → HTMX → /api/db/* → PostgreSQL
```

There is no generated backend tier: the browser talks to botserver. Repository-backed tools and prompts live in the bot's ALM repository and are materialized into the work directory; a change made straight in Drive is archived rather than read.

## Limits

| Claim | Status |
|---|---|
| A `user_data` virtual table | Not asserted; the documented routes are the `/api/db/*` constants above. |
| Autonomy percentages or approval gates | Not asserted as a blanket behaviour; read the source for the feature you use. |
| A `?dev=1` chat widget | Not verified in this tree; do not rely on it. |
| Fixed table names such as `customers` | Examples only; real tables come from `tables.bas`. |

## Related

- [CREATE SITE](../04-basic-scripting/keyword-create-site.md) — the keyword behind the flow.
- [HTMX Architecture](../07-user-interface/htmx-architecture.md) — the frontend pattern.
- [REST API Tools](../08-rest-api-tools/README.md) — the generated endpoint reference.

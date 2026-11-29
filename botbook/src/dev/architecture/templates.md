# Bot Templates 🟡 BETA

Shipped templates are `.gbai` directories under `bottemplates/bots/<category>/` that are deployed during bootstrap as starting points for new bots.

## Inventory

| Category | Templates (`bottemplates/bots/`) |
|---|---|
| `core` | `ai-search`, `analytics`, `analytics-dashboard`, `api-client`, `backup`, `bi`, `bling`, `crawler`, `default`, `public-apis`, `store-server`, `talk-to-data`, `template`, `vectordb-statistics` |
| `sales` | `attendance`, `attendance-crm`, `campaign-manager`, `contacts`, `crm`, `marketing`, `sales-deals`, `sales-pipeline`, `store` |
| `communications` | `announcements`, `broadcast`, `office`, `quick-broadcast`, `reminder`, `whatsapp` |
| `ai` | `content-moderation`, `customer-support-workflow`, `llm-server`, `llm-tools`, `marketing-campaign`, `order-processing` |
| `legal` | `hipaa-medical`, `law`, `privacy` |
| `hr` | `employee-engage`, `employees`, `team-feedback` |
| Other | `appointment`, `dating`, `delivery`, `doctor`, `education/edu`, `fitness`, `food`, `hybrid`, `it/helpdesk`, `media-filing`, `music`, `operations/erp`, `shop`, `taxi`, `travel`, `finance/bank` |

Each template carries a `README.md` and the prefixes it needs (typically `<name>.gbdialog/*.bas`, optionally `.gbkb`, `.gbdrive` and prompts). The directory name is the authority — a template that is not in this list does not ship.

## Pick a starting point

```
copy bottemplates/bots/<category>/<name>.gbai → bot workspace → edit .gbdialog / .gbot prompts → deploy
```

Templates are deployed during bootstrap; see the template loader in the server source for the exact deployment path. For git-owned bots the ALM repository, not the copy, is the source of truth.

## Limits

| Claim | Status |
|---|---|
| A template for "leave", "recruitment", "assets", "invoicing" or "expenses" | Not present in `bottemplates/bots/`; removed from the flat list. |
| Automatic public URL per template | Not asserted; discovery is performed by the drive monitors. |
| Feature list per template | Read the template's own `README.md`; names here are not a capability claim. |

## Related

- [Template Samples & Conversations](./template-samples.md) — example dialogs.
- [.gbai Architecture](./gbai.md) — the package layout.
- [Bot content packages](./architecture.md#bot-content-packages) — the prefix map (merged into Architecture Overview).
- [Create your first bot](../../desktop/interface/how-to/create-first-bot.md) — deploy a shipped template (Standard guide).

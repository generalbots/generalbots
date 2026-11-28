# API Client Template (api-client.gbai) 🟡 BETA

`api-client.gbai` demonstrates REST integration patterns from BASIC to external services.

## What it ships

| Concern | Source |
|---|---|
| Feature list | `bottemplates/bots/core/api-client.gbai/README.md` |
| Example scripts | `api-client.gbdialog/climate.bas`, `msft-partner-center.bas` |

The README names GET/POST/PUT/DELETE patterns, authentication with OAuth, bearer tokens or API keys, custom headers, pagination, data synchronization and scheduled polling. The two `.bas` files are the worked examples; credentials are never stored in them.

## Flow

```
BASIC tool → HTTP keyword → external REST API → parsed response → chat or table
```

## Limits

| Claim | Status |
|---|---|
| Endpoint URLs or API keys | Not asserted; configure them outside the template. |
| A guaranteed provider | The named scripts are examples, not a supported integration catalog. |

## Related

- [BASIC Reference](../04-basic-scripting/README.md) — HTTP keywords.
- [Sales CRM Template](./template-crm.md) — a data-consuming bot.
- [LLM Server Template](./template-llm-server.md) — the server-side counterpart.
- [Template Samples](./template-samples.md) — example conversations.
- [Bot Templates](./templates.md) — full inventory.

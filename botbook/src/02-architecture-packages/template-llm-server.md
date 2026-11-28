# LLM Server Template (llm-server.gbai) 🟡 BETA

`llm-server.gbai` turns a bot into a headless HTTP service that answers structured requests with an LLM.

## What it ships

| Concern | Source |
|---|---|
| Feature list | `bottemplates/bots/ai/llm-server.gbai/README.md` |
| Catalog data | `llm-server.gbdata/products.csv` |
| Script and settings | `llm-server.gbdialog/start.bas`, `llm-server.gbot/config.csv` |

The README names REST endpoints for bot interaction, structured order responses, a product catalog from CSV, a configurable system prompt, session tracking and multi-operator support.

## Flow

```
HTTP request → bot endpoint → start.bas + catalog → LLM → structured response
```

## Limits

| Claim | Status |
|---|---|
| Specific route paths or payload schemas | Read the generated REST reference; the template README does not fix them. |
| Model names | Not asserted; the model is a Vault-backed setting. |

## Related

- [BASIC Reference](../04-basic-scripting/README.md) — scripting surface.
- [API Client Template](./template-api-client.md) — the calling side.
- [LLM Tools Template](./template-llm-tools.md) — tool registration example.
- [Template Samples](./template-samples.md) — example conversations.
- [Bot Templates](./templates.md) — full inventory.

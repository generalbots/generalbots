# LLM Tools Template (llm-tools.gbai) 🟡 BETA

`llm-tools.gbai` shows how to register a tool that the LLM can call during a conversation.

## What it ships

| Concern | Source |
|---|---|
| Feature list | `bottemplates/bots/ai/llm-tools.gbai/README.md` |
| Catalog data | `llm-tools.gbdata/products.csv` |
| Scripts | `llm-tools.gbdialog/start.bas`, `get-price.bas` |
| Settings | `llm-tools.gbot/config.csv` |

The README names custom tool registration, typed parameters, knowledge-base integration, natural invocation and an extensible layout. `start.bas` activates the tool; `get-price.bas` is the worked example over the CSV catalog.

## Flow

```
PROMPT / start.bas → USE TOOL → get-price.bas → CSV lookup → answer
```

A tool without a `PROMPT-{CHANNEL}.md` in the bot's `.gbot/` falls back to the generic prompt and stops being called. See the root `AGENTS.md`.

## Limits

| Claim | Status |
|---|---|
| Tool schemas or parameter types | Read the script; no schema is copied here. |
| Automatic tool selection guarantees | Not asserted; selection depends on the configured prompt and model. |

## Related

- [BASIC Reference](../04-basic-scripting/README.md) — keyword surface.
- [Sales CRM Template](./template-crm.md) — a larger tool set.
- [LLM Server Template](./template-llm-server.md) — headless variant.
- [Template Samples](./template-samples.md) — example conversations.
- [Bot Templates](./templates.md) — full inventory.

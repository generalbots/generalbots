# Legal Document Processing Template (law.gbai) 🟡 BETA

`law.gbai` is a starter bot for loading case documents and asking questions grounded in their content.

## What it ships

| Concern | Source |
|---|---|
| Feature list | `bottemplates/bots/legal/law.gbai/README.md` |
| Script | `law.gbdialog/case.bas` |
| Sample document | `law.gbdrive/case-4500.pdf` |
| Settings | `law.gbot/config.csv` |

The README names case document loading, document Q&A, context-aware answers, summarization, multiple cases and an audit trail. The PDF is example content shipped with the template, not a real case.

## Flow

```
load PDF into .gbkb → USE KB in case.bas → question → grounded answer with citation
```

## Limits

| Claim | Status |
|---|---|
| Legal conclusions or jurisdiction-specific rules | Not asserted; the template retrieves text, it does not give legal advice. |
| Document formats and chunking | Read the retrieval authority; no numbers are quoted here. |

## Related

- [Chapter 03: Knowledge Base](../03-knowledge-ai/README.md) — retrieval behaviour.
- [Web Crawler Template](./template-crawler.md) — another ingestion path.
- [Template Samples](./template-samples.md) — example conversations.
- [Bot Templates](./templates.md) — full inventory.

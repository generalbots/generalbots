# Web Crawler Template (crawler.gbai) 🟡 BETA

`crawler.gbai` configures a bot to fetch web content for knowledge-base population.

## What it ships

| Concern | Source |
|---|---|
| Feature list | `bottemplates/bots/core/crawler.gbai/README.md` |
| Settings | `crawler.gbot/config.csv` |

The README names automated scraping, document mode over crawled content, configurable depth, indexing into the knowledge base and LLM summarization. The shipped directory contains the README and `config.csv`; there are no `.bas` files in this template.

## Flow

```
config.csv targets → crawl → extract text → index into .gbkb → answer from that collection
```

## Limits

| Claim | Status |
|---|---|
| Crawl depth, rate or page count | Not asserted; read `config.csv`. |
| Target sites | Not asserted; a crawl target is configuration, not a bundled endpoint. |

## Related

- [Chapter 03: Knowledge Base](../03-knowledge-ai/README.md) — indexing and retrieval.
- [Legal Document Processing Template](./template-law.md) — document ingestion example.
- [Template Samples](./template-samples.md) — example conversations.
- [Bot Templates](./templates.md) — full inventory.

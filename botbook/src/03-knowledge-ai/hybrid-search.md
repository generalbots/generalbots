# Retrieval and RAG 🟡 BETA

Retrieval selects how an activated knowledge base or website answers a query before the result is injected into the chat system message.

![Developer guide map](../assets/guides/dev-map.svg)

## Mode selection

The bot-level key `rag-mode` selects one of six modes; an unknown or missing value resolves to `standard` (`RagMode::from_label` in `botserver/src/core/bot/kb_context/rag_modes/`). The keys `mention-class` decides whether KBs and websites are consulted at all.

| `rag-mode` value | What the code does |
|---|---|
| `standard` | One vector search per collection. |
| `hybrid` | Vector search plus keyword scroll, fused with reciprocal rank fusion. |
| `corrective` | LLM query expansion, vector search, then LLM grading of chunks; falls back to keyword search and then a shallow web crawl. |
| `graph` | Entity extraction (LLM or heuristic), one search per entity merged with the original query. |
| `agentic` | LLM query decomposition (or heuristic split), one search per sub-query. |
| `multimodal` | Query expansion with visual terms, then a boost for results containing image vocabulary. |

## What runs underneath

For each active collection the injection path requests up to ten results, builds a Portuguese-labelled context block with result scores and source paths, estimates tokens as `text.len() / 4`, and truncates to the caller's token budget before appending it to the system message.

Every search path is pinned to a server-resolved bot id: without a verified scope the query is refused. Each returned point is checked again for a trusted payload stamp (`scope_bot_id` / `bot_id`) and, when installed, a current-ACL verdict; content shorter than 20 characters or scoring below 0.20 is dropped.

### Embeddings and their fallbacks

The query embedding comes from `EmbeddingConfig::from_bot_config` (`embedding-url`, `embedding-model`, `embedding-key`, `embedding-dimensions`). With no usable URL the code uses a deterministic local hash vector; if generation fails it falls back to keyword scroll. The hash fallback carries no semantic meaning, and a keyword hit is scored by the fraction of query terms present in the content.

## Limits — what these modes are not

| Claim | Reality in code |
|---|---|
| "Hybrid combines embeddings with a tuner" | Only reciprocal rank fusion is implemented; there is no configurable weight or tuner. |
| "Documents are chunked with overlap" | Documents are indexed as whole-file records; no chunking step exists. |
| "Any user can query any collection" | Retrieval fails closed without a bot scope and rechecks payload scope and ACL on every point. |
| "Mode names are free-form" | Only the six labels above are recognised; anything else becomes `standard`. |
| "A mode chooses its own embedding model" | Modes share the bot's embedding configuration. |

## Troubleshooting

| Symptom | Check |
|---|---|
| No context in the prompt | `mention-class` excludes KBs/websites, or no association is active for the session. |
| Weak matches | No embedding URL → hash fallback; try `hybrid` or a configured embedding endpoint. |
| Foreign documents appear | Verify the payload stamp and the installed ACL verifier. |

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## See Also

- [Knowledge Base](./knowledge-base.md) - Working with KB collections
- [Document Indexing](./indexing.md) - How documents get into the index
- [Vector Collections](./vector-collections.md) - Collection structure
- [USE KB](../04-basic-scripting/keyword-use-kb.md) - Keyword reference

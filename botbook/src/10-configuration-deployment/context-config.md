# Context and retrieval settings

Use **Settings → Knowledge** for the information a bot brings into a conversation.
Use **Settings → Model** for response caching and **Settings → Limits** for
per-run budgets. Find older key names in the
[one-time import table](../02-architecture-packages/gbot.md#where-each-setting-lives-now).

## Context management

| Key | Default | Effect |
|---|---|---|
| `rag-mode` | `standard` | Selects one of the [six retrieval modes](#retrieval-modes) per bot. Unknown values fall back to `standard`. |
| `history-limit` | 10 turns | Controls how many turns the model sees. Zero or invalid values use the default. |
| `episodic-memory-threshold` | 0 | Sets the number of messages before compaction. Zero disables compaction. |
| `mention-class` | `all` | Allows all mention classes or a comma-separated selection of `crms`, `kbs` and `websites`. |
| `website-max-depth` | Source depth | Caps a crawl at depth 3. |
| `website-max-pages` | Source page budget | Caps a crawl at 50 pages. |

The resolver reads the bot's stored settings. Setting `RAG_MODE` in a service
unit or editing a previously imported `config.csv` leaves the stored choice
unchanged. See `botserver/crates/botcore/src/kb/settings.rs` for validation,
fallbacks and crawl limits.

## Retrieval modes

| Mode | Search behavior |
|---|---|
| `standard` | Searches the collection in Qdrant with the query embedding. |
| `hybrid` | Combines vector and keyword rankings with reciprocal rank fusion (`k = 60`). |
| `corrective` | Searches variants of the question and grades candidate passages. If local retrieval is empty it can try a web crawl, up to three pages at depth one. |
| `graph` | Extracts entity names and adds results for those names to the original search. |
| `agentic` | Splits a compound question into smaller queries and combines their results. |
| `multimodal` | Expands the query with visual terms and boosts passages that describe figures and diagrams. |

The chat pipeline selects the mode in
`botserver/src/core/bot/kb_context/kb_context_ops.rs`. Follow `search_by_mode`
in `kb_context/rag_modes/from_label.rs` to the individual search functions.
A corrective web search has its own crawl budget, separate from indexing a website.

## LLM cache settings

| Key | Default | Effect |
|---|---|---|
| `llm-cache` | `true` | Enables response caching for the bot. |
| `llm-cache-ttl` | 3,600 seconds | Sets how long an entry lives. |
| `llm-cache-semantic` | `false` | Allows similar prompts to reuse an answer. The embedding service for this matcher is created at startup when enabled. |
| `llm-cache-threshold` | 0.85 | Sets the similarity threshold for a semantic match. A higher value requires a closer match. |

Startup defaults come from `botserver/src/main_module/llm_setup.rs`.
The per-bot lookup in `botserver/crates/botllm/src/cache/with_db_pool.rs`
falls back to the configured cache lifetime and similarity threshold.

## Run limits

| Key | Default | Effect |
|---|---|---|
| `run-max-tokens` | 0 | Token budget for a chat run. Zero leaves this cap off. |
| `run-max-seconds` | 0 | Time budget in seconds. Zero leaves this cap off. |

`RunLimits::from_map` in `botcore/src/kb/settings.rs` resolves these two
limits independently. For provider settings, see
[AI and LLM integration](../03-knowledge-ai/ai-llm.md#provider-configuration).
For credentials, see [Secrets management](./secrets-management.md).

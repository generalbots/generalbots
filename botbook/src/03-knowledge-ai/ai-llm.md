# AI and LLM 🟡 BETA

The LLM layer builds a provider from the bot's configuration, assembles a prompt with optional retrieved context and streams the answer back over WebSocket.

![Developer guide map](../assets/guides/dev-map.svg)

## LLM Providers

`create_llm_for_bot` in `rag_modes/from_label.rs` reads the keys below and calls `create_llm_provider_from_url`. The URL determines the provider; the endpoint path is left empty by default so a full chat-completions URL is not rewritten.

| Key | Effect |
|---|---|
| `llm-url` | Required; the provider is not built when it is empty. |
| `llm-key` | Credential passed to the provider. |
| `llm-model` | Model identifier; `None` when empty. |
| `llm-endpoint-path` | Optional path override; empty by default. |

Provider catalog entries and their authentication are maintained in `botserver/src/apps/integration_catalog/` and `botintegrations`; see [LLM Providers](../06-channels/llm-providers.md).

## The LLM Keyword

`LLM` is a registered BASIC keyword that invokes a model from a script; its implementation lives in the BASIC keyword tree, not in the retrieval code.

## Context Management

`inject_kb_context` appends a context block to the system message when a session has active KBs or websites. The block is truncated to the caller's token budget; with no active sources the system message is unchanged.

| Context source | Gate |
|---|---|
| Knowledge bases | `mention-class` permits KBs and an active association exists. |
| Websites | `mention-class` permits websites and an active association exists. |
| Conversation history | Managed separately by episodic memory. |

## Streaming Responses

Responses are streamed as WebSocket chunks to the chat surface. Tool calls of message type 6 are executed directly and bypass the model entirely.

## Embeddings

Embeddings are configured for retrieval with `embedding-url`, `embedding-model` and `embedding-dimensions`. An empty URL selects the local hash fallback; a generation failure falls back to keyword search. See [Retrieval and RAG](./hybrid-search.md#embeddings-and-their-fallbacks).

## Error Handling

An LLM-based retrieval mode without a configured provider degrades to its heuristic path (query split, entity extraction or query-as-is). A failed model call in `corrective` mode keeps the ungraded chunks.

## Limits

- No model name, context-window size or token count is hard-coded in the retrieval path; the bot's configuration supplies them.
- Streaming is a transport concern; it does not change retrieval behaviour.
- Tool execution does not call the model and does not inject KB context.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## See Also

- [Retrieval and RAG](./hybrid-search.md) - How context is selected
- [LLM Configuration](../10-configuration-deployment/llm-config.md) - Provider settings
- [BASIC Reference](../04-basic-scripting/README.md) - Keyword reference

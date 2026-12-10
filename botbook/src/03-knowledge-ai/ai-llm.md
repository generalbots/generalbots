# AI and LLM Integration

A chat turn is answered by the pipeline's model provider. `LLM "prompt"` is a
separate BASIC keyword for one-off completion in background or scheduled work;
inside an interactive dialog, use `SET CONTEXT` so the pipeline's own model call
carries the facts instead of adding a second blocking call.

## Provider configuration

The provider is read from **Settings → Model**, stored in Vault at
`secret/gbo/{org}/{branch}/{bot}` with the global `secret/gbo/llm` fallback.
The keys are `llm-url`, `llm-model`, `llm-key`, `llm-provider`,
`llm-endpoint-path`, `system-prompt` and `history-limit`. There is no
`LLM_URL`/`LLM_MODEL`/`LLM_KEY`, `LLM_ENDPOINT`, `LLM_PROVIDER` or
`OPENAI_API_KEY` environment fallback: #3243 removed the process-variable path,
so a value left in a unit file cannot override the stored choice.

The provider is built at boot and wrapped in a `DynamicLLMProvider`, so a saved
model change swaps the provider without a restart. The provider type is
auto-detected from the URL; any OpenAI-compatible chat-completions endpoint
works, including a local llama.cpp server.

## Embeddings

Embeddings follow the same selection: the endpoint, credential, vector size and
request limits are derived from the chosen engine, and only `embedding-model`
is read separately (default `bge-small-en-v1.5-f32.gguf`, 384 dimensions). The
retired `embedding-url`, `embedding-key`, `embedding-dimensions`,
`embedding-batch-size`, `embedding-concurrent` and `embedding-timeout` rows are
not read (#3238).

## Model routing

Three routing mechanisms exist in the code; only the boot-time provider is on
the live path. The multi-profile router (`GB_LLM_PROFILES`) and the BASIC
`USE MODEL` / `SET MODEL ROUTING` preference are library surfaces without a
production caller, and `botllm/src/smart_router.rs` is unreachable. Treat them
as available APIs, not as configuration that changes a chat turn.

## The LLM keyword

```basic
summary = LLM "Summarize this document: " + document
SET BOT MEMORY "summary", summary
```

`LLM` is registered in `botbasic_ai/src/keywords/llm_keyword.rs`. It is not the
chat pipeline: it performs one blocking completion and returns a string. See
[Chat](./../07-user-interface/apps/chat.md) for the interactive surface.

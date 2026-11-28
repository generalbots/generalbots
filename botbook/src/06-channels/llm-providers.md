# LLM Providers 🟡 BETA

An LLM provider is selected by a URL or an `llm-provider` value; its credentials live in Vault, and the resolved profile supplies the wire client, operating caps and token ceiling.

![The Admin guide path: model provider configuration belongs to Admin.](../assets/guides/admin-map.svg)

## When to use

- Selecting a cloud model provider or a local model server for a bot.
- Diagnosing a request that fails because the provider type was guessed from a URL.
- Checking which `llm-provider` values the build actually recognises before writing a configuration.

Model names, prices and latency figures are deliberately absent: they are not configuration authority. Read the catalog in `botserver/crates/botllm/src/provider_catalog.rs` and the resolution rules in `provider_resolve.rs`.

## Before you start

| Check | Requirement |
|---|---|
| Credentials | Per-bot Vault path `secret/gbo/{org_id}/{branch_id}/{bot_id}`; global fallback `secret/gbo/llm`. |
| Fields | `llm-url`, `llm-server`, `llm-key`, `llm-model`, `llm-provider`, `system-prompt`, `history-limit`. |
| Build | The provider is constructed at boot — change settings, then restart only after the values are in place. |
| Authority | `botserver/crates/botllm/src/`, root `AGENTS.md` for Vault and ports. |

## Steps

1. Set the provider URL and key on the per-bot Vault path. Environment variables `LLM_URL`, `LLM_MODEL` and `LLM_KEY` are used only when Vault has no value.
2. Choose a provider value from the catalog, not from memory. `LLMProviderType::config_name()` defines the accepted values.

| Value | Type | Wire client |
|---|---|---|
| `openai` | `OpenAI` | Generic OpenAI-compatible client; also the fallback for unknown hosts |
| `claude` | `Claude` | Native Anthropic client |
| `azure-claude`, `azure-gpt5` | Azure variants | Azure endpoints |
| `gemini`, `vertex` | `Vertex` | Google endpoints |
| `bedrock` | `Bedrock` | Amazon Bedrock |
| `glm` | `GLM` | Zhipu / GLM |
| `kiro` | `Kiro` | Kiro entitlement; matched before other names |
| `deepinfra`, `cerebras`, `fireworks`, `together`, `openrouter`, `requesty` | OpenAI-compatible tier | `OpenAIClient` |

3. For a self-hosted server that speaks the chat-completions shape, set its URL and leave the type as the generic OpenAI client. Host detection is data-driven: a Groq or NVIDIA NIM URL resolves to the generic client with the host's caps.
4. Treat rate limits as conservative operating caps, not published quotas. A cap below the real quota is safe; a cap above it is not. A host without a documented quota gets a bounded row rather than an unlimited one.
5. Treat token ceilings as request-shaping defaults for the reference model, not hard model limits. Streaming responses arrive as chunks over the WebSocket and are appended to the conversation by the front end.
6. For a local engine, use the bundled llama.cpp component and keep the model files on the host; the shipped component set is pinned in `botserver/3rdparty.toml`. See [NVIDIA GPU Module](nvidia.md) for GPU probing.

## Verify

| Check | Expected result |
|---|---|
| Resolved type | The provider value maps to a catalog row; an unknown name falls back to URL detection. |
| Key resolution | Vault answers first; env variables are used only when Vault has no value. |
| Health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |
| Model call | A test turn streams a reply; a refusal reports an error code, not a raw provider error. |
| Caps | Requests stay inside the operating cap; no unbounded retry loop. |
| Secret hygiene | No key value appears in a log, response or page. |

## Roll back

1. Restore the previous `secret/gbo/{org_id}/{branch_id}/{bot_id}` or `secret/gbo/llm` values.
2. Restart the server after the restore — the provider is built at boot, so a live edit does not take effect.
3. Re-run the Verify table. If a key was exposed, rotate it at the provider before restoring service.

Caching and conversation history are separate concerns; see [Caching](../03-knowledge-ai/caching.md) and [Episodic Memory](../03-knowledge-ai/episodic-memory.md). Configuration-key conventions are in [config.csv](../10-configuration-deployment/config-csv.md) and [Secrets Management](../10-configuration-deployment/secrets-management.md).

## Related

- [Service Catalog](./catalog.md) — where provider credentials live.
- [NVIDIA GPU Module](nvidia.md) — GPU availability for local models.
- [Connector catalog](./connectors/index.md) — generated catalog providers, distinct from LLM endpoint selection.

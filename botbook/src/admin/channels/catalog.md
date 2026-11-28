# Service Catalog 🟡 BETA

This page lists the external service families the server talks to and where their credentials live; the provider-by-provider catalog is generated separately in the [connector catalog](./connectors/index.md).

![The Admin guide path: service credentials belong to Admin.](../../assets/guides/admin-map.svg)

## When to use

- Selecting a model provider, storage backend, directory provider or mail service for a deployment.
- Checking which configuration key or Vault path a service reads before changing it.
- Confirming that a provider name in the Integrations app is a real catalog seed with a registered adapter.

Do not duplicate the connector list here. A catalog badge is derived from `botserver/crates/botintegrations/src/providers/`; a seed without a live adapter cannot execute.

## Before you start

| Check | Requirement |
|---|---|
| Secrets | Vault is the source of truth; a bot config value is a fallback only where the adapter reads one. |
| Versions | Read component versions from `botserver/3rdparty.toml`, not from prose. |
| Ports | API `8080`, suite `3000`, cloud `4000`, login `5000` (root `AGENTS.md`). |
| Provider names | Check the generated connector catalog; never guess a provider id or credential field. |

## Steps

1. Choose the service family from the table below and use the named key or Vault path only.
2. Store the credential in Vault immediately before the service is used. Never write a token into a script, a log or this page.
3. For an LLM provider, set the provider-specific values on the per-bot path `secret/gbo/{org_id}/{branch_id}/{bot_id}`; the global fallback is `secret/gbo/llm`. The fields the server reads include `llm-url`, `llm-server`, `llm-key`, `llm-model`, `llm-provider`, `system-prompt` and `history-limit`.
4. For a channel, use the key names in [Channel Integrations](./channels.md) and register the matching inbound verification secret (see the [signature matrix](./signature-matrix.md)).
5. For storage, set the backend and endpoint in `secret/gbo/drive` and verify through [Storage Services](./storage.md).
6. For a curated provider action, confirm its status in the connector catalog before exposing it to chat.

| Family | Authority / where it is configured |
|---|---|
| LLM providers | Per-bot Vault path, global fallback `secret/gbo/llm`; provider values resolved at boot. |
| Weather | Bot config key `weather-api-key`, read by the `WEATHER` and `FORECAST` keywords. |
| Messaging channels | Per-bot Vault path with fallback bot config keys; see [Channel Integrations](./channels.md). |
| Object storage | `secret/gbo/drive`; OtterIO is the runtime default. |
| Directory / identity | `secret/gbo/directory`; Zitadel is the directory provider. |
| Mail | Stalwart is the bundled mail service; inbound is an IMAP/OAuth path. |
| Database | PostgreSQL; credentials in `secret/gbo/tables`. |
| Cache | Valkey (Redis-compatible); external service only when a cache URL is set. |
| Vector store | Qdrant; credentials in `secret/gbo/vectordb`. |
| Secrets | Vault; root token and unseal key are operator files outside the repository. |

## Verify

| Check | Expected result |
|---|---|
| Provider exists | The id appears in the generated connector catalog. |
| Action can run | The action key is advertised by a live adapter; otherwise the badge is not `built`. |
| Credential resolved | The service answers a benign request; the value never appears in output. |
| Component version | Matches the pin in `botserver/3rdparty.toml`. |
| Health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |

## Roll back

1. Restore the previous Vault values for the service; rotate any credential that may have been exposed.
2. Remove the provider or connection you created, and re-check its badge in the connector catalog.
3. Re-run the Verify table. If an LLM provider changed, restart the server only after the values are restored — the provider is built at boot.

## Related

- [Connector catalog](./connectors/index.md) — generated provider, auth and action list.
- [Channel Integrations](./channels.md) — transports and per-channel keys.
- [LLM Providers](./llm-providers.md) — model provider selection.
- [Storage Services](./storage.md) — object storage backends.
- [Directory Services](./directory.md) — identity provider.
- [Weather API Integration](./weather.md) — an external service called from BASIC.

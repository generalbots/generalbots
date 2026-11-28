# Chapter 6: Channels & Connectivity 🟡 BETA

This chapter is the operator's index for transports, external service credentials and inbound webhook verification in the server as it ships today.

![The Admin guide path: install, secure, configure and operate the server.](../assets/guides/admin-map.svg)

## When to use

- A bot must receive messages from a channel other than the suite web chat.
- An external service must be selected from the integration catalog and its adapter checked before it is advertised.
- An inbound webhook route must be exposed safely, with its authenticity gate configured.

Use the generated [connector catalog](./connectors/index.md) for provider names, auth fields and action keys; never work from a remembered list.

## Before you start

| Check | Requirement |
|---|---|
| Ports | API `8080`, suite `3000`, cloud `4000`, login `5000` (root `AGENTS.md`). |
| Credentials | Secrets in Vault; a bot config value is a fallback, never the primary store. |
| Feature gates | A channel is available only when its Cargo feature is compiled in. |
| Authority | Channel crates in `botserver/crates/bot*`, the integration catalog seeds and the adapter registry. |

## Steps

1. Identify the transport in [Channel Integrations](./channels.md) and confirm its crate and feature are present in the build.
2. Select a service from the [Service Catalog](./catalog.md); for Integrations-app providers read the generated connector catalog and confirm the action is implemented by an adapter.
3. Store credentials in the per-bot Vault path for the channel that needs them. Do not place a token in a script, a log or a documentation page.
4. Register the inbound route with the provider, using the exact verification secret the handler expects (see [Inbound Webhook Signature Matrix](./signature-matrix.md)).
5. For human handoff, review [Attendance Queue](./attendance-queue.md); for storage-backed files review [Storage Services](./storage.md).

## Verify

| Check | Command / expected result |
|---|---|
| API health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |
| Channel route | The delivery reaches the handler and a bot reply is produced in the conversation. |
| Webhook gate | A delivery with a missing or wrong signature is refused; see the per-channel table in the signature matrix. |
| Catalog badge | Status is derived from the adapter registry, not declared in the seed. |

## Roll back

1. Remove the provider registration or webhook subscription created in the Steps.
2. Clear the credential you added from the Vault path, or rotate it if it was shared.
3. Re-run the Verify table; a channel whose gate is unconfigured must refuse deliveries, not accept them.

## Security Notes

Inbound channel routes are public by design — a provider posts without a user session — so the authenticity check is the only gate. Every hardened route fails closed: an unconfigured secret refuses the delivery. Compare secrets in constant time, verify the digest over the **raw** body, and never log credential material. See the [signature matrix](./signature-matrix.md) for the exact header and failure status of each route.

## Related

- [Service Catalog](./catalog.md) — external services and their credentials.
- [Channel Integrations](./channels.md) — transports and per-channel setup.
- [Inbound Webhook Signature Matrix](./signature-matrix.md) — authenticity gates.
- [Directory Services](./directory.md) — identity provider.
- [LLM Providers](./llm-providers.md) — model provider selection.
- [Storage Services](./storage.md) — object storage backends.
- [Teams Channel](./teams-channel.md) — Bot Framework registration.
- [Telegram Channel](./telegram-channel.md) — Bot API registration.
- [Weather API Integration](./weather.md) — a BASIC keyword with an external service.

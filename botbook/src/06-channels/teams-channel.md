# Teams Channel 🟡 BETA

The Microsoft Teams channel is the `botmsteams` crate: it authenticates inbound Bot Framework activities or outgoing webhooks, then reaches Teams through the Bot Framework client credentials flow.

![The Admin guide path: Teams registration belongs to Admin.](../assets/guides/admin-map.svg)

## When to use

- Registering a bot in the Microsoft Bot Framework and wiring it to a Teams app.
- Deciding which inbound authentication scheme to configure.
- Diagnosing a delivery that is refused with `401`.

## Before you start

| Check | Requirement |
|---|---|
| Build | The `msteams` feature is compiled into the server. |
| Credentials | Stored in the per-bot Vault path; bot config values are fallbacks where the adapter reads them. |
| Inbound gate | At least one of `teams-app-id` or `teams-security-token` must be set, or every POST is refused. |
| Authority | `botserver/crates/botmsteams/src/adapter.rs`, `auth/mod.rs` and `webhook.rs`. |

Keys read by the adapter:

| Key | Use |
|---|---|
| `teams-app-id` | Microsoft App ID; also the JWT `aud` and the OAuth client id |
| `teams-app-password` | Client secret for the Bot Framework token request |
| `teams-tenant-id` | Tenant for the token endpoint; `botframework.com` is used when empty |
| `teams-service-url` | Outbound service URL; defaults to `https://smba.trafficmanager.net` |
| `teams-bot-id` | Bot id; falls back to the app id |
| `teams-security-token` | Base64 token for outgoing-webhook `HMAC` signatures |

## Steps

1. Register the bot with the Bot Framework and note the app id and password.
2. Store those values under the bot's Vault path using the exact key names above.
3. Choose the inbound scheme: Bot Framework channel traffic presents `Authorization: Bearer <jwt>` and is checked against the app id; an outgoing webhook presents `Authorization: HMAC <sig>` built from the security token.
4. Point the Teams registration at the inbound route described in the [signature matrix](./signature-matrix.md).
5. Send one test activity and confirm a bot reply appears in the conversation.

## Verify

| Check | Expected result |
|---|---|
| Token request | `client_credentials` against `login.microsoftonline.com` returns an access token. |
| Inbound JWT | RS256 only; `aud` equals `teams-app-id`; a key rollover triggers one refresh. |
| Inbound HMAC | Constant-time verify over the raw body; a mismatch answers `401`. |
| Unconfigured | Neither credential set → every POST refused. |
| Attachments | Inbound attachments are normalised by the crate's attachment types. |
| Health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |

## Roll back

1. Remove the Teams app registration or disable its endpoint at the provider.
2. Remove or rotate the credentials you added. The route must keep refusing unauthenticated deliveries.
3. Re-run the Verify table. Do not leave a second authentication scheme enabled "temporarily" — an unconfigured gate must fail closed.

See the [channel overview](./channels.md), the [Telegram Channel](./telegram-channel.md) for a second transport, and [Permissions Reference](../09-security/permissions-reference.md) for the server-side authorisation model.

## Related

- [Channel Integrations](./channels.md) — transports and credentials.
- [Telegram Channel](./telegram-channel.md) — another inbound transport.
- [Inbound Webhook Signature Matrix](./signature-matrix.md) — header and failure status.
- [Permissions Reference](../09-security/permissions-reference.md) — authorisation model.

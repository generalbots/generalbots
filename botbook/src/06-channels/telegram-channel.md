# Telegram Channel 🟡 BETA

The Telegram channel is the `bottelegram` crate: it calls the Bot API with a bot token and accepts deliveries only when the Bot API secret token matches the configured value.

![The Admin guide path: Telegram registration belongs to Admin.](../assets/guides/admin-map.svg)

## When to use

- Registering a Telegram bot and pointing its webhook at the server.
- Configuring the fails-closed inbound gate on a fresh bot.
- Investigating a media message that did not become a turn.

## Before you start

| Check | Requirement |
|---|---|
| Build | The `telegram` feature is compiled into the server. |
| Bot token | Created with [BotFather](https://t.me/BotFather); stored in the bot's Vault path as `telegram-bot-token`. |
| Webhook secret | Stored as `telegram-webhook-secret` and registered as the Bot API `setWebhook` `secret_token`. |
| Authority | `botserver/crates/bottelegram/src/adapter.rs`, `webhook.rs` and `webhook_gate.rs`. |

## Steps

1. Create the bot and obtain its token from [BotFather](https://t.me/BotFather). Store the token under the bot's Vault path; do not paste it into a page or a log.
2. Set `telegram-webhook-secret` to a value you also pass to the Bot API `setWebhook` call as `secret_token`. The route sends `X-Telegram-Bot-Api-Secret-Token` on every delivery and compares it in constant time.
3. Register the inbound webhook URL for the bot. Use the per-bot route when the deployment routes several bots on one host.
4. Send one test message and confirm a bot reply. Media messages are normalised into the bot's message model by the webhook handler.
5. For image or document handling beyond text, see the [Multimodal Module](./multimodal.md).

## Verify

| Check | Expected result |
|---|---|
| Secret configured | A matching header is accepted; a missing or different header is refused. |
| Unconfigured | No secret → every POST refused (`503`) with one configuration error per bot. |
| Unreadable config | A database error fails closed (`500`), not open. |
| Token | The Bot API answers `ok: true` to a send call; an error description is logged, not returned raw. |
| Media | A photo, document, voice, audio, video, location or contact update is recognised by the handler. |
| Health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |

The gate runs before the JSON body is parsed, so an unauthenticated POST never reaches the update decoder. A single configuration error is logged once per bot to prevent a stranger from flooding the log.

## Roll back

1. Remove the webhook registration through the Bot API.
2. Delete or rotate `telegram-webhook-secret` and the bot token. The route must continue to refuse deliveries without a valid secret.
3. Re-run the Verify table. Keep the crate and feature unchanged unless the channel itself is being removed.

See the [channel overview](./channels.md), the [Teams Channel](./teams-channel.md) for a second transport, and [Permissions Reference](../09-security/permissions-reference.md) for authorisation.

## Related

- [Channel Integrations](./channels.md) — transports and credentials.
- [Teams Channel](./teams-channel.md) — another inbound transport.
- [Multimodal Module](./multimodal.md) — media handling.
- [Inbound Webhook Signature Matrix](./signature-matrix.md) — the fails-closed gate.
- [Permissions Reference](../09-security/permissions-reference.md) — authorisation model.

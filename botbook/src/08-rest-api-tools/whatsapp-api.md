# WhatsApp API 🟡 BETA

Five routes, all mounted by the `botwhatsapp` crate when the `whatsapp` feature
is compiled in (`botwhatsapp/src/lib.rs:28-35`). The webhook pair is public;
the other three require `Authorization: Bearer <token>`
(`botsecurity-auth/src/auth_api/public_routes.rs:143-144`).

Setup, credentials and behaviour are on the
[WhatsApp Channel](../06-channels/whatsapp-channel.md) page.

> This page is hand-written. `scripts/gen_api_reference.py` reads
> `.route("…", get(…))` literals, and these routes are declared with `const`
> paths plus handler paths, so the generated reference does not include them.

## Webhook — receive deliveries

`POST /api/whatsapp/webhook`

Called by Meta. The body must be the **raw** bytes: the signature covers the
exact serialisation Meta sent. Requires `X-Hub-Signature-256: sha256=<hex>`
keyed with the app secret; an unconfigured secret refuses every delivery
(`botwhatsapp/src/webhooks.rs:228-312`).

| Status | Body | When |
|---|---|---|
| `200` | `ok` | delivery accepted (turns run asynchronously) |
| `200` | `ignored` | `object` is not `whatsapp_business_account` |
| `400` | `Invalid payload` | body is not valid JSON for the envelope |
| `403` | `Invalid signature` | header missing or digest mismatch |
| `403` | `Webhook signature not configured` | the connection's **App Secret** is empty |

Repeated message ids are dropped (last 1,000 remembered); `statuses` entries are
logged only.

## Webhook — subscription handshake

`GET /api/whatsapp/webhook`

Meta's verification call. Query parameters `hub.mode`, `hub.verify_token` and
`hub.challenge`.

| Status | Body | When |
|---|---|---|
| `200` | the challenge, verbatim | mode is `subscribe` and the token matches |
| `400` | `Missing challenge` | no `hub.challenge` |
| `403` | `Invalid mode` | `hub.mode` is not `subscribe` |
| `403` | `Invalid verify token` | token absent or different |
| `403` | `Verification token not configured` | the connection's **Webhook Verify Token** is empty |

The comparison is constant time (`webhooks.rs:100-123`).

## Send a text message

`POST /api/whatsapp/send`

| Field | Type | Required | Description |
|---|---|---|---|
| `to` | string | yes | phone number; digits are kept and `55` is prefixed when the number does not start with `5` (`utils.rs:1`) |
| `message` | string | yes | text, split at 4,096 bytes for delivery |
| `bot_id` | string (uuid) | no | bot that sends; an invalid value falls back to the nil uuid |

```bash
curl -X POST http://localhost:8080/api/whatsapp/send \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"to": "+5511999990000", "message": "Your order #1234 has been shipped!"}'
```

| Status | Body |
|---|---|
| `200` | `{"status":"sent"}` |
| `500` | `{"error":"<sanitized message>"}` — provider refusal, or no bot resolved |

The turn is also written to `message_history` with `role: 2`
(`message_processing.rs:78-99`). Text only: there is no media, template, button or
list parameter. This is a WhatsApp Business Cloud API message to a contact
number, not a WhatsApp Channel post; no Channel id is accepted.

## Status

`GET /api/whatsapp/status`

```json
{"status": "configured", "webhook": "/api/whatsapp/webhook"}
```

`status` is `configured` only when both the **Webhook Verify Token** and the
**Access Token** of the bot's WhatsApp Business connection resolve; otherwise
`not_configured`
(`botwhatsapp/src/api.rs:57-72`). It does not call Meta.

## Sessions

`GET /api/whatsapp/sessions`

Returns the **most recent 100 rows of `user_sessions`**, not a WhatsApp-scoped
list: the query has no channel filter and no ordering
(`botwhatsapp/src/api.rs:74-103`).

```json
{"sessions": [{"id": "…", "user_id": "…", "bot_id": "…", "message_count": 4}]}
```

| Status | Body |
|---|---|
| `200` | `{"sessions":[…]}` |
| `500` | `{"error":"<sanitized message>"}` |

## Credentials

Read once when the router is built (`botserver/src/whatsapp/mod.rs:130-160`), from
the bot's **WhatsApp Business** connection: the three secret-shaped fields from
the connection's Vault entry, the two ids and the base URL from the connection
record (`botintegrations/src/runtime_credentials.rs:62-94`). The adapter asks for
the legacy key names below and `read_legacy_key` translates them.

| Integrations field | Legacy key | Required |
|---|---|---|
| **Phone Number ID** | `whatsapp-phone-number-id` / `whatsapp_phone_number_id` | yes |
| **Access Token** | `whatsapp-api-key` / `whatsapp_api_key` | yes |
| **Webhook Verify Token** | `whatsapp-verify-token` / `whatsapp_verify_token` | yes |
| **App Secret** | `whatsapp-app-secret` / `whatsapp_app_secret` | yes |
| **WABA ID** | `whatsapp-business-account-id` / `whatsapp_business_account_id` | no |
| **Graph API Base URL** | `whatsapp-api-url` / `whatsapp_api_url` | no (default `https://graph.facebook.com/v21.0`) |

The six 4xx bodies above that name a missing secret therefore describe an empty
field on that connection, not a missing CSV row.

## See Also

- [WhatsApp Channel](../06-channels/whatsapp-channel.md) — setup, media, limits
- [Conversations API](./conversations-api.md) — chat and message handling
- [Email API](./email-api.md) — email channel
- [Notifications API](./notifications-api.md) — multi-channel notifications

# WhatsApp Admin Automation 🟡 BETA

WhatsApp automation in this server is the webhook, send, status and session routes in `botwhatsapp`; account creation at Meta is an external provider task and is not implemented here.

![The Admin guide path: WhatsApp operations belong to Admin.](../assets/guides/admin-map.svg)

## When to use

- Checking which WhatsApp routes the server actually mounts.
- Wiring the inbound webhook and the app secret that makes it safe to expose.
- Sending a message or inspecting session state through the server API.

This page does not describe Meta Business Manager provisioning, Business Solution Partner flows, system-user tokens or credit-line APIs. No such adapter or endpoint exists in this repository; do not configure invented keys such as a BSP mode or a pre-verified number pool.

## Before you start

| Check | Requirement |
|---|---|
| Build | The `whatsapp` feature is compiled into the server. |
| Credentials | Per-bot Vault entry; `config.csv` keys are fallbacks where the adapter reads them. |
| Default bot | The module resolves the first active bot, falling back to the `default` bot. |
| Gate | Without an app secret the inbound POST route refuses every delivery. |

| Route | Method | Purpose |
|---|---|---|
| `/api/whatsapp/webhook` | POST | Receive a Meta delivery |
| `/api/whatsapp/webhook` | GET | Answer the Meta subscription handshake |
| `/api/whatsapp/send` | POST | Send a message |
| `/api/whatsapp/status` | GET | Report channel status |
| `/api/whatsapp/sessions` | GET | Report session state |

## Steps

1. Store the provider values under the bot's Vault path: `whatsapp_api_key`, `whatsapp_phone_number_id`, `whatsapp_verify_token`, `whatsapp_app_secret`, `whatsapp_business_account_id` and, when needed, `whatsapp_api_url`. The `config.csv` fallbacks use the dashed spellings `whatsapp-api-key`, `whatsapp-phone-number-id`, `whatsapp-verify-token`, `whatsapp-app-secret`, `whatsapp-business-account-id` and `whatsapp-api-url`.
2. Register the Meta webhook with the same verify token, and point the subscription at `/api/whatsapp/webhook`. The send path defaults to `https://graph.facebook.com/v21.0` when no API URL is configured.
3. Set the app secret. The POST gate checks `X-Hub-Signature-256` over the raw body in constant time; a missing secret refuses the delivery.
4. Follow the [quick start](./whatsapp-quick-start.md) for the provider-side sequence and the [webhook guide](./whatsapp-webhooks.md) for payload and retry handling. Full key setup is in [WhatsApp Channel Configuration](../10-configuration-deployment/whatsapp-channel.md).

## Verify

| Check | Expected result |
|---|---|
| Handshake | A valid `hub.verify_token` is echoed back as `hub.challenge`. |
| Signed POST | A valid delivery becomes a bot turn. |
| Unsigned POST | Refused; the log names the app-secret configuration to set. |
| Send | `POST /api/whatsapp/send` returns the provider result without exposing the token. |
| Status / sessions | `GET /api/whatsapp/status` and `GET /api/whatsapp/sessions` answer without credential material. |
| Health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |

## Roll back

1. Remove the Meta webhook subscription created in the Steps.
2. Remove or rotate the Vault values you added. The POST route must keep refusing unsigned deliveries.
3. Re-run the Verify table. Account-level changes made at Meta must be reversed at Meta; the server has no provisioning endpoint to call.

## Related

- [WhatsApp Quick Start](./whatsapp-quick-start.md)
- [WhatsApp Webhooks](./whatsapp-webhooks.md)
- [WhatsApp Channel Configuration](../10-configuration-deployment/whatsapp-channel.md)
- [Inbound Webhook Signature Matrix](./signature-matrix.md)

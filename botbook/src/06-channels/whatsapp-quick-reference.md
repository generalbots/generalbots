# Quick Reference Guide 🟡 BETA

A compact lookup for the WhatsApp keys, routes, headers and failure states the server actually implements.

![The Admin guide path: WhatsApp reference belongs to Admin.](../assets/guides/admin-map.svg)

## When to use

- Checking the exact spelling of a WhatsApp configuration key or route.
- Comparing the GET handshake with the POST signature gate.
- Confirming that a missing credential fails closed.

## Before you start

| Check | Requirement |
|---|---|
| Secrets | Per-bot Vault entry; the dashed config keys are fallbacks. |
| Route | `https://<your-public-host>/api/whatsapp/webhook` — use a hostname, not an internal address. |
| Ports | API `8080`, suite `3000`, cloud `4000`, login `5000` (root `AGENTS.md`). |
| Authority | `botserver/src/whatsapp/mod.rs` and `botserver/crates/botwhatsapp/src/lib.rs`. |

## Steps

1. Use the key table when configuring the bot.

| Vault key | Config fallback | Purpose |
|---|---|---|
| `whatsapp_api_key` | `whatsapp-api-key` | Graph API token |
| `whatsapp_phone_number_id` | `whatsapp-phone-number-id` | Sending number |
| `whatsapp_verify_token` | `whatsapp-verify-token` | GET handshake |
| `whatsapp_app_secret` | `whatsapp-app-secret` | POST HMAC secret |
| `whatsapp_business_account_id` | `whatsapp-business-account-id` | WABA identifier |
| `whatsapp_api_url` | `whatsapp-api-url` | Optional base URL; defaults to `https://graph.facebook.com/v21.0` |

2. Use the route table when wiring subscriptions or client calls.

| Route | Method | Purpose |
|---|---|---|
| `/api/whatsapp/webhook` | GET | Subscription handshake (`hub.mode`, `hub.challenge`, `hub.verify_token`) |
| `/api/whatsapp/webhook` | POST | Inbound delivery; requires `X-Hub-Signature-256` |
| `/api/whatsapp/send` | POST | Send a message |
| `/api/whatsapp/status` | GET | Channel status |
| `/api/whatsapp/sessions` | GET | Session state |

3. Check the gate before blaming the provider.

| Condition | Result |
|---|---|
| App secret empty | Every POST refused; log names the configuration to set. |
| Signature missing or wrong | Refused; the digest is HMAC-SHA256 over the raw body with a mandatory lowercase `sha256=` prefix. |
| Verify token wrong | GET handshake refused (`403`). |
| Phone number id or API key empty | Sending logs a configuration warning and fails. |
| Repeated message id | Dropped by the bounded dedup cache. |

4. For message payload shapes and retry behaviour see [WhatsApp Webhooks](./whatsapp-webhooks.md); for provider-side code see the [examples](./whatsapp-examples.md).

## Verify

| Check | Expected result |
|---|---|
| Handshake | Valid verify token echoed as `hub.challenge`, byte for byte. |
| Signed delivery | Valid signature accepted and turned into a turn. |
| Unsigned delivery | Refused (`403`). |
| Send | Provider accepts the message; no token in the response. |
| Health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |

## Roll back

1. Remove the Meta subscription and any credentials you added.
2. Rotate a key if it may have been exposed; never store it in this page.
3. Re-run the Verify table. The gate must remain fails-closed.

General troubleshooting is indexed in [Troubleshooting](../12-ecosystem-reference/troubleshooting.md); the chapter index is [here](./README.md).

## Related

- [Chapter overview](./README.md)
- [WhatsApp Webhooks](./whatsapp-webhooks.md)
- [Code Examples for WhatsApp Integration](./whatsapp-examples.md)
- [Inbound Webhook Signature Matrix](./signature-matrix.md)
- [Troubleshooting](../12-ecosystem-reference/troubleshooting.md)

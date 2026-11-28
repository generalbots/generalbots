# Quick Start Guide 🟡 BETA

Connect a Meta WhatsApp Cloud API number to a bot by storing the provider credentials in Vault and registering a verified inbound webhook.

![The Admin guide path: WhatsApp setup belongs to Admin.](../assets/guides/admin-map.svg)

## When to use

- A first-time connection of a WhatsApp Business number to a bot.
- Moving an existing number to the server's `/api/whatsapp/webhook` route.
- Checking that an installation has all four required credentials before traffic is enabled.

## Before you start

| Check | Requirement |
|---|---|
| Provider | A Meta app with the WhatsApp product and a phone number; account creation happens at Meta, not in this server. |
| Build | The `whatsapp` feature is compiled into the server. |
| Ports | API `8080`, suite `3000`, cloud `4000`, login `5000` (root `AGENTS.md`). |
| Secrets | Vault is the source of truth; the dashed config keys are fallbacks only. |
| Authority | `botserver/src/whatsapp/mod.rs` and `botserver/crates/botwhatsapp/src/`. |

## Steps

1. At Meta, create the app, add the WhatsApp product, and register the phone number. Complete the provider's verification step there; the server does not automate it.
2. Resolve the bot's organisation, branch and bot ids, then store the credentials in the per-bot Vault path `secret/gbo/{org_id}/{branch_id}/{bot_id}`:

| Vault key | Config fallback | Purpose |
|---|---|---|
| `whatsapp_api_key` | `whatsapp-api-key` | Graph API token |
| `whatsapp_phone_number_id` | `whatsapp-phone-number-id` | Sending number |
| `whatsapp_verify_token` | `whatsapp-verify-token` | GET handshake |
| `whatsapp_app_secret` | `whatsapp-app-secret` | POST signature gate |
| `whatsapp_business_account_id` | `whatsapp-business-account-id` | WABA identifier |
| `whatsapp_api_url` | `whatsapp-api-url` | Optional; defaults to `https://graph.facebook.com/v21.0` |

3. Register the webhook URL as `https://<your-public-host>/api/whatsapp/webhook`, subscribe to messages, and use the same verify token you stored. Use a hostname, never an internal address.
4. Restart the server after the values are in place: the WhatsApp adapter is built at boot.
5. Send one inbound test message and one outbound message through `POST /api/whatsapp/send`.
6. If a step fails, use the [quick reference](./whatsapp-quick-reference.md) and [troubleshooting guide](../12-ecosystem-reference/troubleshooting.md).

## Verify

| Check | Expected result |
|---|---|
| Handshake | A valid `hub.verify_token` is echoed back as `hub.challenge`. |
| Signed delivery | A valid `X-Hub-Signature-256` delivery becomes a bot turn. |
| Unsigned delivery | Refused with `403`; the log names the app-secret configuration to set. |
| Outbound | A send call succeeds and the token never appears in the response. |
| Health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |

## Roll back

1. Remove the webhook subscription at Meta.
2. Remove or rotate the Vault values you added. The inbound route must keep refusing unsigned deliveries.
3. Re-run the Verify table. Keep any account-level change made at Meta reversible at Meta; the server has no provisioning API.

See the [chapter overview](./README.md) for the rest of this chapter. Questions about the product can be raised on [Discord](https://discord.gg/general-bots).

## Related

- [Chapter overview](./README.md) — index of this chapter.
- [WhatsApp Webhooks](./whatsapp-webhooks.md) — payload, handshake and retries.
- [WhatsApp Admin Automation](./whatsapp-admin-automation.md) — routes and credential resolution.
- [Inbound Webhook Signature Matrix](./signature-matrix.md) — gate and failure status.
- [Troubleshooting](../12-ecosystem-reference/troubleshooting.md) — general troubleshooting index.

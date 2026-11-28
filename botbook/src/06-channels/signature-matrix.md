# Inbound Webhook Signature Matrix 🟡 BETA

Each inbound channel route performs its own authenticity check, and every hardened route fails closed when its credential is missing.

![The Admin guide path: securing inbound routes belongs to Admin.](../assets/guides/admin-map.svg)

## When to use

- Exposing a provider's delivery route on the public API surface.
- Deciding which verification secret a provider registration must carry.
- Diagnosing a channel that accepts no traffic after a fresh install.

Authority: the channel crates under `botserver/crates/bot*`, the routes mounted in `botserver/src/main_module/routes/feature_routers/make_saas_router.rs`, and `scripts/check_webhook_auth.py --list`.

## Before you start

| Check | Requirement |
|---|---|
| Route inventory | Confirm the route exists before writing a proxy rule for it. |
| Secret | The verification secret is configured in Vault or the bot configuration, never in a page or a log. |
| Raw body | The handler must read `Bytes` and verify before parsing JSON; re-serialising changes the digest. |
| Gate script | `scripts/check_webhook_auth.py` requires every inbound route to call a verifier; its allowlist is shrink-only. |

## Steps

1. Read the matrix and identify the channel's route, header and unconfigured behaviour.

| Channel | Inbound route | Verification | Behaviour when unconfigured |
|---|---|---|---|
| WhatsApp Cloud API | `GET/POST /api/whatsapp/webhook` | `X-Hub-Signature-256` HMAC-SHA256 over the **raw** body | Rejects every POST (`403`) |
| Telegram | `POST /webhook/telegram`, `POST /webhook/telegram/:bot_name` | `X-Telegram-Bot-Api-Secret-Token`, constant-time compare | Rejects every POST (`503`) |
| Microsoft Teams | `POST /api/msteams/messages` | `Authorization: Bearer` Bot Framework JWT, or `HMAC` outgoing-webhook signature | Rejects every POST (`401`) |
| Instagram / Messenger | `GET/POST /api/instagram/webhook` | `X-Hub-Signature-256` HMAC-SHA256 over the **raw** body (POST) + `hub.verify_token` (GET) | Rejects every POST and handshake (`503`) |
| Stripe (billing) | `POST /api/billing/webhook` | `stripe-signature` HMAC-SHA256 with 300 s tolerance | Rejects when no webhook secret is configured |
| Outbound settings webhooks | delivered by the server, not received | `X-Webhook-Signature` HMAC-SHA256 over the payload | — |

2. Configure the credential named in the fails-closed table. Every anonymous inbound route refuses traffic until it is set.

| Channel | Credential | Unconfigured | Status |
|---|---|---|---|
| WhatsApp | `whatsapp_app_secret` (Vault) / `whatsapp-app-secret` (config.csv) | every POST refused | `403` |
| Microsoft Teams | `teams-app-id` (Bot Framework JWT) and/or `teams-security-token` (HMAC) | every POST refused when neither is set | `401` |
| Stripe | webhook secret | every POST refused | `400` |
| Telegram | `telegram-webhook-secret` | every POST refused, one config error per bot | `503` |
| Instagram / Messenger | `instagram-app-secret` (POST) and `instagram-verify-token` (GET) | every POST and handshake refused | `503` |

3. Register the same value at the provider. Telegram requires it as the Bot API `setWebhook` `secret_token`; Teams uses the Bot Framework app id or the outgoing-webhook token.

4. Confirm the handler compares secrets in constant time and verifies the digest against the raw bytes. WhatsApp requires the lowercase `sha256=` prefix; an uppercase digest is rejected rather than normalised.

### WhatsApp

`handle_webhook` reads the body as `Bytes` and parses JSON only after the gate. A bounded dedup cache drops redelivered message ids. The GET handshake echoes `hub.challenge` verbatim after checking `hub.verify_token` in constant time; `DeliveryAuth` keeps `Unconfigured` and `Mismatch` separate so the log names the operator action.

### Telegram

`verify_webhook_secret_for_bot` compares `telegram-webhook-secret` with the header in constant time before JSON parsing. A missing secret is logged once per bot (`warn_unconfigured_once`), so a stranger cannot flood the log.

### Microsoft Teams

`handle_incoming` calls `auth::authorize` before parsing the activity. RS256 is mandatory for Bot Framework tokens (algorithm confusion is refused); the `kid` selects a cached key with one refresh on rollover. Outgoing-webhook `HMAC` signatures are compared with `Mac::verify_slice`. The outbound side authenticates separately in `botmsteams/src/adapter.rs`.

### Instagram / Messenger

The GET handshake requires `hub.mode=subscribe` and an exact `instagram-verify-token`; the POST gate requires `X-Hub-Signature-256` built from `instagram-app-secret` and the raw body. Both gates fail closed. The current handler reads only `message.text`: postbacks and attachments do not produce a turn.

### Stripe

`handle_stripe_webhook` splits `stripe-signature` into `t` and `v1`, signs `"{t}.{payload}"` and rejects timestamps older than 300 seconds. Its digest comparison short-circuits (`!=`) rather than comparing in constant time, unlike the WhatsApp and Telegram gates.

### Outbound settings webhooks

`X-Webhook-Signature` carries a v2 HMAC-SHA256 (`v2=` prefix) keyed by a secret in `secret/gbo/settings/webhooks/{webhook_id}`. Signed material is `v2.<timestamp>.<nonce>.<raw body>`; receivers enforce a 300-second skew and cache nonces. The legacy v1 scheme is neither produced nor accepted. Destination validation requires HTTPS when `GB_ENV=production`.

## Verify

| Check | Expected result |
|---|---|
| Valid delivery | Accepted and turned into a bot turn where the channel supports it. |
| Missing secret | Refused with the status in the fails-closed table. |
| Wrong signature | Refused; the log records the reason, never the secret. |
| Replay | An old Stripe timestamp or a repeated outbound nonce is rejected. |
| Gate enumeration | `scripts/check_webhook_auth.py --list` shows the route you configured. |

Channels without an inbound HTTP handler: Slack and Discord are outbound only, e-mail inbound is an IMAP poller, and the Twilio SMS module is a payload parser with no route.

## Roll back

1. Remove the provider subscription or webhook registration you created.
2. Remove or rotate the verification secret. The route must continue to refuse anonymous deliveries.
3. Re-run the Verify table and confirm a missing secret still fails closed.

For the wider signing model, see [Security Features](../09-security/security-features.md) and [Input Guardrails](../09-security/input-guardrails.md).

## Related

- [WhatsApp Webhooks](./whatsapp-webhooks.md) — envelope, retries and payloads.
- [WhatsApp Channel Configuration](../10-configuration-deployment/whatsapp-channel.md) — Vault keys and app secret setup.
- [Production Readiness Gate](../10-configuration-deployment/production-readiness.md) — `security-webhooks` and `webhook-auth` checks.
- [Telegram Channel](./telegram-channel.md) — bot registration.
- [Teams Channel](./teams-channel.md) — Bot Framework registration.

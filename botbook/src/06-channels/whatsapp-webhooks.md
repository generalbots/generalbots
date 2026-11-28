# Webhook Configuration Guide 🟡 BETA

The WhatsApp webhook is a single public route that answers Meta's subscription handshake and verifies every delivery with an HMAC over the raw request body before parsing it.

![The Admin guide path: webhook configuration belongs to Admin.](../assets/guides/admin-map.svg)

## When to use

- Registering or changing the Meta webhook subscription for a bot.
- Checking why a delivery is refused or duplicated.
- Deciding whether an inbound payload becomes a bot turn.

The Twilio SMS module in this repository is a payload parser with no inbound HTTP route. Twilio webhook handlers described in older pages are not mounted by the server; see the [signature matrix](./signature-matrix.md) for the actual route inventory.

## Before you start

| Check | Requirement |
|---|---|
| Route | `GET/POST /api/whatsapp/webhook`, exposed through a public hostname. |
| Verify token | Stored per bot as `whatsapp_verify_token` (Vault) or `whatsapp-verify-token` (config fallback). |
| App secret | Stored per bot as `whatsapp_app_secret` (Vault) or `whatsapp-app-secret` (config fallback). |
| Authority | `botserver/crates/botwhatsapp/src/webhooks.rs` and `utils.rs`. |

## Steps

1. Register `https://<your-public-host>/api/whatsapp/webhook` with Meta, subscribe to `messages`, and supply the verify token you stored. Use a hostname, never an internal address.

| Handshake parameter | Meaning |
|---|---|
| `hub.mode` | Must be `subscribe` |
| `hub.challenge` | Echoed back verbatim on success |
| `hub.verify_token` | Compared in constant time with the configured token |

2. Configure the app secret. Without it the POST route refuses every delivery; accepting an unsigned POST would let any caller drive a bot session.

3. Confirm the signature format. Meta sends `X-Hub-Signature-256: sha256=<hex>`; the server computes `HMAC-SHA256(app_secret, raw_body)`, requires the lowercase prefix, rejects an uppercase digest, and compares in constant time.

4. Understand the processing order: the body is read as `Bytes`, the signature gate runs, JSON is parsed *after* the gate, message ids pass through a bounded dedup cache, and the text or media is normalised into a bot turn. Re-serialising the body before verification would change the digest.

5. Investigate failures with the [quick reference](./whatsapp-quick-reference.md) and the [troubleshooting guide](../12-ecosystem-reference/troubleshooting.md).

## Verify

| Check | Expected result |
|---|---|
| Valid handshake | `hub.challenge` returned byte for byte. |
| Missing app secret | POST refused (`403`); log names `whatsapp_app_secret`. |
| Valid signature | Delivery accepted; one bot turn produced. |
| Replayed id | Dropped by the dedup cache. |
| Health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |

## Roll back

1. Remove the Meta subscription you created.
2. Remove or rotate the verify token and app secret. The route must continue to refuse unsigned deliveries.
3. Re-run the Verify table. Any provider-side change not made in the server must be reversed at the provider.

The wider signing model, including why the gate fails closed, is in the [chapter security notes](./README.md#security-notes).

## Related

- [Inbound Webhook Signature Matrix](./signature-matrix.md) — gate and failure status by channel.
- [WhatsApp Quick Start](./whatsapp-quick-start.md) — provider-side setup.
- [Chapter overview](./README.md)

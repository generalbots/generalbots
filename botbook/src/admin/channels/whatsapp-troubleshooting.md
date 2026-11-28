# Troubleshooting Guide 🟡 BETA

Diagnose WhatsApp delivery and sending failures by checking the server's configuration gate before the provider's account state.

![The Admin guide path: channel troubleshooting belongs to Admin.](../../assets/guides/admin-map.svg)

## When to use

- A delivery is refused, a handshake fails, or a message produces no bot turn.
- A send call fails or a number is not accepted by the provider.
- An operator needs to know which failure is a server configuration error and which is provider-side.

Every inbound gate is fails-closed: an unconfigured secret means no traffic, by design. See the [signature matrix](./signature-matrix.md) for the exact status codes.

## Table of Contents

- [Diagnostic Tools](#diagnostic-tools)
- [Verification Issues](#verification-issues)
- [Webhook Problems](#webhook-problems)
- [API Errors](#api-errors)
- [Message Delivery Failures](#message-delivery-failures)
- [Twilio-Specific Issues](#twilio-specific-issues)
- [Meta-Specific Issues](#meta-specific-issues)
- [Performance Issues](#performance-issues)
- [Issue: LLM Hallucination Loop](#issue-llm-hallucination-loop)
- [Security Issues](#security-issues)

## Before you start

| Check | Requirement |
|---|---|
| Health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |
| Secrets | Per-bot Vault entry has `whatsapp_app_secret`, `whatsapp_verify_token`, `whatsapp_api_key` and `whatsapp_phone_number_id`. |
| Log location | `botserver.log` on the host; never paste tokens into a report. |
| Authority | `botserver/crates/botwhatsapp/src/` and root `AGENTS.md` for ports. |

## Steps

1. Follow the diagnostic sequence in [Diagnostic Tools](#diagnostic-tools).
2. Match the symptom to one of the sections below and apply only that change.
3. Re-run the Verify table after each change; do not batch several configuration edits.

### Diagnostic Tools

| Check | Command / expected result |
|---|---|
| API health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |
| Server log | `grep -E "ERROR|WARN" botserver.log \| tail -20` — read the reason, never a credential value. |
| Webhook reachability | Send a request from the provider console to the public hostname; a local tunnel is only for development. |
| Provider status | Check the app's webhook status at Meta. |

### Verification Issues

A handshake failure means `hub.mode` was not `subscribe`, `hub.verify_token` did not match the configured token, or `hub.challenge` was missing. Compare the token in Vault with the value registered at Meta; the comparison is constant time and exact.

### Webhook Problems

A refused POST almost always means an empty `whatsapp_app_secret` or a signature that does not match the **raw** body. The server requires the lowercase `sha256=` prefix before it parses JSON, so a proxy that rewrites the body breaks the digest. Replayed message ids are dropped by the bounded dedup cache.

### API Errors

A send failure with "WhatsApp not configured" means the phone number id or API key is empty. Check the per-bot Vault entry first, then the dashed config-key fallback. Provider-side error details stay in the server log; callers receive a sanitized response.

### Message Delivery Failures

If a delivery has no bot turn, confirm the signature gate passed, the message id was not a duplicate, and the payload contained text or supported media. Media ingestion can take longer and is a common cause of provider retries, which the dedup cache then drops.

### Twilio-Specific Issues

The Twilio SMS module in this repository parses payloads but registers no inbound HTTP route. Twilio webhook handlers and voice verification flows are not server features; a failure there belongs to the external integration, not to `/api/whatsapp/webhook`.

### Meta-Specific Issues

An unapproved number or an expired token is a provider-side condition. Re-check the app's WhatsApp configuration and rotate the credential in Vault; the server does not provision Meta accounts.

### Performance Issues

A slow webhook response is usually media ingestion. Confirm the handler answers quickly enough to avoid provider retries and that the dedup cache is doing its job. Keep the response path free of blocking external calls.

### Issue: LLM Hallucination Loop

A repeated identical token stream is a model failure, not a webhook failure. Check the log for repeated turns and review the provider configuration in [LLM Providers](./llm-providers.md); do not change the webhook gate to work around it.

### Security Issues

If a token may have been exposed, rotate it at the provider and remove the value from Vault before reconfiguring. Never log a token, query string or signature. An unconfigured gate must refuse traffic, not accept it.

## Verify

| Check | Expected result |
|---|---|
| Valid handshake | `hub.challenge` echoed exactly. |
| Signed delivery | One bot turn. |
| Unsigned delivery | Refused with `403`. |
| Send | Provider accepts; no secret in the response. |
| Health | `/health` returns `200`. |

## Roll back

1. Undo the single configuration change you made and restore the previous Vault value.
2. Re-run the Verify table. If a credential was exposed, rotate it rather than reusing it.
3. Keep the gate fails-closed at every step.

For help, use the [chapter index](./README.md) or the [Discord community](https://discord.gg/general-bots).

## Related

- [Inbound Webhook Signature Matrix](./signature-matrix.md)
- [WhatsApp Quick Reference](./whatsapp-quick-reference.md)
- [WhatsApp Webhooks](./whatsapp-webhooks.md)
- [LLM Providers](./llm-providers.md)

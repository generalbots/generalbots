# Code Examples for WhatsApp Integration 🟡 BETA

These examples show the two supported call surfaces: the BASIC `SEND TO` keyword from a bot script, and provider-side calls made by an external service with credentials read from the environment.

![The Admin guide path: WhatsApp examples belong to Admin.](../../assets/guides/admin-map.svg)

## When to use

- Sending a message from a bot script without calling the Graph API directly.
- Building an external helper that posts to the provider or forwards a webhook.
- Checking the shape of a delivery before wiring it to the server route.

Never put a token, phone number id or internal address in source. Read them from Vault or environment variables.

## Before you start

| Check | Requirement |
|---|---|
| BASIC | The `SEND TO` keyword is registered in `botbasic_comms/src/keywords/universal_messaging/`. |
| Server routes | `/api/whatsapp/send`, `/api/whatsapp/webhook`, `/api/whatsapp/status`, `/api/whatsapp/sessions`. |
| Credentials | Per-bot Vault entry; external helpers read `WHATSAPP_API_KEY` and `WHATSAPP_PHONE_NUMBER_ID` from the environment. |
| Authority | `botserver/crates/botwhatsapp/src/lib.rs` and the universal-messaging keyword registration. |

## Steps

- [BASIC Examples](#basic-examples) — sending from a bot script.
- [Node.js Examples](#nodejs-examples) — an external helper.
- [Python Examples](#python-examples) — an external helper.
- [Common Use Cases](#common-use-cases) — how the surfaces combine.
- [Advanced Scenarios](#advanced-scenarios) — delivery verification and retries.

### BASIC Examples

```basic
SEND TO "whatsapp:5511999999999", "Hello from General Bots!"
SEND FILE TO "whatsapp:5511999999999", "report.pdf"
```

The channel name is part of the target, not a separate keyword argument. The server resolves the recipient through the WhatsApp adapter; the credential stays in Vault.

### Node.js Examples

```javascript
const token = process.env.WHATSAPP_API_KEY;
const phoneNumberId = process.env.WHATSAPP_PHONE_NUMBER_ID;
const base = process.env.WHATSAPP_API_URL ?? 'https://graph.facebook.com/v21.0';

const response = await fetch(`${base}/${phoneNumberId}/messages`, {
  method: 'POST',
  headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' },
  body: JSON.stringify({
    messaging_product: 'whatsapp',
    to: process.env.WHATSAPP_TEST_RECIPIENT,
    text: { body: 'Hello from General Bots!' }
  })
});
console.log(response.status);
```

### Python Examples

```python
import os
import requests

base = os.environ.get("WHATSAPP_API_URL", "https://graph.facebook.com/v21.0")
phone_number_id = os.environ["WHATSAPP_PHONE_NUMBER_ID"]
token = os.environ["WHATSAPP_API_KEY"]

response = requests.post(
    f"{base}/{phone_number_id}/messages",
    headers={"Authorization": f"Bearer {token}"},
    json={
        "messaging_product": "whatsapp",
        "to": os.environ["WHATSAPP_TEST_RECIPIENT"],
        "text": {"body": "Hello from General Bots!"},
    },
)
print(response.status_code)
```

### Common Use Cases

| Goal | Surface |
|---|---|
| A bot answers an inbound message | Server webhook route; no external helper needed |
| A bot sends a notification | `SEND TO` in BASIC |
| An external service sends a notification | The Node.js or Python helper above |
| Inspect channel state | `GET /api/whatsapp/status` and `GET /api/whatsapp/sessions` |

### Advanced Scenarios

When forwarding a delivery, verify `X-Hub-Signature-256` over the **raw** body before parsing JSON, and use the same app secret the server stores. Keep the handshake token identical on both sides. The server drops repeated message ids with a bounded dedup cache; an external forwarder must not create a second turn for the same id.

## Verify

| Check | Expected result |
|---|---|
| BASIC send | A message arrives at the test recipient; no credential appears in the answer. |
| Helper send | Provider returns a success status; values came from environment variables. |
| Webhook | A signed delivery produces one bot turn; an unsigned one is refused. |
| Health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` → `200`. |

## Roll back

1. Remove the test recipient and any helper you deployed.
2. Rotate the credentials if they were copied into a shell history or a log; keep them in Vault.
3. Re-run the Verify table. No example value is a real credential or address.

See the [quick reference](./whatsapp-quick-reference.md) for keys and routes and the [webhook guide](./whatsapp-webhooks.md) for payload handling.

## Related

- [WhatsApp Quick Start](./whatsapp-quick-start.md)
- [WhatsApp Quick Reference](./whatsapp-quick-reference.md)
- [WhatsApp Webhooks](./whatsapp-webhooks.md)
- [Channel Integrations](./channels.md)

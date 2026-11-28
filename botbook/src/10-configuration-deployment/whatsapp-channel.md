# WhatsApp Channel Configuration 🟡 BETA

Connect the WhatsApp Business adapter with the vault-backed credentials, verify the webhook, and send one test message.

*Admin guide · WhatsApp channel runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Connecting WhatsApp Business, after webhook or template failures | Meta app and WABA, credentials in Vault | Set fields, verify webhook, test message | Delivery and webhook both work | Remove connection and revoke token |

## When to use

Use this runbook when a bot must answer on WhatsApp Business or when messages stop arriving.

## Before you start

- The provider seed `whatsapp` in `botserver/src/apps/integration_catalog/providers/social_messaging.rs` declares the live adapter `botwhatsapp`. Its auth profile requires `api_key` (Access Token), `verify_token`, `phone_number_id` and `business_account_id` (WABA).
- Credentials are stored in the secrets vault; the token is never written to config.csv and never enters LLM context.
- The Meta app must have the WhatsApp Business product, a registered phone number and a webhook pointed at this deployment.
- Template messages require an approved template at the provider; a failed template is not fixed by changing a bot script.

## Steps

```bash
# 1. Read the required fields from the catalog source.
sed -n '243,278p' botserver/src/apps/integration_catalog/auth.rs

# 2. In the Meta developer portal: create the app, add WhatsApp Business,
#    register the phone number and copy its Phone Number ID and WABA ID.

# 3. Store the access token, verify token, phone number id and WABA id through
#    the Integrations connection; the credentials stay in the vault.

# 4. Point the webhook at this deployment and verify the subscription using
#    the configured verify token.

# 5. Send one test message in a chat turn and inspect the result.
grep -iE "whatsapp|webhook|ERROR" botserver.log | tail -30
```

## Verify

| Check | Surface | Pass condition |
|---|---|---|
| Fields | catalog `WHATSAPP_FIELDS` | all four values set in the vault |
| Webhook | Meta portal verification | subscription verified |
| Delivery | test message | delivered |
| Templates | approved template | sent successfully |
| Media | inbound image | classified and stored |
| Secrets | repository and logs | no token printed or committed |

## Roll back

🔴 Remove the connection through the documented surface and revoke the access token at Meta, then re-run the table. A leaked token is reported through [incident response](../09-security/incident-response.md).

## Related

- [CARD keyword](../04-basic-scripting/keyword-card.md)
- [SEND TEMPLATE keyword](../04-basic-scripting/keyword-send-template.md)
- [Universal messaging](../04-basic-scripting/universal-messaging.md)
- [SMS providers](./sms-providers.md)
- [Teams channel](./teams-channel.md)

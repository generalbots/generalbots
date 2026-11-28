# SMS Provider Configuration 🟡 BETA

Configure one of the four SMS providers the BASIC keyword actually supports, then send a test message and verify the provider recorded.

*Admin guide · SMS runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Enabling SMS in a bot, after delivery failure | Provider account, credentials in Vault | Set provider and credentials, send test, check result | Delivery succeeds, no secret logged | Restore prior config values |

## When to use

Use this runbook when a bot must send SMS or when messages stop being delivered.

## Before you start

- The registered keyword is `SEND_SMS` (`botbasic_comms/src/keywords/sms/`). The provider is chosen by `sms-provider` and defaults to `twilio` when unset.
- Supported provider names in source are `twilio`, `aws`, `aws_sns`, `sns`, `vonage`, `nexmo` and `messagebird` (`sms_priority.rs`).
- Credentials are read through the bot's configuration source (`get_config`): Twilio uses `twilio-account-sid`, `twilio-auth-token`, `twilio-from-number`; AWS uses `aws-access-key`, `aws-secret-key`, `aws-region`; Vonage uses `vonage-api-key`, `vonage-api-secret`, `vonage-from-number`; MessageBird uses `messagebird-api-key`, `messagebird-originator`.
- Keep credential values in Vault-backed per-bot configuration; never commit them to the repository or print them to a log.

## Steps

```bash
# 1. Confirm the supported provider names in source.
sed -n '20,40p' botserver/crates/botbasic_comms/src/keywords/sms/sms_priority.rs

# 2. Confirm the credential keys the chosen sender reads.
grep -RIn 'get_config' botserver/crates/botbasic_comms/src/keywords/sms --include='*.rs' | head -30

# 3. Set the provider and credentials in the bot's authoritative configuration
#    source (Vault-backed per-bot config preferred). Do not commit the values.

# 4. Send one test SMS from a test turn and record the returned map, which
#    includes the provider name.
grep -E "SEND_SMS|ERROR" botserver.log | tail -30
```

## Verify

| Check | Surface | Pass condition |
|---|---|---|
| Provider name | source list | one of the supported names |
| Credential keys | sender source | all keys the sender reads are set |
| Delivery | test message | delivered |
| Provider reported | result map | expected provider recorded |
| Priority | `sms-default-priority` consumer | respected where used |
| Secrets | repository and logs | no credential value present |

## Roll back

🔴 Restore the prior provider and credential values in the authoritative source and send another test message. A leaked token is revoked at the provider and handled with the [rotation runbook](./operations/runbook-rotate-secrets.md).

## Related

- [SMS keyword](../04-basic-scripting/keyword-sms.md)
- [Universal messaging](../04-basic-scripting/universal-messaging.md)
- [Secrets management](./secrets-management.md)
- [Teams channel](./teams-channel.md)
- [WhatsApp channel](./whatsapp-channel.md)

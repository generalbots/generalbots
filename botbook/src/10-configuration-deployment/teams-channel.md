# Microsoft Teams Channel Configuration 🟡 BETA

Configure the Teams adapter with its real configuration keys, validate the webhook, and verify a message round trip.

*Admin guide · Teams channel runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Connecting a bot to Teams, after webhook failures | Azure Bot registration, keys in Vault | Set keys, configure endpoint, test | Webhook accepted, reply delivered | Remove configuration and disable binding |

## When to use

Use this runbook when a bot must answer in Teams or when Teams messages stop arriving.

## Before you start

- The adapter is `botserver/crates/botmsteams/`. It reads `teams-app-id`, `teams-app-password`, `teams-tenant-id` and `teams-bot-id` from the bot configuration (`adapter.rs`).
- Webhook authentication uses `teams-app-id` and `teams-security-token` (`auth/mod.rs`). A webhook without those values is unauthenticated and must be refused.
- The registration and messaging endpoint are created in the Microsoft Entra / Azure Bot portal; the bot must be enabled for the Teams channel there.
- Keep every credential in Vault-backed per-bot configuration; never commit an app password or security token.

## Steps

```bash
# 1. Confirm the keys the adapter actually reads.
grep -RIn 'teams-app-id\|teams-security-token\|teams-tenant-id\|teams-bot-id' \
  botserver/crates/botmsteams/src --include='*.rs' | head -20

# 2. Register the Azure Bot, enable the Teams channel and set its messaging
#    endpoint to this deployment's Teams webhook URL.

# 3. Store the app id, app password, tenant id, bot id and security token in
#    Vault-backed bot configuration. Do not commit them.

# 4. Send a test message in a personal chat with the bot and observe both the
#    webhook and the reply in the log.
grep -iE "teams|webhook|ERROR" botserver.log | tail -30
```

## Verify

| Check | Surface | Pass condition |
|---|---|---|
| Keys | `adapter.rs` | all four adapter keys set |
| Webhook auth | `auth/mod.rs` | app id and security token required |
| Registration | Azure Bot portal | Teams channel enabled with the right endpoint |
| Personal chat | test message | reply delivered |
| Group chat | test message | reply scoped to the conversation |
| Secrets | repository and logs | no password or token printed |

## Roll back

🔴 Remove the Teams configuration from the bot and disable the channel binding, then re-run the table. A leaked app password is rotated with the [rotation runbook](./operations/runbook-rotate-secrets.md).

## Related

- [CARD keyword](../04-basic-scripting/keyword-card.md)
- [Universal messaging](../04-basic-scripting/universal-messaging.md)
- [Secrets management](./secrets-management.md)
- [SMS providers](./sms-providers.md)
- [WhatsApp channel](./whatsapp-channel.md)

# Runbook: drain or disable one tenant, bot, app or channel

Isolate one workload without disturbing the rest of the fleet, then prove it is gone from the active set.

*Admin guide · isolation runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| One bot burns budget, a tenant must be contained, a channel is compromised | Snapshot, owner approval | Deactivate, drain, kill channel | Bot absent from active fleet, sessions closed | Re-activate through the documented surface |

## When to use

Use this runbook when a single bot, tenant, app or channel must stop serving while the rest of the deployment continues.

## Before you start

- Warn the tenant before closing open sessions: a forced disconnect is visible to users.
- Deactivating a bot stops the drive monitors from materialising new work and stops channels routing to it.
- A channel kill switch operates on a single binding; read the numeric channel type from the row before writing.
- Take a snapshot first so the exact prior state can be restored.

## Steps

```bash
# 1. Find the bot and the sessions still open for it.
psql -h localhost -U postgres -d botserver -c \
  "SELECT id, name, org_id, branch_id, active FROM bots WHERE name = '<bot>';"

# 2. Deactivate the bot through the documented management surface, not by
#    editing a row by hand in production.

# 3. Drain: let open sessions finish, or close them explicitly after warning
#    the tenant. Confirm no new sessions are admitted for that bot.

# 4. Kill switch for one channel binding: read channel_type from the row
#    first, then disable only that binding.
```

## Verify

| Check | Command / surface | Pass condition |
|---|---|---|
| Fleet | query on `bots` | bot absent from the active set |
| Sessions | session query | no new sessions for the bot |
| Channels | binding rows | only the intended binding disabled |
| Others | health and a turn on another bot | unaffected |
| Logs | `botserver.log` | no new work for the disabled bot |

## Roll back

🔴 Re-activate through the same documented surface and re-run the table. A tenant that was contained because of an exposure is not re-enabled until [incident response](../../09-security/incident-response.md) closes the finding.

## Escalation

Owner: platform on-call for service isolation, security on-call for an exposure.

## Related

- [Operations overview](./README.md)
- [LLM outage runbook](./runbook-llm-outage.md)
- [Multi-tenant isolation](../../09-security/multi-tenant-isolation.md)
- [Organizations](../../09-security/organizations.md)

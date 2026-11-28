# Runbook: restore PostgreSQL or OtterIO from backup

Restore damaged data into a scratch copy first, prove the copy, and only then promote it into service.

*Admin guide · data restore runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Corrupt rows, failed migration, lost bucket prefix | Backup dump or snapshot, data-owner approval | Safety dump, scratch restore, promote | Row counts, tenant isolation, smoke chat | Return to the safety dump |

## When to use

Use this runbook when data is damaged or a migration failed mid-apply. Do not restore into a live database while it is being written.

## Before you start

- Approval from the data owner is required. Take a safety dump of the broken state: it is often the only forensic copy.
- Backups are produced by `/opt/gbo/bin/backup-local-host.sh` and `/opt/gbo/bin/backup-remote.sh`; snapshots are listed with `sudo incus snapshot list <container>`.
- Tenant isolation must pass before an incident is closed. Use the same query before and after the restore.

## Steps

```bash
# 1. Is the database reachable, and which migration was last applied?
sudo incus exec tables -- pg_isready
psql -h localhost -U postgres -d botserver -c \
  "SELECT version FROM schema_migrations ORDER BY version DESC LIMIT 5;"

# 2. Take a safety dump of the current (broken) state before anything else.
sudo incus exec tables -- pg_dump -U postgres -F c -f /tmp/safety.dump botserver

# 3. Restore into a scratch database, never straight into the live one.
sudo incus exec tables -- createdb gb_restore_scratch
sudo incus exec tables -- pg_restore -U postgres -d gb_restore_scratch /tmp/safety.dump

# 4. Compare row counts and the tenant-isolation query before promoting.
psql -h localhost -U postgres -d botserver -c \
  "SELECT id, name, org_id FROM bots ORDER BY name;"

# 5. OtterIO: restore the affected prefix from the mirror with oc and Vault
#    credentials. Stop the affected bots first so no writes race the restore.

# 6. Only after the scratch copy verifies: stop the service, rename the live
#    database and promote the restore.
```

## Verify

| Check | Command / surface | Pass condition |
|---|---|---|
| Scratch restore | `pg_restore` into scratch | exit `0` |
| Row counts | query on scratch vs manifest | matches the backup manifest |
| Migration | `schema_migrations` | last applied version as expected |
| Tenant isolation | query on `bots` / scoped table | every bot has an owner |
| Object storage | `oc ls` on the restored prefix | objects present |
| Smoke chat | one turn in a test session | bot reads its own bucket |

## Roll back

🔴 Keep the safety dump. If the promoted copy is wrong, stop the service and restore the safety dump into a fresh database, then re-run the table. Never delete the forensic copy while the incident is open.

## Escalation

Owner: platform on-call with the data owner. Escalate if tenant isolation cannot be proved or if a whole drive must be replaced.

## Related

- [Deploy and rollback runbook](./runbook-deploy-rollback.md)
- [Drive integration](../drive.md)
- [OtterIO storage](../otterio.md)
- [Admin operate guide](../../admin/05-operate.md)

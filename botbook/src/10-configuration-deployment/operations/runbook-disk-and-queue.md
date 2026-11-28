# Runbook: disk full, failed migration or stuck queue

Free space without losing product data, diagnose a migration before re-running it, and clear a queue only after proving the runs are dead.

*Admin guide · resource recovery runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Disk alerts, boot retry on a migration, queue depth not falling | Snapshot, backup dump | Rotate logs, prune counters, inspect migration, mark dead runs | Free space, boot clean, depth falling | Restore from snapshot or dump |

## When to use

Use this runbook when disk usage grows, a migration fails at boot, or queued runs stay in `running` past their deadline.

## Before you start

- Take a snapshot and a database dump before touching a schema. Never re-run a migration blindly.
- The middleware keeps 30 days of operational counters; lowering retention does not touch product data.
- Log rotation is the cheapest space and loses no product data; moving OtterIO data is the last resort.

## Steps

```bash
# 1. Where is the space going?
df -h /
sudo incus exec <container> -- du -sh /opt/gbo/data /opt/gbo/logs

# 2. Queue state: depth, running and dead letters per queue.
psql -h localhost -U postgres -d botserver -c \
  "SELECT queue, status, COUNT(*) FROM runs GROUP BY queue, status ORDER BY 3 DESC;"

# 3. A failed migration leaves the process retrying at boot; read the exact
#    failing statement first.
psql -h localhost -U postgres -d botserver -c \
  "SELECT version FROM schema_migrations ORDER BY version DESC LIMIT 5;"
grep -E "migration|ERROR" /opt/gbo/logs/stdout.log | tail -30

# 4. Rotate logs first, then prune only operational counters, then vacuum.
sudo incus exec <container> -- find /opt/gbo/logs -name "*.log.*" -mtime +7 -delete

# 5. Runs stuck in 'running' past their deadline are dead: mark them failed
#    so the scheduler can retry or the operator can see the failure.
```

## Verify

| Check | Command / surface | Pass condition |
|---|---|---|
| Disk | `df -h /` | headroom restored |
| Logs | `find /opt/gbo/logs` | rotated, no product data removed |
| Migration | `schema_migrations` and boot log | boot completes without retry loop |
| Queue | query on `runs` | depth falls, dead runs marked failed |
| Health | `curl` on `/health` | `200` |

## Roll back

🔴 Restore from the snapshot or dump if a prune removed anything still needed, then re-run the table. A partially applied migration is handled with [restore PostgreSQL/OtterIO](./runbook-restore-backup.md), not with a binary rollback.

## Escalation

Owner: platform on-call. Escalate if space keeps growing after rotation or if a migration cannot be applied cleanly.

## Related

- [Deploy and rollback runbook](./runbook-deploy-rollback.md)
- [Restore backup runbook](./runbook-restore-backup.md)
- [System limits](../system-limits.md)
- [Admin operate guide](../../admin/05-operate.md)

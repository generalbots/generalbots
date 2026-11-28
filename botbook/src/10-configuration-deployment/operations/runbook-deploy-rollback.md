# Runbook: deploy and rollback

Ship a release through CI, or restore the previous known-good binary when the running version fails.

*Admin guide · deploy runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| A release must ship or be reverted | Pre-change snapshot, CI access | Push, watch CI, confirm marker | Health `200`, new deploy marker | Stop service, push prior binary, restart |

## When to use

Use this runbook for a planned release or when an error-rate burn needs an immediate revert. Never copy a locally built binary into production: CI builds and deploys it.

## Before you start

- Take a snapshot, and record the current version from `/api/product` and `ops_deploy_markers`.
- A rollback of the binary does not roll back a migration. Check whether the release included one before reverting.
- Incus stops a process before a file push: a push over a running binary fails with `text file busy`.

## Steps

```bash
# 1. Snapshot and record the current state.
sudo incus snapshot create system pre-deploy-$(date +%Y%m%d%H%M%S)
psql -h localhost -U postgres -d botserver -c \
  "SELECT version, commit_hash, build_date, deployed_at
     FROM ops_deploy_markers ORDER BY deployed_at DESC LIMIT 5;"

# 2. Push to the ALM remote; CI builds and deploys. ALM listens on 4747.
git push alm main
git push origin main

# 3. Watch the run until it finishes.
curl -s "http://<ALM_HOST>:4747/api/v1/repos/GeneralBots/BotServer/actions/runs?per_page=1"

# 4. Rollback only when required: stop BEFORE replacing the binary.
sudo incus exec system -- systemctl stop botserver
sudo incus file push /opt/gbo/bin/botserver.previous system/opt/gbo/bin/botserver
sudo incus exec system -- bash -c 'chmod +x /opt/gbo/bin/botserver && systemctl start botserver'

# 5. UI-only rollback: static files are read per request, so no restart.
sudo incus file push -r /opt/gbo/bin/ui.previous system/opt/gbo/bin/ui
```

## Verify

| Check | Command / surface | Pass condition |
|---|---|---|
| Health | `sudo incus exec system -- curl -s http://localhost:5858/health` | `200` |
| Version | `/api/product` | expected version, commit and build date |
| Marker | query on `ops_deploy_markers` | new row at deploy time |
| Errors | query on `ops_request_metrics` for the last 15 minutes | 5xx share inside the budget |
| Migration | migration list | known applied state, no partial migration |

## Roll back

🔴 The rollback steps above are the rollback. If a migration already ran, follow [restore PostgreSQL/OtterIO](./runbook-restore-backup.md) before assuming the old binary will boot. Two rollbacks without a diagnosis trigger escalation to the incident commander.

## Escalation

Owner: platform on-call. Escalate if health does not return within 15 minutes of the rollback or if data must be restored.

## Related

- [Operations overview](./README.md)
- [Restore backup runbook](./runbook-restore-backup.md)
- [Production readiness](../production-readiness.md)
- [Admin deploy guide](../../admin/06-deploy.md)

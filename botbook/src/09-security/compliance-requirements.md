# Compliance Requirements Checklist 🟡 BETA

Collect the evidence a compliance review asks for from the running deployment, and mark unverified controls as open rather than asserted.

*Admin guide · compliance evidence runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| A review, audit or procurement questionnaire | Container access, Vault read access | Export the control evidence into `/tmp` | Every row has a command and an observed result | Keep evidence; restore any changed setting |

## When to use

Use this runbook to answer a control question with evidence from the deployment. It does not certify a framework: a control with no observed result stays open.

## Before you start

- Component versions come from `botserver/3rdparty.toml`. Read the manifest; do not retype a version from a previous report.
- Ports, Incus usage, security headers and the deploy workflow come from the repository `AGENTS.md`. Use hostnames and environment variables, never internal IP addresses.
- Credentials are read from Vault paths such as `secret/gbo/drive`, `secret/gbo/tables`, `secret/gbo/cache` and `secret/gbo/directory`; unseal keys and tokens live under `/tmp`.
- A table row is "verified" only when the command in the same row was executed and its output recorded.

## Steps

```bash
# 1. Inventory the running containers and their listeners.
sudo incus list --format csv
sudo incus exec tables -- ss -tlnp | grep 5432
sudo incus exec cache  -- ss -tlnp | grep 6379
sudo incus exec proxy  -- ss -tlnp | grep -E '80|443'

# 2. Take a pre-change snapshot before touching any setting.
sudo incus snapshot create tables pre-audit-$(date +%Y%m%d%H%M%S)

# 3. Prove TLS and the six response headers at the public entry point.
curl -sI https://docs.generalbots.org/ | grep -iE 'strict-transport|content-security|x-frame|x-content|referrer|permissions-policy'

# 4. Show the enforced rate-limit and error-sanitisation contracts in code.
grep -RIn "governor\|log_and_sanitize\|sql_guard" botserver/src botserver/crates --include='*.rs' | head -20

# 5. Show the backup scripts exist before claiming a backup control.
sudo incus exec proxy -- ls -l /opt/gbo/bin/backup-local-host.sh /opt/gbo/bin/backup-remote.sh
```

## Verify

| Control family | Evidence command | Pass condition |
|---|---|---|
| Inventory | `sudo incus list --format csv` | expected containers are up |
| Database listener | `ss -tlnp` in `tables` | PostgreSQL on `5432` |
| Cache listener | `ss -tlnp` in `cache` | Valkey on `6379` |
| Proxy listeners | `ss -tlnp` in `proxy` | HTTP and HTTPS served |
| Security headers | `curl -sI` | all six IMP-09 headers present |
| Rate limiting | `grep` for `governor` | 100 / 10 / 50 req/s defaults in code |
| Error handling | `grep` for `log_and_sanitize` | no raw error strings to clients |
| Backup | `ls` of `/opt/gbo/bin/backup-*` | scripts present and scheduled |
| Snapshot | `sudo incus snapshot list tables` | pre-change snapshot exists |

A framework label (LGPD, GDPR, SOC 2, ISO 27001, HIPAA) is a question about these controls, not a separate switch. If a row has no evidence, record it as open in the review and move on.

## Roll back

🔴 Restore any changed setting from the snapshot or from Vault, then re-run the table. The repository `AGENTS.md` forbids changes to production services without approval, so a read-only pass needs no rollback beyond discarding the exported evidence in `/tmp`.

## Related

- [Security policy](./security-policy.md)
- [SOC 2 compliance](./soc2-compliance.md)
- [Security matrix](./security-matrix.md)
- [Production verification](./production-verification.md)
- [Secrets management](../10-configuration-deployment/secrets-management.md)
- [Restore runbook](../10-configuration-deployment/operations/runbook-restore-backup.md)

# Production Readiness Gate 🟡 IN PROGRESS

Run the readiness gate before a deployment takes traffic, and leave any check without live evidence marked open.

*Admin guide · readiness gate runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Before go-live, after a major change | Source checkout, deployment access | Run gate, collect live evidence, close or open rows | Gate script and manual table both pass | Restore prior config and re-run the gate |

## When to use

Use this runbook as a release gate. It does not certify security or compliance on its own; the security and operations runbooks supply the evidence.

## Before you start

- The gate implementation is `scripts/prod_readiness_gates.py`. Run it from the repository root and record its verdict with the output under `/tmp`.
- Product version comes from the root `Cargo.toml`; component versions and digests come from `botserver/3rdparty.toml`.
- Take a snapshot before any change the gate requires; use hostnames and environment variables, never internal addresses.
- A check that only prints a warning is not a gate. Confirm the check is enforced in CI before relying on it.

## Steps

```bash
# 1. Run the gate and keep the output.
python3 scripts/prod_readiness_gates.py > /tmp/readiness.txt

# 2. Basic live evidence.
curl -s -o /dev/null -w '%{http_code}\n' http://localhost:8080/health
curl -sI http://localhost:8080/health | grep -iE 'strict-transport|content-security|x-frame|x-content|referrer|permissions-policy'

# 3. Deployment and dependency evidence.
python3 scripts/check_supply_chain_gates.py
cargo audit

# 4. Pre-change snapshot for anything the gate asks you to fix.
sudo incus snapshot create <container> pre-go-live-$(date +%Y%m%d%H%M%S)
```

## Workstreams

| Workstream | Evidence source |
|---|---|
| Configuration | [config.csv](./config-csv.md), [environment](./environment-variables.md) |
| Secrets | [secrets management](./secrets-management.md) |
| Security | [security checklist](../09-security/security-checklist.md) |
| Operations | [operations overview](./operations/README.md) |
| Deploy | [deploy runbook](./operations/runbook-deploy-rollback.md) |
| Scale | [SLOs](../11-hardware-scaling/slo.md) |

## Checks

| Check | Command / surface | Pass condition |
|---|---|---|
| Gate script | `/tmp/readiness.txt` | verdict passes |
| Health | `curl` on `/health` | `200` |
| Headers | `curl -sI` | six IMP-09 headers |
| Supply chain | `check_supply_chain_gates.py` | exit `0` |
| Audit | `cargo audit` | no unpatched critical advisory |
| Snapshot | `incus snapshot list` | pre-go-live snapshot exists |

## How to run it

Run the script once, read the output, fix one workstream at a time, and re-run. Do not batch several changes and then assume a single pass proves all of them.

## Verify

Re-run every row above after the last change. A row whose evidence is older than the last change is open.

## Roll back

🔴 Restore the prior configuration from Vault or snapshot and re-run the gate. A failed row is not waived by a later passing row without an explanation in the release record.

## Related

- [Admin deploy guide](../admin/06-deploy.md)
- [Operations runbooks](./operations/README.md)
- [Security checklist](../09-security/security-checklist.md)
- [Production verification](../09-security/production-verification.md)

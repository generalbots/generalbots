# Runbook: rotate Vault secrets and provider tokens

Write the new value to Vault first, restart the process that cached it, then revoke the old credential at the provider.

*Admin guide · secret rotation runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| A key expires or leaks, scheduled rotation | Vault write access, provider admin | Write Vault, restart, revoke old | Health, real completion, drive listing | Put the prior value back and restart |

## When to use

Use this runbook when a service credential must change or when a token may have leaked.

## Before you start

- Only `VAULT_*` variables belong in `.env`; token and unseal key files live in `/tmp`. Never write a new secret into a file in the repository.
- Service secrets live at `secret/gbo/drive`, `secret/gbo/tables`, `secret/gbo/cache`, `secret/gbo/directory`, `secret/gbo/llm`, `secret/gbo/vectordb`, `secret/gbo/alm`, `secret/gbo/email`, `secret/gbo/meet` and `secret/gbo/encryption`.
- Per-bot overrides live under `secret/gbo/<org_id>/<branch_id>/<bot_id>`; resolve the ids with SQL, never from memory.
- The LLM provider is built at boot, so a Vault-only change stays invisible until the caching process restarts.

## Steps

```bash
# 1. Inventory which secrets exist for this deployment.
source <(grep -E '^VAULT_' "${WORKSPACE}/.env")
export VAULT_ADDR="$VAULT_ADDR"
export VAULT_CACERT="${WORKSPACE}/botserver-stack/conf/system/certificates/ca/ca.crt"
export VAULT_TOKEN=$(cat /tmp/vault-token-gb 2>/dev/null || echo "$VAULT_TOKEN")
VAULT_BIN="${WORKSPACE}/botserver-stack/bin/vault/vault"
VAULT_BIN kv list secret/gbo/

# 2. Resolve per-bot ids from the database before writing an override.
psql -h localhost -U postgres -d botserver -c \
  "SELECT id, name, org_id, branch_id FROM bots WHERE name = '<bot>';"

# 3. Write the NEW value to Vault FIRST. Never print it.
#    VAULT_BIN kv put secret/gbo/drive accesskey=<new> secret=<new>

# 4. Restart the process that cached the secret.
sudo incus exec <container> -- systemctl restart botserver
curl -s -o /dev/null -w '%{http_code}\n' http://localhost:8080/health

# 5. Only after step 4 succeeds, revoke the old credential at the provider.
```

## Verify

| Check | Command / surface | Pass condition |
|---|---|---|
| Vault | `vault kv get` | new value stored, nothing in the repo |
| Health | `/health` | `200` |
| Completion | one chat turn | succeeds with the new key |
| Drive | one `oc ls` | new key works |
| Failures | `llm_metrics` failure count | stops growing |
| Logs | `botserver.log` | no secret value printed |

## Roll back

🔴 Put the prior Vault value back and restart the caching process again. Revoke a newly issued credential only after the old one is confirmed working. A leaked token is reported through [incident response](../../09-security/incident-response.md).

## Related

- [Secrets management](../secrets-management.md)
- [Environment variables](../environment-variables.md)
- [LLM configuration](../llm-config.md)
- [Drive integration](../drive.md)
- [Admin operate guide](../../admin/05-operate.md)

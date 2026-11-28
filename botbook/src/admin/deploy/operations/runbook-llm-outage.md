# Runbook: LLM provider outage

Identify whether the provider or the local model server is failing, contain the blast radius, and restore completions.

*Admin guide · provider outage runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Completions fail or first-token latency rises | Vault read access, test session | Read metrics, probe provider, switch or disable | Failed calls stop, latency back inside budget | Restore the previous provider value |

## When to use

Use this runbook when `llm_metrics` shows failures or first-token latency above the accepted budget.

## Before you start

- `llm_metrics` records one row per turn with `ttft_ms` and a success flag. The provider is built at boot from Vault, so a change needs a restart of the caching process.
- Per-bot settings live under `secret/gbo/<org_id>/<branch_id>/<bot_id>`; resolve ids with SQL before writing.
- [Model routing](../../../dev/ai-os/model-routing.md) describes the routing behaviour; a fallback is only real if a consumer uses it.

## Steps

```bash
# 1. Are these errors or latency, and for which provider?
psql -h localhost -U postgres -d botserver -c \
  "SELECT model, success, COUNT(*) AS n,
          percentile_cont(0.95) WITHIN GROUP (ORDER BY ttft_ms) AS p95
     FROM llm_metrics
    WHERE timestamp > NOW() - INTERVAL '1 hour'
    GROUP BY model, success ORDER BY n DESC;"

# 2. Is the provider reachable at all? Use the configured host, not a
#    hardcoded address from an old page.
curl -s -o /dev/null -w '%{http_code}\n' "${LLM_URL}"

# 3. For self-hosted deployments, is the local model server up?
sudo incus exec <container> -- pgrep -a llama-server

# 4. Contain: switch the affected bot to a working provider in Vault, then
#    restart the caching process. If none works, disable that bot only
#    (see runbook-disable-tenant.md).
sudo incus exec <container> -- systemctl restart botserver
curl -s -o /dev/null -w '%{http_code}\n' http://localhost:8080/health
```

## Verify

| Check | Command / surface | Pass condition |
|---|---|---|
| Failures | `llm_metrics` query | failed calls stop accumulating |
| Latency | p95 of `ttft_ms` | back inside the recorded budget |
| Completion | one test turn | streams a response |
| Scope | other bots | unaffected by the switch |
| Secrets | Vault and logs | no key value printed |

## Roll back

🔴 Put the previous Vault provider values back, restart the caching process and re-run the table. Do not leave a fallback enabled merely because it succeeded once; record the provider incident with its evidence.

## Escalation

Owner: platform on-call with the provider contact. Escalate to the incident commander when multiple providers fail at once.

## Related

- [Disable tenant runbook](./runbook-disable-tenant.md)
- [LLM configuration](../llm-config.md)
- [Model routing](../../../dev/ai-os/model-routing.md)
- [Rotate secrets runbook](./runbook-rotate-secrets.md)

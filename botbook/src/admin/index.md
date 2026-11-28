# Admin

Install, configure, secure and operate General Bots. This is the operator's
guide. Every page below is a runbook: it says when to use it, what to have
ready, the commands to run, how to verify the result and how to roll back.

**Flow:** `Install → Configure → Channels → Security → Operate → Deploy → Scale`

Every loop ends in **Verify** and **Roll back**.

![The admin operating loop](../assets/guides/admin-map.svg)

## Runbooks

| Runbook | Use when | Status |
|---|---|---|
| [Install](./01-install.md) | Bringing up a host or a local stack | 🟢 Supported |
| [Configure](./02-configure.md) | Changing environment, config.csv or LLM settings | 🟢 Supported |
| [Channels](./03-channels.md) | Connecting a chat channel or an integration provider | 🟢 Supported |
| [Security](./04-security.md) | Bootstrapping access, RBAC and response policy | 🟢 Supported |
| [Operate](./05-operate.md) | Daily health, logs, backup and updates | 🟢 Supported |
| [Deploy](./06-deploy.md) | Shipping a code change through CI/CD | 🟢 Supported |
| [Scale](./07-scale.md) | Adding capacity, limits or sharding | 🟡 When needed |

## Verify and roll back

No runbook is complete until both columns pass.

| Check | Command | Pass condition |
|---|---|---|
| API health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` | `200` |
| Containers | `sudo incus list --format csv` | expected services are up |
| Logs | `grep -E "ERROR|WARN" botserver.log \| tail -20` | no new errors |
| Snapshot | `sudo incus snapshot list <container>` | a pre-change snapshot exists |

Status chips used in this guide: 🟢 supported · 🟡 when needed · ⚠️ prepare first
· ✅ verified · 🔴 roll back. They are labels, not colours introduced by this
guide; the artwork uses the `--id-*` identity tokens and local font stacks from
`DESIGN-SYSTEM.md`.

## Where the facts come from

Product version is **7.1.2** (`Cargo.toml`). Component versions come from
`botserver/3rdparty.toml`; ports, Incus usage and the deploy workflow come from
the repository `AGENTS.md`; integration providers come from
`botserver/src/apps/integration_catalog/` and
`botserver/crates/botintegrations/src/providers/`.

Deeper references: [Channels](../06-channels/channels.md),
[connector catalog](../06-channels/connectors/index.md),
[Security](../09-security/security-features.md),
[Configuration and deployment](../10-configuration-deployment/production-readiness.md),
[runbooks](../10-configuration-deployment/operations/runbook-deploy-rollback.md)
and [hardware and scaling](../11-hardware-scaling/hardware.md).

## Need more?

![The four BotBook guides](../assets/guides/guide-map.svg)

- [GB Lite](../lite/index.md) — the small edition for a single computer.
- [Desktop](../desktop/index.md) — every app in the suite.
- [Developer](../dev/index.md) — build tools, call the API, read the reference.

## Related

- [Install](./01-install.md)
- [Operate](./05-operate.md)

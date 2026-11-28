# Scale

*Admin guide · Scale runbook*

🟡 When needed · ⚠️ check disk first · snapshot before limits

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Capacity, limits, sharding | Disk headroom, baseline health | Measure, limit, snapshot | Health 200, limits shown, disk free | Re-apply old limits or copy snapshot |

## When to use

You are adding capacity to an Incus service, changing CPU or memory limits, or
deciding whether the system needs sharding or a larger host. This is not a
routine operation: do it when measurements justify it.

## Before you start

- Check `df -h /` and `incus list` first. Each Vibe project raises its own
  `images:ubuntu/24.04` instance; repeated "New Project" runs stack up VMs and
  can fill the host. Reuse an existing project where possible and clean up with
  `incus delete --force <container>` when a clean VM is not required.
- Record the current limits so they can be restored verbatim.
- Read the [SLOs](../11-hardware-scaling/slo.md) and the
  [hardware guide](../11-hardware-scaling/hardware.md) before buying capacity.
- Use the `incus` CLI only; the legacy container runtime is not supported.

## Steps

```bash
## 1. Measure before changing anything
df -h /
sudo incus list --format csv
curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health
```

```bash
## 2. Snapshot, then apply limits (repository AGENTS.md)
sudo incus snapshot create <container> pre-upgrade-$(date +%Y%m%d)
sudo incus config set <container> limits.cpu 2
sudo incus config set <container> limits.memory 4GiB
sudo incus config device set <container> root size 20GiB
```

Choose the numbers for your host; the values above are the documented examples,
not a recommended size. For data growth, follow
[database optimization](../11-hardware-scaling/database-optimization.md) and
[sharding architecture](../11-hardware-scaling/sharding.md). For local models,
see [local LLM](../11-hardware-scaling/local-llm.md) and
[desktop hardware](../11-hardware-scaling/desktop-hardware.md).

## Verify

| Check | Command | Pass condition |
|---|---|---|
| Config | `sudo incus info <container>` | limits show the values you set |
| Disk | `df -h /` | headroom remains |
| Health | `curl -s -o /dev/null -w '%{http_code}' http://localhost:8080/health` | `200` |
| Ports | `sudo incus exec <container> -- ss -tlnp` | service ports still listening |
| Snapshot | `sudo incus snapshot list <container>` | pre-change snapshot present |

If health drops or disk fills, stop and revert before doing anything else.

## Roll back

🔴 Re-apply the previous values with the same `incus config set` commands, or
copy the pre-change snapshot into a new instance and swap names:

```bash
sudo incus config set <container> limits.cpu <previous-value>
sudo incus config set <container> limits.memory <previous-value>
sudo incus copy <container>/<snapshot> <container>-restored
sudo incus start <container>-restored
```

Re-run the verification table after the swap.

See also [buying guide](../11-hardware-scaling/buying-guide.md),
[supported platforms](../11-hardware-scaling/hardware.md),
[SLOs](../11-hardware-scaling/slo.md),
[scaling and load balancing](../02-architecture-packages/scaling.md),
[disk and queue runbook](../10-configuration-deployment/operations/runbook-disk-and-queue.md)
and [Operate](./05-operate.md).

## Related

- [Operate](./05-operate.md)
- [Admin index](./index.md)

# Supported Platforms 🟡 BETA

Confirm the host meets the installer's requirements before provisioning, and use the support bundle's graphics facts instead of guessing.

*Admin guide · platform verification runbook*

| When to use | Before you start | Steps | Verify | Roll back |
|---|---|---|---|---|
| Choosing a host, after an install failure | Target machine and installer cache | Check architecture, OS and resources | Preconditions pass, health returns | Remove the install and restore the prior image |

## When to use

Use this runbook when provisioning a new host or when an installer refuses a machine.

## Before you start

- The installer resolves every third-party component from `botserver/3rdparty.toml` and verifies its SHA-256 from the local cache. Read that manifest for the current component set.
- Everything runs on Incus using the `incus` CLI with `images:ubuntu/24.04`; `lxc` and `lxd` are not supported as the container layer.
- Use hostnames and environment variables; never record an internal address in documentation.

## Steps

```bash
# 1. Check the host's architecture, memory and disk.
uname -m
free -h
df -h /

# 2. Confirm Incus is available and the offline cache is populated.
command -v incus
ls botserver-installers/

# 3. Confirm the pinned component set before provisioning.
grep -E '^\[components\.' botserver/3rdparty.toml

# 4. Provision with the offline self-test first, then the real action, then
#    check health. One action per step; print its state and stop.

# 5. Confirm the expected containers are up.
sudo incus list --format csv
```

## Server platforms

A 64-bit Linux host able to run the pinned Incus containers is the supported server target. The installer provisions PostgreSQL, Valkey, Vault, OtterIO, Qdrant, Caddy, Zitadel and the other pinned components into containers.

## Single-board computers

A board is supported when its architecture matches a pinned component asset and its OS image can host the container runtime. See the [buying guide](./buying-guide.md) for selection.

## What the installer needs

- A populated offline installer cache with matching SHA-256 digests.
- Sufficient memory and disk for the pinned components and their data.
- An Incus-capable host with the documented base image.

## Host requirements

Check CPU architecture, memory, free disk and network reachability to the services the bot uses. A listening port alone is not readiness.

## Graphics support in the support bundle (#2481)

### Reading a `software` result

The support bundle records a `software` result for graphics capabilities. Read it as an observation from that host at that time, not as a guarantee for another machine.

### Image manifest gate

The pinned image manifest gates which component assets may be used. A missing digest refuses provisioning rather than falling back to an unpinned download.

### What still needs hardware

Local model inference depends on the machine's memory and, where used, GPU support. Verify by loading the pinned model on the target host; see [local LLM](./local-llm.md).

## Verify

| Check | Command | Pass condition |
|---|---|---|
| Architecture | `uname -m` | pinned asset available |
| Resources | `free -h`, `df -h /` | sufficient for the component set |
| Incus | `command -v incus` | available |
| Cache | `ls botserver-installers/` | archives present with matching digests |
| Containers | `sudo incus list --format csv` | expected services up |
| Health | documented health endpoint | `200` |

## Roll back

🔴 Remove the new containers only after a snapshot or backup of any data they hold, and restore the prior host image if provisioning changed system configuration. Re-run the table to confirm the previous state.

## See Also

- [Installation](../../desktop/getting-started/installation.md)
- [Desktop hardware](./desktop-hardware.md)
- [Local LLM](./local-llm.md)

## Related

- [Chapter overview](./README.md)
- [Admin install guide](../01-install.md)
- [Database optimization](./database-optimization.md)

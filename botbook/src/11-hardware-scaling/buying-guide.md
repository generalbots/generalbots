# Beginner's Guide: Buying Your First SBC 🟡 BETA

Choose a single-board computer by the workload it must run, then verify the chosen board against the installer's actual requirements.

## What is an SBC?

A single-board computer is a complete computer on one board. It is suitable for a small, always-on General Bots edge node when the workload fits its CPU, memory and storage — and when the installer supports its architecture.

## Which SBC Should I Buy?

### Decision Flowchart

| Question | If yes | If no |
|---|---|---|
| Will a local model run on the board? | Size by the model's memory requirement in [local LLM](./local-llm.md) | A small board is enough for an API client |
| Does the host need a desktop display? | See [desktop hardware](./desktop-hardware.md) | A headless board is sufficient |
| Is an Incus-capable 64-bit Linux host available? | Follow [supported platforms](./hardware.md) | Use a small external host instead |

### Recommended Starter Kits

Do not buy from a price list in a document. Check the current board revision, the available memory, the storage interface and whether a 64-bit OS image with Incus is supported. Prices and kit contents change; the board's own documentation is the authority.

## What Else Do I Need?

### Essential Accessories

A reliable power supply, a storage device rated for continuous writes, cooling adequate for sustained load and a network connection that reaches the services the bot uses.

### For Display Projects

A supported display and the matching drivers; see [BotDevice](./mobile.md) for device-side display work.

### For Home Automation

Stable power and a network segment that does not put the bot on the same failure domain as the devices it controls.

## First-Time Setup Guide

### Step 1: Flash the OS

Use a current 64-bit Linux image from the board vendor. Confirm the image matches the board revision.

### Step 2: First Boot

Complete the vendor's first-boot setup, then verify the machine's architecture and free memory.

```bash
uname -m
free -h
df -h /
```

### Step 3: Connect via SSH

Connect with a key, not a password, and keep the client configuration local. Do not record an internal address in documentation.

### Step 4: Install General Bots

Follow [supported platforms](./hardware.md) and the install runbook there. The installer resolves components from `botserver/3rdparty.toml`; an offline install requires the cache to be populated in advance.

### Step 5: Access the Interface

Reach the suite on its documented endpoint and confirm health before declaring success. A listening port is not readiness.

## Common Beginner Mistakes

| Mistake | Consequence |
|---|---|
| Under-sized power supply | intermittent boot failures under load |
| Slow storage | monitor rewrites and database writes stall |
| No cooling | sustained throttling during model work |
| 32-bit OS image | installer components are unavailable |

## Getting Help

Use the repository's issue tracker with the board model, OS image, `uname -m` output and the failing command. Do not paste a token or an internal address into an issue.

## Next Steps

Read [local LLM](./local-llm.md) for model memory requirements, [hardware](./hardware.md) for supported platforms, and [SLOs](./slo.md) for what "fast enough" means in this project.

## Verify

| Check | Command | Pass condition |
|---|---|---|
| Architecture | `uname -m` | supported by the installer |
| Memory | `free -h` | fits the intended workload |
| Disk | `df -h /` | headroom for logs and data |
| Health | documented health endpoint | `200` |

## Roll back

🔴 A purchase decision has no rollback step; an installation can be undone by restoring the board's prior image from a backup taken before the install.

## Related

- [Embedded template](../02-architecture-packages/template-embedded.md)
- [GPIO keywords](../04-basic-scripting/keywords-gpio.md)
- [Chapter overview](./README.md)
- [Local LLM](./local-llm.md)

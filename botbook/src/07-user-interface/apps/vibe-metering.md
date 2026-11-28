# Compute Metering (Vibe) 🟡 PREVIEW

<img src="../../assets/suite/vibe-metering-screen.svg" alt="Vibe compute metering screen">

<img src="../../assets/guides/desktop-map.svg" alt="Where the compute metering view appears in the desktop">

## What it is

Compute Metering is the Vibe toolwindow for the operational question of how much machine time a project consumes and what it is allowed to consume.

## Open it

Open **Vibe** from **Start** (with **Preview mode** on) and use the **Metering** view on Vibe's toolbar. There is no `vibe-metering` tile in **Start**.

## Do this

| Task | Where to look |
|---|---|
| Open the Vibe workspace | [Vibe](./vibe.md) |
| Read run and model telemetry | [Vibe Metrics](./vibe-metrics.md) — **Refresh** |
| Check the deployment footprint | [Vibe Deploy](./vibe-deploy.md) |
| Plan capacity | [Hardware and Scaling](../../11-hardware-scaling/README.md) |
| Suite overview | [Suite apps](./README.md) |

1. Open [Vibe](./vibe.md) and select the **Metering** tool window.
2. Use [Vibe Metrics](./vibe-metrics.md) for the telemetry view and [Vibe Deploy](./vibe-deploy.md) for the deployment footprint.
3. Use [Hardware and Scaling](../../11-hardware-scaling/README.md) for capacity planning.

## Limits

- The registry has no `vibe-metering` entry; this is one of the Vibe sub-surfaces named in `botui/ui/suite/vibe/vibe-windows.js`, so it has no launcher visibility or status of its own.
- No labelled control for this view appears in `botui/ui/suite/vibe/`, so no button is attributed to it here.

## Related

- [Vibe](./vibe.md)
- [Vibe Metrics](./vibe-metrics.md)
- [Hardware and Scaling](../../11-hardware-scaling/README.md)
- [Suite apps](./README.md)

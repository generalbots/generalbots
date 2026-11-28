# Vibe Deploy 🟡 PREVIEW

<img src="../../assets/suite/vibe-deploy-screen.svg" alt="Vibe deploy view screen">

<img src="../../assets/guides/desktop-map.svg" alt="Where the Vibe deploy view appears in the desktop">

## What it is

Vibe Deploy is the deployment view inside the [Vibe](./vibe.md) workspace; it is a toolwindow, not a standalone app.

## Open it

Open **Vibe** from **Start** (with **Preview mode** on) and use the **Deploy** view on Vibe's toolbar. There is no `vibe-deploy` tile in **Start**.

## Do this

| Task | Label you will see |
|---|---|
| Open the view | **Loading Deploy…** |
| Check project data | [Vibe Database](./vibe-db.md) — **Loading Database Schema…** |
| Check access | [Vibe Members](./vibe-members.md) — **Project Members** |
| Check capacity | [Compute Metering](./vibe-metering.md) |
| Understand CI | [CI/CD](../../12-ecosystem-reference/ci-cd.md) |

1. Open [Vibe](./vibe.md) and select the **Deploy** tool window.
2. Wait for **Loading Deploy…** to clear.
3. Use [Vibe Members](./vibe-members.md) and [Compute Metering](./vibe-metering.md) to check access and capacity for the project.

## Limits

- The registry has no `vibe-deploy` entry; this is one of the Vibe sub-surfaces named in `botui/ui/suite/vibe/vibe-windows.js`, so it has no launcher visibility or status of its own.
- Publication/rollback behavior belongs to the [CI/CD](../../12-ecosystem-reference/ci-cd.md) reference, not to this view.

## Related

- [Vibe](./vibe.md)
- [Vibe Database](./vibe-db.md)
- [Vibe Members](./vibe-members.md)
- [Compute Metering](./vibe-metering.md)
- [CI/CD](../../12-ecosystem-reference/ci-cd.md)
- [Suite apps](./README.md)

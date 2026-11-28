# Vibe Database 🟡 PREVIEW

<img src="../../../assets/suite/vibe-db-screen.svg" alt="Vibe database view screen">

<img src="../../../assets/guides/desktop-map.svg" alt="Where the Vibe database view appears in the desktop">

## What it is

Vibe Database is the database-schema view inside the [Vibe](./vibe.md) workspace; it is a toolwindow, not a standalone app.

## Open it

Open **Vibe** from **Start** (with **Preview mode** on) and use the **Database** view on Vibe's toolbar. There is no `vibe-db` tile in **Start**.

## Do this

| Task | Label you will see |
|---|---|
| Open the view | **Loading Database Schema…** |
| Inspect a project | [Database](./database.md) — the standalone database explorer |
| Follow a deployment | [Vibe Deploy](./vibe-deploy.md) |

1. Open [Vibe](./vibe.md) and select the **Database** tool window.
2. Wait for **Loading Database Schema…** to clear before reading the schema.
3. Use the standalone [Database](./database.md) app when you need the SQL console and CSV import.

## Limits

- The registry has no `vibe-db` entry; this is one of the Vibe sub-surfaces named in `botui/ui/suite/vibe/vibe-windows.js`, so it has no launcher visibility or status of its own.
- The shipped view's own label is the loading state **Loading Database Schema…**; no further button is declared in its markup.

## Related

- [Vibe](./vibe.md)
- [Database](./database.md)
- [Vibe Deploy](./vibe-deploy.md)
- [Suite apps](./README.md)

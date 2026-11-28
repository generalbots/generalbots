# Recycle Bin 🟡 PREVIEW

<img src="../../assets/suite/recycle-screen.svg" alt="Recycle Bin screen">

<img src="../../assets/guides/desktop-map.svg" alt="Where Recycle Bin appears in the General Bots desktop">

## What it is

Recycle Bin restores or permanently deletes trashed files from Drive (registry description for `recycle`).

## Open it

The registry lists `recycle` as preview-only. Turn on **Preview mode**, click **Start**, type **Recycle Bin** and select its tile; see [Find an app](../../desktop/01-find-an-app.md).

## Do this

| Task | Label you will see |
|---|---|
| Refresh the list | **↻ Refresh** |
| Empty the bin | **🗑 Empty Trash** |
| Check status | **Loading...** |

1. Open **Recycle Bin** and wait for the trashed files to load.
2. Use **↻ Refresh** to re-read the list.
3. Use **🗑 Empty Trash** only when every file in the bin can be removed.

## Limits

- Preview-only: the registry assigns `recycle` to `LauncherVisibility::Preview`.
- The two actions present in the shipped UI are **↻ Refresh** and **🗑 Empty Trash**; restore is described by the registry, not by a labelled button in the markup.

## Related

- [Drive](./drive.md) — where files are trashed and restored
- [Backup and recovery](../../12-ecosystem-reference/backup-recovery.md)
- [Suite apps](./README.md)

# Recycle Bin 🟡 PREVIEW

> **Preview application.** Usable today, not yet part of the supported surface.


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/recycle-screen.svg" alt="Recycle Interface Screen" width="960" height="600"></div></figure>

Recycle Bin holds deleted files so a mistake can be undone. Deleting in [Explorer](./drive.md) moves items here rather than destroying them.

## What it does

| Capability | Detail |
|---|---|
| **List deleted items** | Everything removed from Drive, in one place |
| **Preview the destination** | Each row names the folder it returns to; a warning marks items whose current location is occupied |
| **Restore** | Put a file back where it came from, after confirming the destination |
| **Empty the bin** | Permanently remove everything after a confirmation and a five-second cancel window |

## Restore a file

Check **Returns to** below the file name. **Replaces existing** means the destination is occupied. Select **Restore** to check the destination again. If the current version should stay in place, cancel the confirmation. When Drive cannot verify the destination, refresh and retry. A failed listing shows an error and disables **Empty Trash**.

### Try it in a fresh sample workspace

The primary sample account starts with two deleted text files. Open the confirmation for `2026-02.txt` and cancel to keep the current version. Restore `2026-01.txt`, refresh the bin, then open the restored file in Drive. If the only remaining item is the sample `2026-02.txt`, try cancelling **Empty Trash** during the countdown. Emptying the bin later removes the deleted version. The current file in Drive stays in place. Restarting the sample workspace preserves these choices.

## Before you empty it

Nothing is destroyed while the five-second countdown runs: **Cancel** leaves every item in the bin. Once the countdown ends, deletion is **irreversible** and is not covered by the restore path — recovery then depends on your own backups. The empty operation stops between items, so the same button also cancels a run in progress; items that could not be deleted stay in the bin and can be retried. Confirm that backups are running before using it in production, and prefer restoring an individual file over emptying the whole bin.

## Opening it

Recycle Bin is a **preview** application. Turn on the **Preview** switch in the left sidebar, then open **Recycle Bin** from the app menu.

## See Also

- [Explorer](./drive.md) - Where files are deleted from
- [Backup and Recovery](../../12-ecosystem-reference/backup-recovery.md) - What protects you past this point
- [Apps overview](./) - Stability classification for the whole suite

# Drive — File Management

## What it is

Drive is the file explorer: Bots, My Files, Shared and Public, with upload, folders and a shared-items intake page.

![Desktop app categories](../../../assets/guides/desktop-map.svg)

<img src="../../../assets/suite/drive-screen.svg" alt="Drive file explorer screen">

<img src="../../../assets/suite/drive-flow.svg" alt="Drive file flow">

## Open it

| Task | Where | Label you will see |
|---|---|---|
| Open the app | Desktop launcher | **Drive** |
| Switch areas | Sidebar | **Bots**, **My Files**, **Shared**, **Public**, **Recent**, **Starred**, **Trash** |

1. Click **Start**, then **Drive**.
2. Pick an area in the sidebar.

## Do this

| Task | Control | Label you will see |
|---|---|---|
| Add files | Header action | **Upload**, **Upload folder**, **Take photo** |
| Add a folder | Header action | **New Folder** |
| Drop files in | File list | **Drop files or folders here to upload** |
| Save shared items | Intake page | **Save shared files to Drive**, **Shared items**, **Save to Drive**, **Open Drive** |
| Browse without a folder | Sidebar | **My Drive**, **Home**, **Recent**, **Starred** |
| Share a folder | Folder context menu | **Share folder**, **Recipient email**, **Can view**, **Can edit**, **Share** |

## Sharing

- **Share folder** records a grant for the recipient's email at one of two levels: **Can view** or **Can edit**. The recipient finds the item under **Shared** with a permission badge.
- A **Can edit** grant is required for a recipient to rename, move, trash or permanently delete a shared item on the owner's behalf; a **Can view** grant is refused.
- Re-sharing the same folder to the same person updates the existing grant instead of creating a second one (a later **Can edit** replaces an earlier **Can view**).

## Limits

- The intake page saves shared items to Drive; it does not publish them back to the sender.
- The sidebar areas above are the ones shipped; there is no separate label manager on this surface.
- An unavailable service shows **Service unavailable**; an empty folder shows a loading state, not a file list.

## Related

- [Suite manual](../suite-manual.md)
- [Admin user views](../admin-user-views.md)
- [Chat](./chat.md)
- [Player](./player.md)
- [Storage API](../../../dev/api/storage-api.md)
- [rclone](https://rclone.org/)

# Photos 🟢 GA


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/photos-screen.svg" alt="Photos Interface Screen" width="960" height="600"></div></figure>

Photos is a gallery over the images already in your [Drive](./drive.md), with a lightbox for viewing and a simple editor for small corrections.

## What it does

| Capability | Detail |
|---|---|
| **Gallery** | Thumbnails of the images in your Drive, with a lightbox for full-size viewing |
| **Email sharing** | From the open photo, create a revocable Drive link and compose an email in Mail |
| **Select & albums** | Turn on **Select** to pick photos across loaded pages, **Review selection**, then **Save as album**; reopen, rename or remove a member without changing the files in Drive |
| **Wallpaper** | Preview a personal photo with fit/fill and position, set it as the desktop background, or undo to the previous background; the image in Drive is never modified |
| **Open from Drive** | Works on images that live in Drive paths you already have |
| **Edit** | A lightweight editor for crops and adjustments |
| **Save** | Save changes in place, or **save a copy** to a Drive path you choose |
| **Revert** | Discard edits and return to the stored image |

Photos is deliberately not a file manager — it reads the Drive rather than replacing it. Anything structural (moving, sharing, deleting files) belongs in [Explorer](./drive.md).

## Opening it

Photos is a **supported** application. Open **Photos** from the app menu.

## Limits

- Formats are limited to what the browser can decode; unsupported images report a decode error rather than being converted.
- An album is membership only: it keeps the Drive paths of the selected photos, so it never copies, moves or deletes the originals. A member is marked missing only after a successful gallery listing confirms its path is absent; loading and failed listings do not imply missing files.
- Albums are saved only in this browser profile under your account. They do not sync across devices; sign in with the same account in this profile to reopen them.
- If another tab removes an album while its card is open here, renaming that stale card reports that the album is unavailable and does not claim a save.
- The editor is for quick corrections, not composite work. For layered editing, use [Canvas](./canvas.md).

## See Also

- [Explorer](./drive.md) - Where the files live
- [Canvas](./canvas.md) - Creative surface
- [Apps overview](./) - Stability classification for the whole suite

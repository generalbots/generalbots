# Sticky Notes

<img src="../../../assets/suite/notes-screen.svg" alt="Sticky Notes screen">

<img src="../../../assets/guides/desktop-map.svg" alt="Where Sticky Notes appears in the General Bots desktop">

## What it is

Sticky Notes keeps colorful notes that persist on the desktop (registry description for `notes`).

## Open it

The registry lists `notes` as always visible. Click **Start**, type **Sticky Notes** and select its tile. [Find an app](../../find-an-app.md) covers the general case.

## Do this

| Task | Label you will see |
|---|---|
| Open the board | **Notes board** |
| Add a note | **+ New Note** |
| Share a note | **Share note** (share dialog) |
| Remove a note | **Delete this note?** (confirmation) |

1. Open the **Notes board**.
2. Choose **+ New Note** and write the note.
3. To share it, open **Share note**, enter a colleague's email and pick **Can view**, **Can comment** or **Can edit**.
4. To remove a note, answer the **Delete this note?** confirmation.

## Collaboration

- Notes are stored by the server and listed for the owner and for every colleague holding a grant.
- A **Can edit** grant can change the note; **Can view** and **Can comment** open it read-only; only the owner deletes it.
- The browser keeps a local copy as an offline cache; while the API is unreachable the board stays editable locally and syncs when it reconnects.

## Limits

- The empty state reads **No notes yet**.
- Sharing needs the note to have been saved once, so it has an id the grant can reference.

## Related

- [Paper](./paper.md) — rich notes and documents with AI writing assistance
- [Workspace](./workspace.md) — collaborative pages and search
- [Suite apps](index.md)

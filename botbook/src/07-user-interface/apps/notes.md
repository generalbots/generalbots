# Sticky Notes 🟢 GA


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/notes-screen.svg" alt="Notes Interface Screen" width="960" height="600"></div></figure>

Sticky Notes puts short notes on your desktop where you will actually see them, instead of inside a document you have to remember to open.

## What it does

| Capability | Detail |
|---|---|
| **Quick capture** | Write a note and it stays on the desktop. **New Note** reports progress in the toolbar, places the card in the first free slot, clear of the cards already on the board, puts the cursor in its editor and announces the new count |
| **Colour coding** | Notes are visually distinct, so categories can be told apart at a glance |
| **Arrange** | Drag a note to place it; it snaps to a 20 px grid, the board edges and the edges or centre of another note, with a guide while it is aligned. **Arrange** lays every editable note out on a tidy grid, and Alt+Arrow nudges the focused note (Alt+Shift+Arrow by 1 px) |
| **Board and list** | **List view** drops the free positions and shows the notes in reading order; **Hide board** hides the surface without deleting anything and leaves a **Show board** control. The view mode and hidden flag (and the selected group filter) are account view preferences persisted on the server, with the browser copy as an offline cache |
| **Undo** | The last moves, edits and deletions stay in a short undo stack. Use **Undo** on the toolbar or Ctrl/Cmd+Z outside a text field to restore the previous position, text or note |
| **Delete** | Remove a note when it is done; an accidental deletion can be undone. Only the note owner can delete a shared note |
| **Sharing and permissions** | An owner can open the sharing dialog for a note. Notes are shared through note permissions: owners and editors can change note content and personal state, while viewers and commenters can read the note but the server refuses edits and only the owner can delete |
| **Accessible names** | The Share and Delete actions name the note they act on — its first words, or its time while the note is still empty — and the share dialog uses the same title, refreshed as you type |
| **Persistence** | Note text, colour and position live in PostgreSQL and survive reloads; the browser copy is only an offline cache. A note added before the board finished loading stays queued and is posted once the first sync lands instead of being dropped |
| **Groups** | Personal project groups filter the board through the toolbar **Group** selector (All, Ungrouped and each named group with a note count). The **Groups** panel creates and renames groups, and dissolves them after confirmation; dissolving returns their notes to Ungrouped. Each card has a labelled **Move note to group** selector. Filtering only hides cards and never moves them. Group names are 1–40 characters and unique per account ignoring case; state is per-account and stored on the server, with a **Retry** control when a server save fails |
| **Pins** | Pin or unpin a card from its footer; pinned cards sort first in both board and list view. Pin state is personal to the account and persisted on the server for editable notes, with the browser list as an offline cache |
| **Personal reminders** | **Remind me** opens an inline date/time editor on the card and stores the due time, zone and state on the account (PostgreSQL through the reminder API), with localStorage as the offline cache; reminders follow the account across browsers. When a note becomes due it is listed once in the reminders banner above the board and marked on its card: **Recover** brings that card forward and marks the reminder done, **Snooze 10 minutes** reschedules it, and **Clear reminder** in the banner or **Dismiss reminder** in the card editor removes the occurrence without changing the note. Reminders reconcile on load, focus and return to the tab; they are personal to the note key, do not create a task or a Chat request, and do not send desktop notifications |
| **Sync and conflicts** | Text edits are saved with the note's expected version or timestamp. A conflicting edit keeps the draft and shows **This note changed in another window. Your draft was kept.** with **Use server version** and **Retry my change**; a conflicting move reloads the server state and announces **This note changed in another window. Server state was reloaded.** Failed edits remain in the save-status strip with a **Retry** action, and the toolbar status names the failure: sign in again, no permission, note missing, conflict, or offline with the change kept for retry |
| **Legacy browser data** | On the first authenticated load, notes, groups, reminders, pins and view preferences left in browser storage are merged once per browser id through `POST /api/notes/import`. Local keys are cleared only after the server acknowledges the import; a failed import announces the failure and keeps every local copy for a later retry. Repeating the import for the same browser returns `already_migrated` and does not duplicate notes or groups |

## Limits

- `GET /api/notes` returns the caller's own and shared notes, capped at 200 rows, together with the caller's groups and view preferences.
- Group names must be 1–40 characters and cannot repeat (case-insensitively) for the same account. Legacy/client idempotency keys are limited to 128 characters from letters, digits and `-_.:`. Reminder zones must be IANA-style names up to 64 characters; the snooze action accepts 1–525,600 minutes, while the card and banner offer 10 minutes.
- Reminders, groups, pins and view preferences belong to the signed-in account, not to the shared note content; another user viewing the same shared note does not inherit them. When server sync fails, the app falls back to the browser cache.

## When to use it

- Reminders during a session — a phone number, an account reference, a follow-up
- Anything short enough that opening [Paper](./paper.md) would be friction
- Temporary scratch context while working in another app

For anything you will need next week, use a real document: sticky notes are a working surface, not an archive.

## Opening it

Sticky Notes is a **supported** application. Open **Sticky Notes** from the app menu.

## See Also

- [Paper](./paper.md) - Documents and richer notes
- [Workspace](./workspace.md) - Collaborative pages
- [Apps overview](./) - Stability classification for the whole suite

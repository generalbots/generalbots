# Notepad 🟢 GA

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/notepad-screen.svg" alt="Notepad Interface Screen" width="960" height="600"></div></figure>

Notepad is a plain-text scratchpad with named notes. It is deliberately
smaller than [Paper](./paper.md): one textarea, one note at a time, saved in the
browser as you type.

## What it does

| Capability | Detail |
|---|---|
| **Named notes** | A picker lists every note in this browser; switching loads that note |
| **New note** | Prompts for a name and starts an empty note |
| **Delete note** | Confirms, then removes the selected note |
| **Autosave** | Saves on every input; the footer says *Editing…* and then *Saved* |
| **Plain text** | No rich formatting, tables or attachments; the textarea is the document |
| **Find and replace** | Inline strip with match count, previous/next, replace one, and a review list before replacing every match; one-step undo |
| **Rewrite selection** | Hands only the reviewed selection to Chat with an editable question; the reply is a draft, never an automatic edit |

Notes are kept in browser local storage under `gb-notepad-index:<user>`, with
`gb-notepad-last:<user>` remembering the note that was open and
`gb-notepad-caret:<user>` remembering its selection. When storage is full the
footer says **Not saved — storage full** and keeps the draft in memory for
Retry. Nothing leaves the browser.

## When to use it

- A short draft that does not need formatting or collaboration
- Holding a snippet while you move between suite apps
- A temporary paste buffer that should survive a reload

If the text needs headings, images, sharing or a history of changes, use
[Paper](./paper.md) or [Docs](./docs.md) instead.

## Opening it

Notepad is part of the default product profile. Open **Notepad** from the app
menu or the Start menu.

## Limits

- Storage is per signed-in user on this browser profile; notes do not sync
  across devices.
- Deleting a note cannot be undone.
- Very large notes are bounded by the browser's local-storage quota.

## See Also

- [Sticky Notes](./notes.md) - Notes that stay on the desktop
- [Paper](./paper.md) - Formatted documents
- [Apps overview](./) - Stability classification for the whole suite

# Slides —

<img src="../../../assets/suite/slides-screen.svg" alt="Slides presentation screen">

<img src="../../../assets/guides/desktop-map.svg" alt="Where Slides appears in the General Bots desktop">

## What it is

Slides is a presentation builder with themes and collaboration (registry description for `slides`).

## Open it

The registry lists `slides` as always visible. Click **Start**, type **Slides** and select its tile; see [Find an app](../../find-an-app.md).

## Do this

| Task | Label you will see |
|---|---|
| Build a deck | **Slides**, **Insert**, **Table & Media**, **Objects**, **Background**, **Theme** |
| Rename a deck | Title field | Type the new title and leave the field — the deck keeps its slides and owner |
| Organize slides | **Slide sorter**, **Undo**, **Redo** |
| Add notes | **Notes**, **Add note** |
| Review | **Version history**, **Comments**, **Share**, **Activity Log** |
| Export | **Export** |
| Open the helpers | **Masters & themes**, **Charts (local)**, **Audience and analytics**, **Delivery tools** |

1. Open **Slides** and add a slide with **Insert**; use **Theme** and **Background** for its look.
2. Use **Slide sorter** to reorder and **Notes** / **Add note** for speaker notes.
3. Choose **Export** when the deck is ready.

### Presenting

Use **Presenter console** to present and **Delivery tools** for the delivery helpers. **Audience console** and **Audience and analytics** show the audience view; the aria labels mark the masters, objects and charts helpers as local.

## Collaboration

- **Share** grants a colleague **Viewer**, **Commenter** or **Editor** on the deck. A collaborator opens the owner's copy; the caller's role is checked on every load and save.
- **Editor** may change and save the deck; **Viewer** and **Commenter** are refused with `slides_acl_denied`. Only the owner deletes a deck.
- While two people are in the same deck, element geometry and inline text edits both reach the peer without a reload; presence, follow, comments, versions and the activity log are shared.

## Limits

- The master, object-model and chart helpers are labelled **local only** / **(local)** in the shipped markup; they are not server-backed collaboration surfaces.
- **Delete this presentation?** is the delete confirmation; there is no silent delete.
- **Service unavailable** is the app's message when the backing service cannot be reached.

## Related

- [Docs](./docs.md)
- [Sheet](./sheet.md)
- [Office fidelity contract](./office-fidelity.md)
- [Meet](./meet.md)
- [Suite apps](index.md)

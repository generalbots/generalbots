# Suite 🟡 PREVIEW - Full Desktop Interface

<img src="../../assets/suite/suite-screen.svg" alt="Suite desktop screen">

<img src="../../assets/guides/desktop-map.svg" alt="Where the desktop shell fits in the General Bots suite">

> **Not a launcher app.** This is the suite shell itself, not an app running inside it.

<!-- botbook:not-an-app reason="the suite shell itself, not an app running inside it" -->

## What it is

Suite is the desktop window manager and app rail that hosts the launcher, chat and the other apps.

## Open it

The shell is what loads when the desktop starts; it has no tile. Use **Start** to open an app, and **Preview mode** to reveal the preview-only tiles. See [Find an app](../../desktop/01-find-an-app.md).

## Do this

| Task | Label you will see |
|---|---|
| Open an app | **Start** |
| Reveal preview apps | **Preview mode** |
| Open the main surfaces | [Chat](./chat.md), [Drive](./drive.md), [Tasks](./tasks.md) |
| Read the shell contract | [HTMX architecture](../htmx-architecture.md) |

1. Start the desktop shell and open **Start**.
2. Type an app name and select its tile; use **Preview mode** when the tile is missing.
3. Switch between the hosted apps from the rail.

## Limits

- The shell is not a catalogue entry, so it has no `AppStatus`, owner or launcher visibility of its own.
- It hosts the apps; it is not a document, spreadsheet or chat surface by itself.

## Related

- [Suite apps](./README.md)
- [Chat](./chat.md)
- [Drive](./drive.md)
- [Tasks](./tasks.md)
- [HTMX architecture](../htmx-architecture.md)

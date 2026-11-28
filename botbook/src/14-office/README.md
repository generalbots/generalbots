# Office in the Suite 🟡 PREVIEW — IN TEST

This page connects the three office apps in the Desktop guide to the chat requests and editor steps that produce a file.

![Desktop app categories, including Office, Drive and Editors.](../assets/guides/desktop-map.svg)

## The three applications

| App | Registry description | App page |
|---|---|---|
| Docs | Collaborative document editor with AI assistance | [Docs](../07-user-interface/apps/docs.md) |
| Sheets | Spreadsheets with formulas, charts, filtering, sorting, merge, freeze panes, validation and CSV/XLSX import and export | [Sheet](../07-user-interface/apps/sheet.md) |
| Slides | Presentation builder with themes and collaboration | [Slides](../07-user-interface/apps/slides.md) |

A file created in chat is a record in the app. It has its own id, can be reopened, and can also be opened from [Drive](../07-user-interface/apps/drive.md).

## Two ways in

### From chat

1. Open **Chat** in the desktop shell.
2. Ask for a file in plain words, for example *create a spreadsheet with monthly revenue*.
3. Read the reply. A deep link from the command becomes an **open** button when the app is in the published catalog.
4. Click the button to load the record in the app.

The command names are listed in [Creating office files from chat](./from-chat.md).

### From the Suite

1. Open the app from the launcher, or open a file from Drive.
2. Pass the record id or the Drive bucket and object key to the editor.
3. Continue in the editor; see [Working in the editors](./editors.md).

## What you can do today

| Task | Where |
|---|---|
| Create a workbook from rows, with formats and a chart in the same call | Chat command catalog or [Sheet](../07-user-interface/apps/sheet.md) |
| Start a document from a template: `blank`, `letter`, `meeting`, `report` | `docs.new` in chat or the Docs toolbar |
| Edit cells, apply validation, sort a range, or build an outline | [Working in the editors](./editors.md) |
| Reorder a deck in the slide sorter | [Slides](../07-user-interface/apps/slides.md) |
| Export a document or a workbook | Editor toolbar or export command |

## What is not available yet

Some controls are browser-only previews. There is no supported concurrent co-editing workflow, and enterprise policies shown in the browser are not enforced by the server. Read [Current limitations](./current-limitations.md) and the [Office Fidelity Contract](../07-user-interface/apps/office-fidelity.md) before treating an exported file as final.

## Chapter contents

- [Creating office files from chat](./from-chat.md) — commands, reply buttons and exports.
- [Working in the editors](./editors.md) — opening a file, editing, validation, sorting and export menus.
- [Current limitations](./current-limitations.md) — what the preview does not do.

## See Also

- [Docs](../07-user-interface/apps/docs.md) · [Sheet](../07-user-interface/apps/sheet.md) · [Slides](../07-user-interface/apps/slides.md)
- [Office Fidelity Contract](../07-user-interface/apps/office-fidelity.md) · [Drive](../07-user-interface/apps/drive.md)

## Related

- [Files and office — Desktop guide](../desktop/03-files-and-office.md)
- [Desktop guide](../desktop/index.md)

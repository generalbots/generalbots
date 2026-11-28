# Creating office files from chat

This page shows how to ask the assistant for a spreadsheet, document or presentation and how to open or export the result.

![Desktop categories: Chat sits beside Files and Office.](../assets/guides/desktop-map.svg)

## A spreadsheet from a request

1. Open **Chat** in the desktop shell.
2. Ask for the file, for example *create a spreadsheet with monthly revenue and a total row*.
3. Read the call in the reply to see which command was used.
4. Click **Open Sheet** to load the new workbook.

| Command | What it does | Parameters you will see |
|---|---|---|
| `sheet.create` | Creates a workbook from rows and opens it in Sheet | `title`, `rows` (values or `=formulas`), optional `styles`, `formats`, `conditional`, `chart` |
| `sheet.cells.set` | Writes values or formulas to a range in an existing workbook | `file_id`, `range`, `values`, plus the same styling parameters |
| `sheet.cell.set` / `sheet.range.set` / `sheet.formula.set` | Write one value, a block or a formula | `file_id`, `cell` or `range`, `value` / `values` / `formula` |
| `sheet.chart.create` | Adds a bar, line or pie chart | `file_id`, `range`, `type` |
| `sheet.import` | Turns a CSV/XLSX/ODS file from Drive into a workbook | `path` |

Formats and styles are sent in the same call as the values. Write a total row as a formula so later edits recalculate. For an existing workbook the assistant can also use `sheet.sort`, `sheet.filter.apply`, `sheet.data_validation.set`, `sheet.conditional_format.apply` and `sheet.pivot.create`.

## A letter or other document

1. Ask for a document with the content in the request; `docs.create` uses a title and a markdown body.
2. For a starter, ask for `docs.new`. The template names are `blank`, `letter`, `meeting` and `report`.
3. Open the document in Docs and fill the placeholders.

Other document commands are `docs.get` / `docs.save` / `docs.update`, `docs.toc.generate`, `docs.outline`, `docs.comment.add`, `docs.ai` and `docs.export`. `docs.open_from_drive` needs a Drive object key **and** its `bucket`.

## A presentation

`slides.create` takes a deck title and an optional array of slides with `title` and `body`. `slides.slide.add` inserts a slide at a position with a `title`, `content` or `blank` layout. Media and theme changes have their own commands; **Present** starts the deck full screen in Slides.

## The "open" buttons in the reply

1. Check that the command returned a real record id.
2. Look for the button under the reply. The renderer converts only links to apps in the published catalog and only when a declared record key is present.
3. Click it. An id is needed only for a specific file; a bare `app://docs` or `app://sheet` opens the app.
4. If the app is already open, the shell sends the request to that window.

| Command | Deep link |
|---|---|
| `docs.create` / `docs.new` | `app://docs` |
| `sheet.create` | `app://sheet` |
| `sheet.cells.set` | `app://sheet?file_id=…` |
| `slides.create` | `app://slides` |
| `slides.slide.add` | `app://slides?file=…` |

Links inside code blocks stay text. If a button is missing, the likely cause is a missing id or a key the app does not declare.

## Exporting from the conversation

| Command | Formats | Notes |
|---|---|---|
| `docs.export` | PDF, DOCX, ODT, Markdown (md), HTML, text (txt) | One route per format; an unsupported format is rejected with the valid list |
| `sheet.export` | XLSX, CSV, PDF | Uses the workbook id and the requested format |
| `slides.export` | Presentation export through the Slides API | Published as a catalog command |

The toolbar export menus do the same job for a file already open; see [Working in the editors](./editors.md). Exported files are subject to the [Office Fidelity Contract](../07-user-interface/apps/office-fidelity.md).

## A typical exchange

1. **You:** *Create a cash-flow spreadsheet with January, February and March, a total row and a bar chart.*
2. **Assistant:** creates the workbook with the months as columns, a `=SUM(...)` total row, a bold header, number formats, a red fill on negative values and a chart. The reply carries an **Open Sheet** button.
3. **You:** *Add April and update the chart.*
4. **Assistant:** writes to the existing file id, regenerates the chart and points back to the same workbook.
5. **You:** *Export it as PDF.*
6. **Assistant:** calls `sheet.export` with the file id and `pdf`.

The assistant may ask for clarification when the data or title is ambiguous. A chat-created file is an ordinary Docs, Sheet or Slides record and can be edited later; the `BOT_AI_PROMPT` cell function is described in [AI Sheet Cache](../03-knowledge-ai/ai-sheet-cache.md).

## See Also

- [Working in the editors](./editors.md)
- [Current limitations](./current-limitations.md)
- [Sheet](../07-user-interface/apps/sheet.md)

## Related

- [Office in the Suite](./README.md)
- [Files and office — Desktop guide](../desktop/03-files-and-office.md)

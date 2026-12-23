# Working in the editors

This page covers the parts of the office editors you use after a file exists — whether it was created in chat, opened from Drive or started from the app menu. The full capability lists for each app are in the app references linked at the end.

## Opening a generated file

All three editors are Suite apps that run inside the desktop shell. Open them from the app menu (Preview mode must be on), click the open button in a chat reply, or open a file from Drive. They all accept the same deep-link mechanism, so the chat and Drive routes converge on the same editor.

### Docs

A Docs window reads its target from the URL, from `window.__gbAppParams__` or from a `gb:deep-link` event sent by the shell. The useful parameters are:

- `file` — the document id or Drive object key.
- `bucket` — the Drive bucket that contains the file. Supply it together with `file` when opening a Drive object.
- `vmConvId` and `vmPath` — an agent-workspace file. In this mode the server converts the file to a preview, the editor sanitizes the HTML before displaying it and uses the file name as the document title.

When none of these are present, Docs opens a blank document.

### Sheet

A Sheet window accepts:

- `file_id` (or `id`) — loads that workbook; an optional `cell` jumps straight to an A1 cell. This is the form used by chat deep links.
- `bucket` **and** `file` — asks `/api/sheet/load-from-drive` to load the Drive object, then opens the returned workbook.

If a deep link names no workbook, or the Drive load fails, the editor reports the problem instead of silently leaving an unrelated workbook on screen.

### Slides

A Slides deep link opens the deck in the editor. The **Present** control starts the full-screen presentation; the presenter notes, timer and audience panels are part of the deck workflow.

## Editing cells

In Sheet, select a cell and double-click it, press `F2`, or just start typing to replace the selection. The cell enters edit mode with its caret at the end; if the cell holds a formula, the formula text is shown for editing rather than the computed value. `Enter` commits and moves down, `Tab` commits and moves right, and `Esc` abandons the edit. Arrow keys move the selection, `Ctrl+C`/`Ctrl+V`/`Ctrl+X` copy, paste and cut, `Ctrl+Z`/`Ctrl+Y` undo and redo, and `Ctrl+D`/`Ctrl+R` fill down or right. Formatting applies to the whole selected range.

The same write paths are available from chat for automation: `sheet.cell.set`, `sheet.range.set` and `sheet.formula.set` write values and formulas, while `sheet.format.apply`, `sheet.merge` / `sheet.unmerge` and `sheet.conditional_format.apply` change presentation. Values and styling sent together through `sheet.create` or `sheet.cells.set` are applied in one operation, which is the reliable way to produce a formatted table from a conversation.

XLSX files keep their original package on save-back: only the cells an edit changed are rewritten, so features the workbook model cannot represent are not destroyed by an edit round-trip. A workbook opened from Drive is written back to that object; a source that has to be regenerated goes to a `<name>.gbsheet.xlsx` sibling. The upload is awaited, and a failed one is reported with a typed code instead of as a clean save.

## Data validation

Sheet ships a data-validation rule manager, reachable from the **Data Validation** toolbar button and from the **Validations** panel in the sidebar.

To add a rule, enter an A1 range (for example `A1:C10`), choose a type — **whole number**, **decimal**, **list** or **date** — and an operator: any value, between, greater/less than (with or without equality), equal or not equal. Supply the value and, for *between*, the second bound; for a list, type the allowed values separated by commas; and optionally enter an error message. Use **Add** to keep the rule, **Apply** to re-evaluate the sheet, **Clear** to remove the highlighting and **Remove** to delete a rule from the list.

Rules are listed with their id, range and type. Cells that violate a rule are marked on the grid, and a marker stays with the cell as the grid scrolls and re-renders. The chat verb `sheet.data_validation.set` defines the same kind of rule on a range when you ask for it in a conversation.

> **Current limitation:** validation in the browser is a local aid. It highlights values and carries an error message, but it is not a server-enforced write restriction.

## Outlines and sorting

### Document outline

Docs has a navigation pane with the document's heading tree, plus bookmarks and drag-to-reorder. The `docs.outline` verb returns the headings, and `docs.toc.generate` builds a table of contents from them. The editor's Document structure workspace also handles automatic numbering, captions and cross-reference fields.

### Slide sorter

Slides has a slide sorter panel. It lists the deck's slides with stable ids and titles, and reorders them by pointer drag or with the **↑** and **↓** buttons on each row — the buttons are the reliable fallback when dragging is awkward. Rows renumber after a move, the thumbnail rail is updated to match the panel order, and the currently selected slide stays selected. The panel follows the Slides window when the desktop re-targets it.

The sorter is a view-level tool: reordering slides here changes the editor's slide order and thumbnails, not a server-side document. The structural outline, sections, find/replace and speaker notes live in the Slides app itself.

### Sorting a range

In Sheet, the column-header sort menu sorts ascending (A→Z) or descending (Z→A) over the selection or the populated region. The `sheet.sort` verb does the same by range, column and direction. **Current limitation:** formulas that reference cells moved by a sort are not rewritten.

## Exporting from the toolbar

### Docs

The **Export** menu downloads the active document as DOCX, ODT, PDF, HTML, Markdown or plain text. If the document has no stored copy yet, the editor content is exported instead.

### Sheet

The **Export** menu offers CSV, XLSX, Markdown, ODS, PDF, HTML and JSON. CSV output contains unformatted values. PDF export produces a page set per worksheet with a repeated header row.

### Slides

Presentation export is available through the Slides API and the catalog's `slides.export` verb. The editor's present/print workflow stays inside the deck rather than producing another office format.

## Toolbar command names and shortcuts

A formatting or review action keeps one name wherever it appears. **Undo**,
**Redo**, **Bold**, **Italic**, **Underline**, the alignment buttons, **Share**,
**Find and replace**, **Print** and **Toggle sidebar** are shared by Docs, Slides
and Sheet, and Mail's composer uses the same names for Bold, Italic and
Underline. An action that means something different keeps its own name: Docs has
**Insert page break** and Mail has **Insert template** or **Insert signature**.

The tooltip adds the keyboard shortcut, for example **Bold (Ctrl+B)**, and the
button exposes the same shortcut to assistive technology. The **More** menu
repeats the name and shortcut beside the icon, so a command moved into overflow
is still identifiable. Switching language relabels the toolbar and an open More
menu without closing and reopening the file; a long translation wraps inside the
menu and keeps the icon in its fixed column.

## Appearance and performance instrumentation

Sheet's toolbar and its first row follow the office skin tokens scoped to the app (`--surface`, `--surface-raised`), the same treatment Docs uses, instead of the light product theme's near-white surface.

The editors emit browser performance marks named `gb.office.<app>.<stage>` for `open`, `first-content`, `save`, `export.<format>`, `slide` and `recalc`. `window.GBOfficePerf.report()` exposes the durations between them. Marks carry only a normalized app label and, for exports, a format label — never document content, file names, user ids or tenant ids. They are first-party instrumentation in the browser; the server-side metric families, including `office_recalc_duration_ms`, are exposed at `GET /metrics`.

## Collaboration revisions

A resource written through the collaboration API (a document, workbook or deck)
has one durable revision in the server's operation log, addressed by
`resource_type` and `resource_id`. Every accepted operation is appended with a
Lamport revision that is strictly greater than the resource's converged
revision, the highest revision already in the log and the base the caller
observed. The log row and the converged revision are written in one transaction
under a per-resource database lock, so two server processes sharing the database
cannot hand one revision to two operations or move the revision backwards.

| Call | Contract |
|---|---|
| `POST /api/collab/ops` | Appends an operation. A `base_version` behind the converged revision produces an operation flagged `conflict` that does not advance the revision until it is resolved. `client_op_id` is an idempotency key: a retry returns the committed operation (`replayed: true`) instead of appending a duplicate. A committed response reports `durable: true`. |
| `GET /api/collab/ops/sync` | Answers a reconnect cursor. `state` is `first_sync` (no cursor yet: load the body at `to`, no operations replayed), `resume` (replay `ops`, continue from `next`) or `resync_required` (reload the body at `to`). `has_more` means the page was cut by the limit. |
| `GET /api/collab/conflicts` | Lists unresolved concurrent operations; `POST /api/collab/conflicts/:id/resolve` accepts the server state or rebases the operation. |
| `POST /api/collab/versions` | Stores a snapshot with its SHA-256. A caller that sends `base_version` makes the commit conditional: once the resource has moved, the request is refused with `409` instead of storing a snapshot taken from an older revision. |

`resync_required` means the cursor cannot be answered from the log: it is ahead
of the newest recorded operation (a restored or rolled-back database), it falls
below the oldest retained operation, or it names a revision written before
writers were serialised, when one number could label two operations. The client
must reload the resource body and resume from the returned `to`. The log has no
automatic pruning today, so only a restore, an explicit prune or a legacy cursor
produces that state. A client that keeps unsent local work replays it as a new
operation; the server never removes an operation it has acknowledged.

**Current limitation:** the Sheet, Docs and Slides editors still keep their own
revision state — the Drive operation-log mirror in `botsheet-core`, the
`.collab.json` sidecar in `botdocs` and process-local broadcast channels in all
three — instead of submitting every edit through the shared log. The durable
revision above therefore covers resources written through `/api/collab/ops`;
editor content relies on its per-document store. Presence, cursors, typing and
undo are held in process memory in every mode, so a deployment with more than
one server process does not share them live. A Docs socket that falls behind its
room buffer now receives an explicit `resync` frame and stays connected instead
of being closed.

## See Also

- [Creating office files from chat](./from-chat.md)
- [Current limitations](./current-limitations.md)
- [Docs - AI Writing](./../07-user-interface/apps/docs.md)
- [Sheet - Spreadsheets](./../07-user-interface/apps/sheet.md)
- [Slides - Presentations](./../07-user-interface/apps/slides.md)

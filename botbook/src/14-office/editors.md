# Working in the editors

This page shows how to open an office file, edit it and export it after the record already exists.

![Desktop categories: Files and Editors sit beside Chat and the business apps.](../assets/guides/desktop-map.svg)

## Opening a generated file

The editors are Suite apps inside the desktop shell. Use one of these routes:

1. Open the app from the launcher.
2. Click the **open** button in a chat reply.
3. Open a file from Drive.

All three routes use the same deep-link mechanism, so the chat and Drive paths reach the same editor.

### Docs

1. Open Docs and check the target in the URL, `window.__gbAppParams__`, or the `gb:deep-link` event from the shell.
2. Use `file` for a document id or a Drive object key. Add `bucket` when the target is a Drive object.
3. For an agent-workspace file, supply `vmConvId` and `vmPath`. The server makes a preview and the editor sanitizes the HTML.
4. If no target is present, Docs opens a blank document.

### Sheet

1. Use `file_id` (or `id`) to load a workbook; add `cell` to jump to an A1 cell.
2. Use `bucket` and `file` to load a Drive object through `/api/sheet/load-from-drive`.
3. If the link names no workbook or the load fails, the editor reports the problem instead of showing an unrelated workbook.

### Slides

1. Open the deck from the deep link.
2. Use **Present** for the full-screen view. Presenter notes, timer and audience panels belong to the deck workflow.

## Editing cells

1. Select a cell and double-click it, press `F2`, or start typing to replace it.
2. Edit the value; a formula shows its formula text.
3. Press `Enter` to commit and move down, `Tab` to move right, or `Esc` to abandon the edit.
4. Use arrow keys to move, `Ctrl+C`/`Ctrl+V`/`Ctrl+X` to copy, paste and cut, `Ctrl+Z`/`Ctrl+Y` to undo and redo, and `Ctrl+D`/`Ctrl+R` to fill down or right.

For automation, the same writes are available through the catalog: `sheet.cell.set`, `sheet.range.set` and `sheet.formula.set` write values or formulas; `sheet.format.apply`, `sheet.merge`/`sheet.unmerge` and `sheet.conditional_format.apply` change presentation. Values and styling sent together with `sheet.create` or `sheet.cells.set` are applied in one call. An XLSX file keeps its original package on save-back; only edited cells are rewritten.

## Data validation

1. Open **Data Validation** on the toolbar or **Validations** in the sidebar.
2. Enter an A1 range such as `A1:C10`.
3. Choose **whole number**, **decimal**, **list** or **date**, then an operator.
4. Supply the value and, for *between*, the second bound; for a list, type values separated by commas.
5. Add an error message if needed.
6. Use **Add** to keep the rule, **Apply** to re-evaluate, **Clear** to remove highlighting and **Remove** to delete the rule.

Invalid cells are marked on the grid and keep their marker as the grid re-renders. `sheet.data_validation.set` defines the same kind of rule from chat.

**Limit:** validation highlights values in the browser. It is not a server-enforced write restriction.

## Outlines and sorting

### Document outline

Docs shows the heading tree in a navigation pane, with bookmarks and drag-to-reorder. The `docs.outline` command returns the headings and `docs.toc.generate` builds a table of contents from them.

### Slide sorter

1. Open the sorter panel in Slides.
2. Drag a row, or use the **↑** and **↓** buttons on the row.
3. Check the renumbered rows and the updated thumbnail rail.

The sorter changes the editor's order and thumbnails, not a server-side document.

### Sorting a range

The column-header menu sorts ascending (A→Z) or descending (Z→A) over the selection or the populated region. `sheet.sort` does the same by range, column and direction. **Limit:** formulas that reference moved cells are not rewritten.

## Exporting from the toolbar

### Docs

Use **Export** to download the active document as DOCX, ODT, PDF, HTML, Markdown or plain text. When no stored copy exists, the editor content is exported.

### Sheet

Use **Export** for CSV, XLSX, Markdown, ODS, PDF, HTML or JSON. CSV holds unformatted values. PDF output produces a page set per worksheet with a repeated header row.

### Slides

Presentation export is available through the Slides API and the `slides.export` command. The present and print workflow stays in the deck.

## Appearance and performance instrumentation

Sheet and Docs scope their toolbar skin to app-level tokens. The editors emit browser marks named `gb.office.<app>.<stage>` for open, first content, save, export, slide and recalc; `window.GBOfficePerf.report()` exposes the durations. Marks carry an app label and an export format, never document content, file names or user ids. The server-side metric family `office_recalc_duration_ms` is exposed at `GET /metrics`.

## See Also

- [Creating office files from chat](./from-chat.md)
- [Current limitations](./current-limitations.md)
- [Docs](../07-user-interface/apps/docs.md) · [Sheet](../07-user-interface/apps/sheet.md) · [Slides](../07-user-interface/apps/slides.md)

## Related

- [Office in the Suite](./README.md)
- [Files and office — Desktop guide](../desktop/03-files-and-office.md)

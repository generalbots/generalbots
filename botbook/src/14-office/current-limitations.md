# Current limitations

This page records what the office preview does not do today, so you can decide whether a file is safe to keep only in an editor.

![The four BotBook guides: Lite, Desktop, Admin and Dev; office limits belong to Desktop.](../assets/guides/guide-map.svg)

## Co-editing is not a supported workflow

The collaboration client shows presence and cursors, and a conflict panel can surface divergent edits. This is a view aid, not a merge workflow.

1. Assign one writer to a file at a time.
2. If two people must work on it, coordinate their edits outside the app.
3. Export a copy before another writer changes the same record.

Cell writes over the transport use last-write-wins. Document review state and the permissions matrix are stored in the browser and are labelled local only.

## Enterprise controls are previews

The **Enterprise controls** workspace in Sheet shows protection targets, input ranges, range-to-role maps, labels, export gating and an audit trail. It is a local policy preview.

| Preview control | What it does not do |
|---|---|
| Protected range | Does not block a server-side write |
| Classification label | Does not watermark an exported file |
| Audit trail and snapshot badge | Do not provide reconstructable retention or signed evidence |
| Connector credentials | Shown as `vault://` references; no Vault resolution or network fetch |

## File-format fidelity is partial

DOCX, PPTX and XLSX round-trips are not lossless. In Sheet, pivot tables are not modelled and charts and rich text are re-extracted from the package. In Docs, equation round-trip, print-quality layout and tagged PDF are not implemented.

1. Export the file you need.
2. Open the export in a desktop office application.
3. Check formatting and formulas before treating the file as final.

The per-app gaps are listed in the [Office Fidelity Contract](../07-user-interface/apps/office-fidelity.md), [Sheet](../07-user-interface/apps/sheet.md) and [Docs](../07-user-interface/apps/docs.md).

## Large-file and long-document paths are experimental

Docs has a windowed large-document path that can open a very large file read-only with an enable-editing action. Sheet has a virtual grid for many rows. Neither path guarantees parity with a desktop office application. Use a smaller file when an editor stalls.

## Validation and sorting have local scope

Sheet highlights cells that break a validation rule and carries an error message, but it does not block a write on the server. Sorting moves values; formulas that refer to moved cells are not rewritten. Formula auditing, function wizards, sparklines, slicers, Goal Seek and scenarios read in-memory cells and are labelled local only.

## Accessibility and localisation

The apps ship English and pt-BR catalogs and keyboard-accessible dialogs with focus handling and status regions. A conformance claim is not made for the preview. New UI strings must use the catalogs.

## See Also

- [Creating office files from chat](./from-chat.md)
- [Working in the editors](./editors.md)
- [Office Fidelity Contract](../07-user-interface/apps/office-fidelity.md)
- [Sheet](../07-user-interface/apps/sheet.md) · [Docs](../07-user-interface/apps/docs.md)

## Related

- [Office in the Suite](./README.md)
- [Files and office — Desktop guide](../desktop/03-files-and-office.md)

# Current limitations

The office apps are in test. This page records what the shipped preview does **not** do today, so you can decide whether a task is safe to put in these editors. It is a description of current behaviour, not a commitment about future work.

## Co-editing is limited to worksheet cells

You can see other people in a document, spreadsheet or deck: the shared collaboration client connects to app-specific realtime routes, shows presence and cursors, and a conflict panel can surface divergent edits from the server's operation log. Spreadsheet cell writes converge by server version with an explicit resolution step; documents and decks remain **presence and review**, not concurrent editing you can rely on.

- Concurrent spreadsheet cell edits are versioned by the server: every accepted write is stamped with a sheet-wide sequence and the actor that made it, and the client sends the last version it applied. A write based on an older version is rejected as stale and the editor offers **keep mine / take theirs / merge** instead of overwriting silently; two authors editing the same cell resolve by version, not by delivery order. The operation log is mirrored to Drive, so a reconnect — even after a server restart — replays exactly the operations it missed, and a cursor older than the retained tail reloads the workbook instead of replaying a gap. Structural conflicts (row deletion, merged ranges) and Docs/Slides text merge are unchanged.
- The document editor's structured model, review state and permissions matrix are one JSON sidecar per document in the tenant's Drive bucket, versioned on the server (`GET /api/docs/:id/collab`, `PUT /api/docs/:id/model`, `POST /api/docs/:id/review`, `PUT /api/docs/:id/permissions`); every write is authorized against the persisted matrix and checked against the caller's `base_version`, and a stale write answers `409 stale_version`. The document body is still whole HTML written by the legacy editor, and the Docs text-operation stream has no server validation or merge.
- There is no stable-anchor, per-user undo workflow for parallel document review, and no offline merge you can depend on for a workbook or deck.

Treat the editors as single-author tools with visibility aids today. If two people need to edit the same file, coordinate who is writing rather than relying on the app to merge.

## Enterprise controls: server rules and named previews

The **Enterprise controls** workspace in Sheets keeps its policy in the workbook JSON, and the sheet handlers decide it before anything mutates: worksheet and range protection refuse single-cell, bulk, paste and format writes (`botserver/crates/botsheet/src/handlers/policy.rs`); a range-access rule that denies a role refuses that role's writes with `policy_range_role_denied`; export gating, the watermark and the audit-on-export rule are applied when the file is produced (`botserver/crates/botsheet/src/handlers/export_import.rs:66`, `handlers/print_report.rs:97`); the external-share rule refuses a grantee that resolves to no account (`handlers/crud/handle_save_sheet.rs:348`); the audit trail is trimmed to its retention window on append; the snapshot is signed and verified by the server; and a `vault://` credential reference is resolved against the secret store (`handlers/credentials.rs:19`).

A range-access rule names the workbook's own share roles — `owner`, `editor`, `viewer`, derived from the grant table (`botserver/crates/botsheet-core/src/state/mod.rs`). A rule naming any other role never matches a caller: an allowed list that names only such a role leaves the owner as the only writer of the range, and a hidden list that names it denies nobody. The owner is never refused, because the owner administers the policy.

What still does not happen:

- **Hiding a range from a role is not enforced.** The grid loads the whole worksheet, so a role denied a range still reads its cells; only its writes are refused.
- **The external-link allowlist and the input-range list are browser checks.** No handler reads them.
- **Scheduled reports have no cron and no email delivery.** A saved report is a stored definition; the dashboard canvas and the Preview tab stay in the browser. The print area itself is not a preview: **Export PDF** posts the first print area to `POST /api/sheet/print-report` (`botui/ui/suite/sheet/js/modules-sheet-advanced/54b_reporting_export.js:14`), and the server renders it with the workbook layout engine into PDF bytes (`botserver/crates/botsheet/src/handlers/print_report.rs:67`, `botserver/crates/botsheet/src/pdf/report.rs:163`).

## File-format fidelity is partial

DOCX, PPTX and XLSX round-trips are not lossless. Pivot tables import into the worksheet model. Preserve-and-passthrough save-back retains the original pivot parts. Regenerated packages can omit them. The XLSX model also stores chart objects and rich-text runs for export. In Sheets, some BIFF formats expose values and formulas only. In Docs, equation OMML round-trip and tagged PDF export are implemented, and the PDF writer provides print-quality layout; the Pages and layout workspace remains a deterministic local pagination preview rather than the PDF renderer.

Export what you need and open the exported file in a desktop office application before treating it as final. The per-app chapters and the [Office Fidelity Contract](./../07-user-interface/apps/office-fidelity.md) list the individual gaps.

## Large-file and long-document paths are experimental

Docs offers an experimental large-document load path with viewport windowing and incremental save, but it is a fixture-driven preview: streaming DOCX import, real server body limits, real ETag enforcement and measured performance budgets are not implemented. Very large documents may open read-only with an explicit enable-editing-anyway action. Sheet's virtual grid scrolls over large row counts, but its local-only formula engine and advanced chart previews do not guarantee parity with the server evaluator or with XLSX chart parts.

## Validation and sorting have local scope

Sheet's data-validation manager marks invalid cells in the browser and carries an error message, but it does not block a write on the server. Sorting a range moves values; formulas referring to moved cells are not rewritten. Advanced analysis panels — formula auditing, function wizard, sparklines, slicers, Goal Seek and scenarios — read the browser's in-memory cells and are labelled local-only.

## Accessibility and localisation

The apps ship English and pt-BR catalogs and keyboard-accessible dialogs with focus handling and status regions, but a WCAG 2.2 AA conformance claim cannot be made for the preview. Localised catalogue keys are required for new UI; do not rely on text that has not been through the catalogs.

## See Also

- [Creating office files from chat](./from-chat.md)
- [Working in the editors](./editors.md)
- [Office Fidelity Contract](./../07-user-interface/apps/office-fidelity.md)
- [Sheet - Spreadsheets](./../07-user-interface/apps/sheet.md)
- [Docs - AI Writing](./../07-user-interface/apps/docs.md)

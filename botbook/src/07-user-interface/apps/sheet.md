# Sheets 🟢 GA - Spreadsheets

> **AI spreadsheet with desktop-grade features**

> **Supported.** Sheets is in the supported catalogue and covered by the product matrix. The local-only workspaces listed below are explicitly not server-persisted; treat those as previews within a supported app.

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/sheet-screen.svg" alt="Sheet Interface Screen" width="960" height="600"></div></figure>

## Table of Contents

- [Overview](#overview)
- [Features](#features)
  - [Cells](#cells)
  - [Data validation](#data-validation)
  - [Guardrail refusals and viewport reads](#guardrail-refusals-and-viewport-reads)
  - [Formulas](#formulas)
  - [Formula auditing](#formula-auditing)
  - [Charts](#charts)
  - [Filters](#filters)
  - [Sort](#sort)
  - [Import / Export](#import-export)
- [Keyboard Shortcuts](#keyboard-shortcuts)
- [Sheet via Chat](#sheet-via-chat)
  - [Creating a Sales Report](#creating-a-sales-report)
  - [Calculating Totals](#calculating-totals)
  - [Generating a Chart](#generating-a-chart)
- [API Endpoints](#api-endpoints)
  - [Create Spreadsheet Request](#create-spreadsheet-request)
  - [Cell Update Request](#cell-update-request)
  - [Spreadsheet Response](#spreadsheet-response)
- [Configuration](#configuration)
- [Troubleshooting](#troubleshooting)
  - [A formula returns `#ERROR!`](#a-formula-returns-error)
  - [A number is treated as text](#a-number-is-treated-as-text)
  - [Cell formatting is not shown](#cell-formatting-is-not-shown)
  - [A worksheet cannot be reached](#a-worksheet-cannot-be-reached)
  - [Import lost part of the file](#import-lost-part-of-the-file)
  - [Chart is not displayed](#chart-is-not-displayed)
- [See Also](#see-also)

## Overview

Sheet is the spreadsheet application in General Bots Suite. It stores workbooks in Drive, imports and exports `.xlsx` and CSV, evaluates a large worksheet function library server-side, and renders a virtualised grid that scrolls over very large row counts.

Sheet is in **beta**, and the gap between it and a desktop spreadsheet is currently wide. The tables below mark each capability honestly:

- **Available** — implemented and usable today.
- **Partial** — present but incomplete or unreliable; the note says how.
- **Planned** — modelled, or exposed in the API, but not yet functional end to end.

The work to close the gap is tracked in [Sheet Parity Plan](./sheet-parity-plan.md). Read that page before relying on Sheet for a workbook you cannot afford to lose.

`POST /api/sheet/fixture` seeds a deterministic **Q3 Sales** workbook into the signed-in caller's Drive sheets namespace: two localized worksheets (Summary/Details), values, SUM/AVERAGE formulas, a bar chart, a table/autofilter with a filter, and list validation. The workbook id is derived from the user id, so rerunning the seed never duplicates the workbook or overwrites edits; the data is synthetic and makes no outbound calls (`botserver/crates/botsheet/src/fixture.rs`, `fixtures/q3_sales_4774.json`). Sample-tenant provisioning can call `botsheet::fixture::ensure_q3_sales_fixture` with its `SheetState` and sample user id.

---

## Features

### Cells

| Action | Status | Notes |
|--------|--------|-------|
| Edit a cell | Available | Double-click, `F2`, or type over the selection |
| Paste Special (values, formulas, formats) | Available | `Ctrl+Alt+V`, `Ctrl+Shift+V` or the toolbar Paste Special button opens a dialog with **All**, **Values only**, **Formulas only** and **Formats only** (`modules-sheet-advanced/05c_paste_special.js`, `js/sheet-paste-special.js`). Copy writes TSV plus styled HTML with `data-formula`/`data-format` and keeps an internal payload, so external spreadsheet HTML and in-app copies both work. **Values only** pastes displayed results without formulas or source formatting and keeps destination formatting; **Formulas only** keeps formulas/values and destination formatting; **Formats only** replaces styles and number formats without touching values or formulas. `POST /api/sheet/paste` accepts `all`, `values`, `formulas`, `formats` and independent combinations such as `values+formats`; validation applies to every value/formula mode and is skipped for formats-only, and unsupported modes are refused before any cell is written |
| A1-style references | Available | `A1`, `A1:C10` |
| Number, currency, date and percentage formats | Available | Format codes are read from `.xlsx` and applied server-side to the display value (`R$ 1.234,50` renders correctly) |
| Merge cells | Available | The merge button merges the selected range; unmerge supported; merged regions render with the anchor spanning |
| Resize rows and columns | Available | Imported widths and heights render; drag the column-header or row-gutter edge to resize, persisted via `/api/sheet/resize` |
| Range selection | Available | Drag, Shift+click extend, `Ctrl+A`, row/column via header clicks; `Ctrl`+click / `Ctrl`+drag accumulate multi-ranges |
| Multi-range selection (`Ctrl`+click) | Available | `Ctrl`+click toggles a cell, `Ctrl`+drag sweeps a block, `Ctrl`+click on a row/column header adds the whole row/column; `Esc` clears |
| Freeze panes | Available | Freeze top row / first column / both via the toolbar; sticky render |
| Cell comments and notes | Partial | Notes add/edit/clear via right-click; orange marker on noted cells; threaded comments via the sidebar panel |
| Protect / unprotect worksheet | Available | Sidebar protection panel; a protected worksheet rejects cell writes until unprotected |
| Undo and redo | Available | `Ctrl+Z` / `Ctrl+Y`. In a workbook more than one person has open, undo is per author and decided by the server: a step reverts only your own work and skips a cell a peer has overwritten since (`botserver/crates/botsheet/src/collaboration/undo.rs`); the client asks the socket first and keeps the local stack in step (`botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js`) |
| Pivot table | Available | Toolbar Pivot modal: source range, rows/cols, value field and aggregation; **Preview** is read-only, while **Insert**/**Update** writes the result and a saved native pivot definition into a new or existing sheet and **Refresh** updates it in place. Preview groups by typed values, so a text identifier such as `001` stays distinct from the number `1`. Exported pivot caches preserve typed items and deterministic order (see Import / Export) |
| Print and reports | Partial | The **Print and reports** button opens a workspace covering print areas, page setup, a paginated preview, dashboards and scheduled reports. Print areas can be added or cleared per sheet; page setup controls orientation, paper size, margins, scale and header/footer text, and deterministic pagination honours manual row breaks. The Preview tab is a browser pagination preview that shows repeated title rows and header/footer fields. **Export PDF** is not a preview: it posts the first print area and the page setup to `POST /api/sheet/print-report`, and the server renders the range with the workbook layout engine into a PDF 1.4 file (`botserver/crates/botsheet/src/handlers/print_report.rs:67`, `botserver/crates/botsheet/src/pdf/report.rs:163`). Dashboards compose existing ranges into a locally rendered canvas with widget placement. Scheduled reports are browser-stored definitions with name, source range, format (PDF/XLSX/CSV), frequency (daily/weekly/monthly), recipients and a next-run preview, under `gb-sheet-reporting:<sheetId>`; duplicate policy names update the existing definition and duplicate recipients collapse to one canonical list. Each PDF policy has an **Export PDF** action that renders its source range through `POST /api/sheet/print-report` with the normal authentication, owner/editor and export-policy checks. On the Rust side, `botscale-pg` role-worker scheduler jobs of kind `sheet_report` validate the actor's owner/editor ACL, PDF format, A1 range, recipients and a minute-bucketed `occurrence_key`/`idempotency_key` before returning a stable `sheet-report://` result reference (`botserver/crates/botscale-pg/src/worker.rs`, `worker/sheet_report.rs`); `botsheet::export::export_scheduled_report_pdf_data` renders the same range PDF with permission, policy, watermark and audit checks (`botserver/crates/botsheet/src/export/pdf_data.rs`), and `botscheduler --sheet-report <json|@file>` runs one fixture job through the same contract. Persisting browser policies into the scheduler queue, real e-mail delivery and the scheduled-report route remain shared server wiring outside this change |
| Enterprise controls | Partial | The **Enterprise controls** toolbar button opens a tabbed policy workspace (protection, range access, classification, external links, audit trail, snapshot) that is stored in the workbook JSON and decided by the sheet handlers. Protection targets a workbook, a sheet or an A1 range; a protected target refuses single-cell, bulk, paste and format writes (`403 policy_range_protected` / `worksheet_protected`), and the `format` allowance can permit presentation-only edits. A range-access rule names one of the workbook's own share roles (`owner`, `editor`, `viewer`, derived from the grant table) and refuses that role's writes (`403 policy_range_role_denied`); the owner is never refused, and a role name the server cannot derive from the grant table never matches: an allowed list naming only such a name leaves the owner as the only writer, and a hidden list naming it denies nobody. Reading is not restricted: the grid still loads the whole worksheet, so a role denied a range still sees its cells. Classification labels (public/internal/confidential/restricted) gate export, a required watermark is stamped into text exports, the external-share rule refuses a grantee that resolves to no account, and the audit trail is trimmed to its retention window and can be appended on export. The external-link host allowlist and the input-range list remain browser checks — no handler reads them |
| Sparklines, slicer, Goal Seek and scenarios | Local preview, explicit workbook apply | Four toolbar tools keep their previews and definitions in this browser. Sparklines draw inline line/bar/win-loss trends from a source range with alt text. A slicer binds a column header and a filter value to show a subset of rows ("Showing N of M rows"), with All and Clear. Goal Seek takes a set cell, target value and changing cell and solves iteratively with a local formula evaluator (compound linear forms such as `=B1*2+10` are supported), reporting convergence, iteration count and residual. Scenarios save, recall and compare named sets of changing-cell values. Solving, browsing, saving a scenario and cancelling write no cells and send no save request. Every dialog names the workbook, worksheet and affected cell count before Apply. An explicit **Apply** commits the reviewed values through the normal cell-write path, mutates the grid only after the workbook acknowledges each write, reports partial/refused/offline/stale saves instead of success, and keeps undo available. A request that times out is shown as "Not confirmed"; the retry reconciles the cell with the grid first, so an edit the workbook already accepted is not written twice. In a preview shell without the workbook writer, Apply stays browser-local and the dialog says so instead of claiming a save. Dialogs are focus-trapped with Esc and a polite status region. Real Excel Table objects, structured references surviving row insertion, server-side slicers/query steps and XLSX round-trip are not implemented |
| Import workbook | Available | Toolbar Import accepts `.xlsx`, `.xls`, `.xlsb` and `.ods` and opens the imported workbook. XLSB import keeps worksheet values, merges, explicit row heights, column widths and independent hidden row/column flags when their binary records are valid. A small local XLSB can show a read-only, numbered-sheet geometry preview in a browser Worker while the server import runs; that preview never saves data and disappears when import finishes. XLSB export is not offered; save a copy as XLSX. |
| Sparklines, slicer, Goal Seek and scenarios | Local preview, explicit workbook apply | Four toolbar tools keep their previews local; saved scenarios additionally persist in the workbook. Sparklines draw inline line/bar/win-loss trends from a source range with alt text. A slicer binds a column header and a filter value to show a subset of rows ("Showing N of M rows"), with All and Clear. Goal Seek takes a set cell, target value and changing cell and solves iteratively with a local formula evaluator (compound linear forms such as `=B1*2+10` are supported), reporting convergence, iteration count and residual. Scenarios save, recall and compare named sets of changing-cell values. On a saved workbook, scenarios load from and save to the workbook JSON through `GET /api/sheet/scenarios`, `POST /api/sheet/scenarios/save` and `POST /api/sheet/scenarios/delete`, so another session opening the same workbook sees the same saved list; the server trims names, validates A1 references, rejects duplicates, caps the list at 100 scenarios and embeds the `scenarios` key next to `settings` and `policy` (`botserver/crates/botsheet-core/src/types/scenarios.rs`). An unsaved draft stays browser-local and says so. Solving, browsing, saving a scenario and cancelling write no cells and send no cell save request. Every dialog names the workbook, worksheet and affected cell count before Apply. An explicit **Apply** sends every changing cell as one `POST /api/sheet/cells/batch` request: the server validates protection, policy and cell rules for the whole batch before mutating anything, writes cells, recalculates and persists in one workbook change, and rejects the entire batch if any cell is refused. The grid mutates only after the workbook acknowledges the batch, reports refused/offline/stale saves instead of success, and keeps undo available. A request that times out is shown as "Not confirmed"; the retry reconciles the cells with the grid first, so an edit the workbook already accepted is not written twice. In a preview shell without the workbook writer, Apply stays browser-local and the dialog says so instead of claiming a save. Dialogs are focus-trapped with Esc and a polite status region. Real Excel Table objects, structured references surviving row insertion, server-side slicers/query steps and XLSX round-trip are not implemented |
| Import workbook | Available | Toolbar Import accepts `.xlsx`, `.xls` and `.ods` and opens the imported workbook |

| Functions and calculation (local) | Local preview | The **Function wizard and calculation settings** workspace adds a local formula engine. Financial (PMT, IPMT, PPMT, FV, PV, RATE, NPER, NPV, IRR, MIRR, XIRR, XNPV, SLN, SYD, DB, DDB, EFFECT, NOMINAL), date (NETWORKDAYS/INTL, WORKDAY/INTL, EOMONTH, EDATE, YEARFRAC, WEEKNUM, ISOWEEKNUM, DATEDIF), statistical (CORREL, SLOPE, INTERCEPT, FORECAST.LINEAR, STDEV.S/P, VAR.S/P, MODE.SNGL, NORM.DIST/INV) and text (TEXTJOIN, CONCAT, NUMBERVALUE) families evaluate with Excel-style error values (#DIV/0!, #VALUE!, #REF!, #NAME?, #N/A, #NUM!, #NULL!) propagated through nested calls (no text-to-zero coercion) and correct IF/IFERROR/IFNA/ISERROR/ISNA semantics. Locale aliases (e.g. pt-BR SOMA, MÉDIA, CONT.SE) and separators are supported. Localized entry accepts the selected locale's decimal/group marks and `;` between arguments, while stored invariant formulas keep dot decimals and comma arguments; an ambiguous comma reports `#VALUE!` with a corrected local spelling. Calculation settings cover automatic/manual, iterative recalculation with max iterations and tolerance (converging on circular references, or #REF! when iterative is off), precision-as-displayed and the 1900/1904 date system. Iteration starts from an explicit initial value, the saved prior value, or zero. A zero seed surfaces a real `#DIV/0!`, and divergence is reported as not converged instead of being suppressed. A wizard provides category browse, search, signature autocomplete, argument inputs with live preview, insert-into-cell and help/compatibility badges, and an in-app self-test runs known vectors and reports PASS/FAIL. State is workbook-scoped browser storage under `gb-sheet-functions:<sheetId>` and labelled local-only: the Rust engine, differential corpus, XLSX round-trip and server locale persistence are not implemented |
| Data connectivity and refresh | Local preview | The **Data connectivity and refresh** workspace models reproducible workbook feeds over a deterministic local simulation. A connector gallery covers CSV/TSV URL, REST/JSON with pagination, PostgreSQL/MySQL (stored as a `vault://` credential reference, never a value), Drive file and Google Sheets import, with a host allowlist that blocks unapproved REST hosts. A query editor defines ordered, editable steps (select columns, filter, rename, change type, unpivot, group) with a per-step preview and a stored reproducible definition; parameters (date range, region) with prompts and defaults feed that definition. Scheduled refresh shows timezone and last/next status, a refresh audit surfaces failures as first-class state, cached snapshots are marked STALE when opened offline, and each output cell's lineage points to a query step and source field. A self-check confirms no credential value appears in the workbook or a mock export. State is workbook-scoped browser storage under `gb-sheet-connect:<sheetId>` and labelled local-only: real network fetches, cron scheduling, Vault resolution, notification delivery and server persistence are not implemented |
| Ingest review | Local preview | The **ingest review** workspace turns an unstructured source into a reviewable grid over a deterministic in-browser parse fixture. It previews the parsed grid with table-structure tags (repeated headers, subtotals, merged cells), maps columns to text/number/date/currency and offers a bank-statement profile (date/description/amount/balance, debit/credit and a running-balance mismatch check). Each cell carries provenance — source page, region and confidence — shown in a side panel; low-confidence cells are highlighted and kept empty and **blocked** until confirmed, so no formula can use an unreadable or invented value. Corrections are recorded as `{original, corrected, author, timestamp}` overrides in a log rather than silently applied. A batch panel tracks per-file status with isolated failures and a summary, and a retention/OCR-text policy editor previews local removal. State is workbook-scoped browser storage under `gb-sheet-ingest:<sheetId>` and labelled local-only: real OCR/PDF/image parsing, in-tenant processing, deletion enforcement, server persistence and CRM capture are not implemented |
| Delete a chart | Available | Charts panel shows a delete button per chart, addressed by worksheet and chart id |
| Edit a chart | Available | Double-click a chart to change its type (bar/line/pie), title or source range in place; the edit rewrites the stored chart, re-resolves the range and keeps its position |
| Move / resize a chart | Available | Drag the chart body to move it or the bottom-right handle to resize; the position is persisted per chart |

### Data validation

The toolbar **Data validation** button and the sidebar **Validations** panel define per-cell rules (whole number, decimal, list, date and comparison operators); a list rule offers a dropdown of allowed values on double-click (`botui/ui/suite/sheet/sheet.html`, `modules-sheet-advanced/09_validation_editor.js`, `modules-sheet-advanced/90_validation_manager.js`). The stored rule model and evaluator also recognise text-length rules, `allow_blank` (defaults to `false`) and `advisory` (defaults to `false`, warning-only) (`botserver/crates/botsheet-core/src/types/core.rs`, `validation.rs`, `validation_ops.rs`).

The server enforces validation on every write (`botserver/crates/botsheet/src/handlers/write_validation.rs`): single-cell and block writes (`/api/sheet/cell`, `/api/sheet/cells`, `/api/sheet/cells/set`, `/api/sheet/cells/batch`), paste, find-and-replace, WebSocket cell edits and offline replay validate the proposed typed values — including formula results evaluated against the proposed workbook state — against the worksheet's current rules before any cell, sequence, history or collaboration state changes. A refused block, paste, find-and-replace or offline replay rejects the entire batch; accepted writes commit normally.

A blocking refusal is HTTP `422` with `code: "sheet_validation_failed"`; an unsupported rule, dynamic or missing list source, unknown operator or missing/malformed bound returns `sheet_validation_unresolved` instead of passing. The structured body names the worksheet, index, row, column and A1 address, carries at most 64 violations, and the grid restores the last committed value, announces the refusal and leaves no undo step for the refused edit. WebSocket writers receive a targeted `cell_refusal` frame carrying the structured refusal and the last committed value; offline replay answers `refused`. The browser preflight shares the rule evaluator to block clearly invalid batches before optimistic changes, but the server re-validates against current rules; advisory rules remain warnings and are reported by `/api/sheet/validate-cell`.

### Guardrail refusals and viewport reads

A cell edit is refused — `400`, before anything is written — when the cascade's estimated memory exceeds the workbook tier's budget: the previous value is restored in the grid and the formula bar, the server's message is shown as a toast and announced through a connected `role="status" aria-live="polite"` region, and the refused edit never becomes an undo step (`botserver/crates/botsheet/src/handlers/cascade.rs`).

The recalculation cap is a different condition and does not refuse the edit. A pass that reaches `BOTSHEET_MAX_RECALC_CELLS` (default 1,000, clamped to 100,000; `botserver/crates/botsheet-core/src/limits.rs`) leaves the cells it did not reach at their previous value and answers `success: true` with `recalc.skipped`, which names each of them with the reason `cap` or `cycle` (`botserver/crates/botsheet-core/src/types/requests/cells.rs`). The editor shows that list in a warning strip above the grid and announces it through a `role="status" aria-live="polite"` region.

Viewport reads use `GET /api/sheet/:id/window?range=<A1:RANGE>&sheet=<index>` with `If-None-Match`/ETag caching: an unchanged window answers `304` and reuses the cached cells. The cache is bounded (40 ranges, at most 1,000 rows × 256 columns per request); any miss, error or over-sized range falls back to `POST /api/sheet/range`, so the grid keeps its previous behaviour.

### Formulas

Around 170 worksheet functions are implemented server-side, including the Microsoft 365 dynamic-array family. A representative sample:

| Function | Syntax | Description |
|----------|--------|-------------|
| SUM | `=SUM(A1:A10)` | Sum of a range |
| AVERAGE | `=AVERAGE(B1:B5)` | Mean of a range |
| COUNT / COUNTA / COUNTBLANK | `=COUNTA(C1:C20)` | Counting variants |
| IF / IFERROR | `=IF(A1>10,"Yes","No")` | Conditional logic |
| VLOOKUP / HLOOKUP / XLOOKUP / MATCH / INDEX | `=XLOOKUP(A1,D:D,E:E)` | Lookups |
| SUMIF / SUMIFS / COUNTIF / COUNTIFS / AVERAGEIFS / MAXIFS / MINIFS | `=SUMIFS(C:C,A:A,"Jan")` | Criteria aggregation |
| MAX / MIN / MEDIAN / STDEV / PERCENTILE / QUARTILE / RANK | `=MEDIAN(A1:A10)` | Statistics |
| FILTER / SORT / SORTBY / UNIQUE / SEQUENCE / RANDARRAY | `=UNIQUE(A1:A100)` | Dynamic arrays |
| HSTACK / VSTACK / TOCOL / TOROW / TAKE / DROP / EXPAND | `=VSTACK(A1:A5,C1:C5)` | Array shaping |
| LET / LAMBDA / MAP / REDUCE / BYROW / BYCOL / MAKEARRAY | `=LET(x,A1,x*2)` | Lambda family |
| TEXTSPLIT / TEXTBEFORE / TEXTAFTER / VALUETOTEXT | `=TEXTSPLIT(A1,",")` | Text 365 |
| GROUPBY / PIVOTBY / SUBTOTAL / AGGREGATE / PERCENTOF | `=GROUPBY(A:A,B:B,SUM)` | Grouping |
| DATE / YEAR / MONTH / DAY / DATEDIF / HOUR / MINUTE / SECOND | `=DATEDIF(A1,B1,"d")` | Dates |
| BOT_AI_PROMPT | `=BOT_AI_PROMPT("Analyze ", A1)` | AI-powered cell evaluation with caching — see [AI Sheet Cache](../../03-knowledge-ai/ai-sheet-cache.md) |

#### Current formula limitations

These are real and will bite immediately. Each is tracked in [Sheet Parity Plan](./sheet-parity-plan.md).

| Limitation | Example | Result today |
|---|---|---|
| Cross-worksheet recalculation | Edit `Sheet2!A1` when `Sheet1!B1` refers to it | An edit can refresh dependent formulas on other worksheets through the workbook dependency graph. Recalculation is subject to the dependent-cell and memory limits |
| Recalculation capped at 1,000 dependent cells | a large model | The edit is applied. Cells past the cap keep their previous value, are listed in `recalc.skipped` as `cap` or `cycle`, and are shown in a warning strip above the grid — the cap never refuses the write |

### Formula auditing

The toolbar's formula-auditing button opens a local-only panel with seven tabs: **Trace**, **Evaluate**, **Watch**, **Errors**, **Circular refs**, **Formula text** and **Dependency map**. It builds a precedent/dependent graph over in-memory cells with cycle detection, and a bounded local evaluator that handles nested calls such as `IF(SUMIF(...))` with a step-by-step trace of sub-expressions and their source offsets. Watch pins cells for refresh; Errors reports cached error values with a local likely cause and suggested fix; Formula text swaps displayed values for their formulas in place; Dependency map lists precedents and dependents. All analysis is labelled local-only: it reads the browser's in-memory cells and makes no server call, so it does not guarantee parity with the server's function evaluator. Server-side graph exposure, evaluator parity and live cross-sheet recalculation are not implemented.

### Charts

| Type | Status |
|------|--------|
| Bar, Line, Pie, Scatter, Area | Partial — charts render as SVG overlays anchored to grid coordinates. Charts with cell references refresh after saved edits, including recalculated values from other worksheets. |

The toolbar's **Advanced charts** button opens a local-only type picker with a live preview. It adds twelve further locally rendered SVG types — waterfall, histogram, Pareto, box and whisker, heatmap, treemap, sunburst, combo (bar with a secondary-axis line), and stacked and clustered column and bar variants — bound to a cell range with minimum/maximum clamping. Trendlines (linear, exponential, moving average), error bars, reference lines, target bands and variance callouts can be overlaid. Colour choices include a colour-blind-safe and a high-contrast palette with contrast checks. Every chart carries alt text and a data-table fallback, and the picker is keyboard accessible with a focus trap and a polite status region. The chart is drawn in the browser and uses fresh worksheet data after saved edits.

Series labels and legend placement are persisted with the chart. A saved `seriesConfig` label is applied when its range matches the series — unqualified and legacy header-inclusive references are accepted, while a label for a mismatched range is ignored — the SVG legend renders the saved label after a cold reload, `legend: "none"` suppresses the legend, and the picker reopens with the saved picker values; an imported `legendPos` is mapped to a placement (`modules-sheet-advanced/31_charting_data.js`, `36_charting_render.js`, `37_charting_picker.js`, `botserver/crates/botsheet/src/storage/chart_read/chart_model.rs`). Both XLSX chart writers prefer the configured series label (falling back to the cell-derived name or name reference) when writing the chart part, and literal series names round-trip through export and re-import (`storage/xlsx_chart_xml.rs`, `storage/xlsx_chart_write_refs.rs`, `storage/xlsx_write_charts.rs`). The advanced browser-only chart types and analysis overlays are not native Excel chart features; PDF/PNG export, server dynamic named ranges and print parity remain limited.

### Filters

| Filter | Status |
|--------|--------|
| Text contains / equals, number range, date range, empty/non-empty, custom formula | Partial — column-header filter menu with distinct-value checkboxes; matching rows survive, others are hidden client-side. Populated columns expose a localized filter control even when the workbook has no table/autofilter, and the toolbar Filter column button opens the same menu for the active cell's column |

### Sort

| Option | Status |
|--------|--------|
| Ascending / descending on a range | Available — column-header sort menu (A→Z / Z→A) and toolbar Sort column button sort a multi-cell selection or the populated region, including workbooks without a table/autofilter. The sort plan is shared between the native handler and the WASM worker (`botserver/crates/botsheet-core/src/sort_plan.rs`, `sort_plan_refs.rs`, `sort-wasm`): moved formulas translate relative row references, cached values and cross-sheet dependents recalculate before the sort commits as one atomic undoable change, and protected targets or ambiguous ranges are refused before mutation. External references are address-based by default (`=B2` keeps reading `B2`); the **Follow moved records** option rewrites supported external single-cell references to the record's destination (`=B2` → `=B3`), preserves quoted literals, quoted sheet names and `$` anchors, leaves a range covering the whole permutation unchanged and refuses partial ranges (`partial-range`). A bounded worker preview reports row moves and formula edits without writing cells |
| Multi-column, custom order | Planned |

### Import / Export

| Format | Import | Export | Notes |
|--------|--------|--------|-------|
| CSV | Available | Available | Exported values are unformatted |
| TSV | Available | Available | — |
| JSON | Available | Available | Internal document shape |
| `.xlsx` | Partial | Partial | Values, formulas, number format codes, cell styles, merged cells, column widths, row heights, frozen panes, hidden rows/columns, defined names, per-sheet protection, tables, autofilter, hyperlinks, images, data validation, conditional formatting (with font/fill fidelity), rich-text runs, comments/notes, print setup, print areas/titles and external links are read. Charts are read and exported with named series (including persisted picker labels); imported legend placement is retained on the chart definition. Pivot tables import into the worksheet model; preserve-and-passthrough save-back retains the original pivot parts, and regenerated packages emit native pivot table and cache parts. Pivot caches preserve typed items and deterministic ordering: text identifiers such as `001` stay text and distinct from text `1` and the number `1`, missing cells stay distinct from empty text, booleans and errors keep their types, and repeated exports are byte-identical (`storage/xlsx_pivots_emit.rs`, `botsheet-core/src/types/pivot_cache.rs`). |
| `.xls` / `.xlsb` | Partial | — | Cell values, typed cells and formulas are read via calamine. `.xls` additionally recovers styles, number formats, merged cells, column widths, row heights, hidden rows/columns, frozen panes, sheet visibility and protection (`storage/import_binary/biff8*.rs`); `.xlsb` recovers number formats, merged cells, column widths, row heights, hidden rows/columns and sheet visibility from the BIFF12 records (`storage/import_binary/xlsb_layout.rs`). Charts, images, comments and other unmodelled features are reported as dropped in the import report. |
| Markdown | — | Available | — |
| PDF | — | Available | Real PDF 1.4 export — one page set per worksheet, repeated header row, `application/pdf` content type |
| ODS | — | Available | Complete ODF package (stored `mimetype`, `content.xml`, manifest); the Export menu offers CSV, XLSX, Markdown, ODS, PDF, HTML and JSON |

> **An export belongs to the workbook that started it.** The workbook id, the filename and the window binding generation are captured when Export is clicked. Switching workbooks while the response is in flight still downloads the original workbook's package under its own name, and a late failure from the first workbook is discarded instead of replacing the second workbook's save notice (`botui/ui/suite/sheet/js/modules-sheet-advanced/12_export.js`).

> **A save receipt belongs to the window that saved.** Docs, Sheet and Slides are HTMX fragments inside one desktop document and each ships an `#officeSaveStatus` region, so the shared notice resolves the host through the saving app's window (`window-body-<app>`) instead of the first host in document order. Saving a workbook with a Docs window also open reports "Saved"/"Written in place" only in the Sheet window; the Docs receipt and status bar keep their own independent state. A reply whose originating window was closed is dropped rather than painted into another office window (`botui/ui/suite/js/office-save-notice.js`).

> **Opening an `.xlsx` from Drive.** The save-back is non-destructive: the original package is held as the source, only the cells an edit changed are rewritten, and the upload is awaited instead of detached (`botserver/crates/botsheet/src/storage/save_back.rs`). A workbook whose source can be patched is written back to the object that was opened; a source that has to be regenerated, such as an `.ods`, goes to a `<name>.gbsheet.xlsx` sibling and the response names the file it wrote (`storage/xlsx_source.rs`). A transport failure keeps the saved model, records a pending-write marker, retries with bounded backoff and answers `502` with a typed code instead of reporting a clean save; `GET /api/sheet/save-status` reports the state (`botserver/crates/botsheet/src/handlers/save_status.rs`). Features Sheet cannot model are not altered by an edit round-trip.

> **Opening an `.xlsb` from Drive.** The server validates the package and uses the bounded BIFF12 reader, including the relationship for each worksheet. The import report lists retained dimensions, hidden axes and other supported data. Reveal a hidden row or column from its neighboring header menu; its stored size and cell values remain intact. Saving writes a `<name>.gbsheet.xlsx` sibling, keeping the original binary workbook unchanged. The XLSX reader also recovers empty merged ranges from their worksheet XML when the general reader omits them.

> **A failed read never overwrites a workbook.** Opening, editing or saving first reads the stored workbook; when that read fails the request is refused with a retryable `503` (`sheet_storage_unavailable`) and nothing is written. Only a genuinely absent id (`404`) may become a fresh draft, so a transient storage failure cannot replace an existing workbook with a blank one (`botserver/crates/botsheet-core/src/state/persistence.rs`, `handlers/crud/handle_save_sheet.rs`, `handlers/cell_ops.rs`). The editor keeps the previously loaded workbook bound and shows the failure with a **Retry** action (`botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js`).

> **An AI answer belongs to the workbook and range that asked for it.** Opening the AI assistant captures the workbook id, worksheet id/index and the selected A1 range; submitting refreshes the cells from the live grid (including unsaved edits) and sends `sheet_id`, `selection` and `active_cell`. If another workbook was opened under the dialog, the request is refused with a close-and-reopen message instead of asking the model about the wrong sheet (`botui/ui/suite/sheet/sheet-inline/01c_ai_request.js`).

> **An AI proposal is previewed, never applied on arrival.** When the answer carries an allowlisted typed action (`sheet.cell.set`, `sheet.formula.set`, `sheet.range.set` or `sheet.cells.set` with values), the result surface shows the bound cell or range as `old → new` with **Apply**, **Discard** and **Undo** controls and writes nothing until Apply. Apply routes each cell through the normal `SheetAPI.updateCell` path and the workbook undo stack; a cell that changed while the preview waited disables Apply and offers **Refresh proposal**. Only an acknowledged write is announced as applied: an offline (queued) or unrecognised reply keeps the proposal pending with a not-saved message (`sheet-cell-update-queued`), and a server-side stale reply asks for a refresh instead of retrying blind. A text-only answer, malformed envelope or unsupported action never writes. The AI answer is excluded from the generic sheet-mutation reload, so receiving it neither reloads the workbook nor discards unsaved cells (`botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js`).

---

## Keyboard Shortcuts

Implemented today:

| Shortcut | Action |
|----------|--------|
| `Enter` | Commit and move down |
| `Tab` | Commit and move right |
| `F2` | Edit the active cell |
| `Arrow` keys | Move the selection |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Ctrl+C` / `Ctrl+V` / `Ctrl+X` | Copy / paste / cut |
| `Ctrl+Alt+V` / `Ctrl+Shift+V` | Paste Special dialog (all, values, formulas or formats) |
| `Ctrl+D` / `Ctrl+R` | Fill down / fill right |
| `Delete` / `Backspace` | Clear the selected range |
| `Ctrl+A` | Select all |
| `Ctrl+Arrow` | Jump to the edge of the data |
| `Ctrl+Home` / `Ctrl+End` | First / last used cell |
| `Ctrl+PageUp` / `Ctrl+PageDown` | Page the viewport |
| `Esc` | Abandon an edit / clear the selection |

Documented but **not yet implemented** — tracked in [Sheet Parity Plan](./sheet-parity-plan.md):

| Shortcut | Action |
|----------|--------|
| `Alt+Enter` | Newline inside a cell |
| `F4` | Cycle `$` anchors in a reference |
| `Ctrl+Space` / `Shift+Space` | Select column / row |
| `Ctrl+click` / `Ctrl+drag` | Multi-range selection (available — see Cells table) |

---

## Sheet via Chat

The examples below show the intended conversational flow. Chat-driven sheet creation depends on the parity work in [Sheet Parity Plan](./sheet-parity-plan.md); treat them as the target experience rather than a description of current behaviour.

### Creating a Sales Report

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Create a sales report</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📊 I've created a new spreadsheet: <strong>Sales Report</strong></p>
      <p>Here's the structure:</p>
      <p>| Month | Revenue | Orders | Avg Order |</p>
      <p>| Jan | $12,400 | 156 | $79.49 |</p>
      <p>| Feb | $15,200 | 189 | $80.42 |</p>
      <p>| Mar | $18,900 | 234 | $80.77 |</p>
      <p>[Open in Sheet] [Edit via Chat]</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
</div>

### Calculating Totals

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Calculate the total revenue</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>🔢 I've added a <strong>SUM</strong> formula to cell B16:</p>
      <p>=SUM(B2:B15)</p>
      <p>Result: <strong>$246,500</strong></p>
      <p>I've also added averages for Orders and Avg Order columns.</p>
      <div class="wa-time">10:30</div>
    </div>
  </div>
</div>

### Generating a Chart

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Create a chart showing revenue by month</p>
      <div class="wa-time">11:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>📈 Chart created: <strong>Monthly Revenue</strong></p>
      <p>Type: Bar chart</p>
      <p>Data range: A1:B15</p>
      <p>[View Chart] [Edit Chart] [Export as PNG]</p>
      <div class="wa-time">11:00</div>
    </div>
  </div>
</div>

---

## API Endpoints

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/sheet/list` | GET | List all spreadsheets |
| `/api/sheet/fixture` | POST | Seed the idempotent Q3 Sales sample workbook into the caller's Drive sheets namespace |
| `/api/sheet/search` | GET | Search spreadsheets |
| `/api/sheet/load` | GET | Load spreadsheet by ID. A shared workbook is read from the owner's namespace only after an explicit collab grant; the caller's role decides read versus write |
| `/api/sheet/save` | POST | Save spreadsheet |
| `/api/sheet/delete` | POST | Delete spreadsheet |
| `/api/sheet/cell` | POST | Update cell value |
| `/api/sheet/cells/batch` | POST | Apply an explicit list of cells as one atomic workbook change (protection, policy, validation, recalculation and persistence) |
| `/api/sheet/scenarios` | GET | List scenarios saved in the workbook JSON (`sheet_id`) |
| `/api/sheet/scenarios/save` | POST | Create or update a saved scenario in the workbook |
| `/api/sheet/scenarios/delete` | POST | Delete a saved scenario from the workbook |
| `/api/sheet/format` | POST | Format cells |
| `/api/sheet/formula` | POST | Evaluate spreadsheet formula |
| `/api/sheet/range` | POST | Get range values |
| `/api/sheet/worksheet-meta` | POST | Update worksheet metadata |
| `/api/sheet/pivot` | POST | Create pivot table |
| `/api/sheet/export` | POST | Export spreadsheet |
| `/api/sheet/share` | POST | Share spreadsheet |
| `/api/sheet/new` | GET | Create new blank spreadsheet |
| `/api/sheet/merge` | POST | Merge cells |
| `/api/sheet/unmerge` | POST | Unmerge cells |
| `/api/sheet/freeze` | POST | Freeze panes |
| `/api/sheet/sort` | POST | Sort range, recalculate dependents and optionally follow moved records (`follow_references`) |
| `/api/sheet/filter` | POST | Filter data |
| `/api/sheet/chart` | POST | Create chart |
| `/api/sheet/chart/update` | POST | Edit a chart in place (type, title, source range) |
| `/api/sheet/chart/position` | POST | Persist a chart move/resize |
| `/api/sheet/conditional-format` | POST | Apply conditional formatting |
| `/api/sheet/data-validation` | POST | Apply data validation rules |
| `/api/sheet/ai` | POST | Query spreadsheet AI assistant |
| `/api/sheet/:id` | GET | Get spreadsheet by ID |
| `/api/sheet/:id/window?range=&sheet=` | GET | Viewport cell window with `If-None-Match`/ETag caching (`304` reuses the cached cells) |
| `/api/sheet/:id/ops?since=N` | GET | Replay oplog entries after sequence `N` (collab reconnect recovery) |
| `/ws/sheet/:sheet_id` | GET | WebSocket for collaborative editing |

### Create Spreadsheet Request

```json
{
    "title": "Sales Report",
    "sheets": [
        {
            "name": "Revenue",
            "rows": 20,
            "columns": 10,
            "data": {
                "A1": "Month",
                "B1": "Revenue",
                "A2": "Jan",
                "B2": 12400
            }
        }
    ]
}
```

### Cell Update Request

```json
{
    "cells": {
        "B16": "=SUM(B2:B15)",
        "C16": "=AVERAGE(C2:C15)"
    }
}
```

### Spreadsheet Response

```json
{
    "id": "sheet-789",
    "title": "Sales Report",
    "sheets": [
        {
            "name": "Revenue",
            "data": [
                ["Month", "Revenue", "Orders"],
                ["Jan", 12400, 156],
                ["Feb", 15200, 189]
            ],
            "charts": [
                {
                    "id": "chart-001",
                    "type": "bar",
                    "title": "Monthly Revenue",
                    "data_range": "A1:B15"
                }
            ]
        }
    ],
    "created_at": "2025-05-15T09:00:00Z",
    "updated_at": "2025-05-15T11:00:00Z"
}
```

---

## Configuration

Current grid size is compiled in; the per-edit recalculation cap is configurable without a rebuild:

| Limit | Current value | Desktop spreadsheets |
|-------|---------------|---------------------|
| Column limit | 16,384 (`XFD`) — virtualised headers, cells and scroll; only the visible column window is rendered | 16,384 (`XFD`) |
| Rows | 1,048,576 (aligned with the desktop standard) | 1,048,576 |
| Recalculated cells per edit | 1,000 by default; `BOTSHEET_MAX_RECALC_CELLS` raises it up to 100,000. Cells past the cap keep their previous value and are listed in `recalc.skipped` | unlimited |

Canvas rendering of the grid remains the open part of [Sheet Parity Plan](./sheet-parity-plan.md) issue 6.

---

## Troubleshooting

### A formula returns `#ERROR!`

Check it against the limitations table above first. `#ERROR!` is what the evaluator returns when a function name is not in the implemented set, or when neither the typed parser nor the legacy dispatcher can evaluate the formula (`formulas/mod.rs:291`). Operator-precedence expressions and nested calls — `=SUM(A1:A3)+1`, `=A1&B1`, `=A1^2` — are evaluated by the typed engine and are not a source of `#ERROR!`. Otherwise:

1. Confirm the formula starts with `=`.
2. Confirm the function name is in the implemented set.
3. Check for a circular reference.

### A number is treated as text

Values typed with thousands separators or currency symbols are stored as text; type the bare number or use a formula to coerce. Formatted display of stored numbers follows the cell's format code.

### Cell formatting is not shown

If a workbook opened from Drive loses its currency/date display, the cell may predate the format engine; re-applying the format from the toolbar refreshes it. Number format codes are applied server-side on load.

### A worksheet cannot be reached

All worksheets are reachable through the tab bar (add/switch/delete/rename). If the tab bar does not render, reload the page; old cached pages predate it. A workbook that fails to open or returns `401`/`403`/`404` renders a localized alert with a Retry action instead of a stale page-level loading banner (`botui/ui/suite/sheet/sheet-inline/01_sidebar_a.js`, `sheet-ux.ftl`).

### Deleting a worksheet

The × on a worksheet tab asks before deleting. The question names the worksheet, states that its cells, notes and formatting are removed permanently and that the other worksheets stay, and labels the destructive action **Delete worksheet**; Cancel keeps its plain label and is the focused default. A delete that fails keeps the worksheet and says what happened: a stale tab asks for a reload, a lost connection reports that nothing was deleted, and any other failure asks to try again (`botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js`, keys `sheet-tab-delete-*` in `botlib/locales/<locale>/sheet-delete.ftl`).

### Import lost part of the file

See the import table above for exactly what is dropped. Charts and pivot tables are recovered from the raw package rather than the grid reader. Preserve-and-passthrough save-back retains unmodelled parts; regenerated packages emit chart parts with named series and native pivot table/cache parts that preserve typed cache items deterministically. Rich-text runs import into the model.

### Chart is not displayed

Charts render as SVG overlays anchored to grid coordinates; after a reload the advanced charting layer draws the persisted chart with its saved series labels and legend placement. A chart whose source range no longer resolves has no data to draw. The exported `.xlsx` still carries the chart part with its named series.

---

## See Also

- [Sheet Parity Plan](./sheet-parity-plan.md) — current gaps and the plan to close them
- [Office fidelity contract](./office-fidelity.md) — what a save preserves, and when a workbook is regenerated
- [Sheets API](../../08-rest-api-tools/sheets-api.md) — endpoint reference
- [Suite Manual](../suite-manual.md) — complete user guide
- [Drive](./drive.md) — file storage for imports
- [Chat App](./chat.md) — create sheets via chat

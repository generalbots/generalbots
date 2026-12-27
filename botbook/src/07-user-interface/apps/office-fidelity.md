# Office Fidelity Contract — DOCX, PPTX, XLSX

> **Not a launcher app.** This is the shared contract for Docs, Sheets and
> Slides, not an app surface in the registry.
<!-- botbook:not-an-app reason="cross-app contract, no catalogue entry" -->

Docs, Sheets and Slides all edit real Office files. This page states the single
contract those three formats share, so "open it, change one word, save it" never
costs the parts the editor does not model — themes, master slides and layouts,
speaker notes, charts, pivot tables, images, comments, conditional formats,
headers and footers, styles, numbering.

The contract is pinned by an offline test,
`bottest/tests/office_fidelity.rs`, which round-trips the attached fixtures
(`Rice_and_Beans_Nutrition.pptx`, `Alex_Rivera_Resume_Futuristic.docx`) and a
synthetic workbook with parts the model cannot re-emit.

## The four rules

| # | Rule | What it means in practice |
|---|------|---------------------------|
| 1 | **Originals are durable** | Every import path — upload, Drive open, chat attachment — stores the source package next to the model (Drive object for documents, the workbook snapshot on the sheet, the deck package beside the slide JSON). Fidelity is a property of the stored file, not of a process cache, so a server restart changes nothing. |
| 2 | **Save patches** | A save writes edits *into* the original package and only the affected OOXML parts change. Text goes to the owning slide/paragraph/cell part; every untouched part stays byte-identical. One rewriter serves all three apps (`botserver/crates/botcore/src/office_zip/`): an entry nobody edited is copied as raw compressed data, so its bytes, compression method, timestamp, unix mode and position in the container survive, and a save with nothing to change returns the original file. |
| 3 | **Export reuses the save path** | The `.docx` / `.pptx` / `.xlsx` export endpoints call the same preserving path as save, so a download cannot lose something a save would have kept. A package that could be patched is written back to the object that was opened (`in_place`); a rebuilt workbook or deck goes to a `<name>.gbsheet.xlsx` / `<name>.gbslides.pptx` sibling and never replaces the source. Either way the response names the file actually written. |
| 4 | **No silent fallback** | When the source package is missing or cannot be patched, the result is an explicit `regenerated` signal (`x-gb-docx-fidelity` on the DOCX export, the plan label on the sheet export) or an error that leaves the original untouched. The suite never quietly ships a rebuilt file. |

## What the save patches, and what it rejects

Rule 2 decides what can be patched; rule 4 decides what happens when it cannot.
An edit the model can express is written into the owning part, and an edit it
cannot express is reported with a message naming the limitation instead of being
dropped:

| Attempt | Result |
|---|---|
| Add or delete a slide, reorder the deck, or retype a paragraph | Patched part by part. A new slide is a fresh `slideN.xml` wired into `presentation.xml`, its relationships and `[Content_Types].xml`; a deleted slide loses its part, its relationships, its notes page and the content-type override; a reorder rewrites the slide list, its relationship part and the content-type map while every slide part keeps its bytes; a retyped paragraph is spliced into the run that changed. Every other part keeps its bytes (`botserver/crates/botslides/src/pptx/surgery.rs`, `botserver/crates/botdocs/src/docx_patch/mod.rs`) |
| Change a run's bold, size, colour, font or paragraph alignment in a deck | Patched in place: only the `a:rPr`/`a:pPr` attributes that changed are spliced, so the text is not rewritten (`botserver/crates/botslides/src/ooxml/format_patch.rs`). A shape whose runs hold the value differently is refused with `FormattingUnsupported` instead of flattened (`pptx/planning.rs`) |
| Add or remove a paragraph in a document | Refused: the package has a different paragraph count than the editor, and matching them by position would corrupt the file, so the save answers `doc_save_fidelity_refused` with `fidelity: model_only` and leaves the opened file untouched. A rebuild happens only when the caller asks for one (`allow_regenerate: true`) and is reported as `regenerated` (`botserver/crates/botdocs/src/storage_save_back.rs`) |
| Replace an image, add a chart, or edit comments/tracked changes through the text model | Not representable in the model, so the original part is kept exactly as it was — the save never rewrites it with a guess |
| Open a `.xls`, `.xlsb` or `.ods` workbook | Kept as a source snapshot but never patched with xlsx parts; save writes a named `<name>.gbsheet.xlsx` sibling and the response says which file was written |
| Patch a package that turns out to be malformed | Error returned to the caller; the original object is not overwritten |

Chat and agent edits go through the same import → patch → save pipeline, so a
bot editing a document cannot produce a fresh file behind your back either.

## Fidelity harness and QA lab (issue #2457)

Issue #2457 proposes a full fidelity lab: a licensed, de-identified corpus of
100+ files per format tagged by feature, a round-trip harness that scores every
feature structurally and visually, a harness-generated coverage matrix and a
PR/nightly dashboard with a diff gallery, a 24-hour importer fuzz run and a
four-browser smoke matrix. **That lab does not exist yet.** This page states the
contract and points at the small regressions that pin it; it reports no
measured fidelity score, and no PASS is claimed for the items marked
"Not implemented".

| #2457 capability | Status today | Evidence |
|---|---|---|
| Reproducible bug template attaching a minimal corpus file and the failing OOXML part | Present | `.github/ISSUE_TEMPLATE/office-fidelity.md` — asks for format/feature tags, a minimal de-identified file with its origin and licence, repro steps and the failing part; it cites #2457 |
| Round-trip regression: import → edit → save → per-part byte comparison | Present, narrow | `bottest/tests/office_fidelity.rs` with DOCX, PPTX and XLSX submodules. The DOCX/PPTX cases use the attached fixtures; the XLSX case builds a synthetic package carrying parts the model cannot re-emit. Each asserts an untouched save is byte-identical, one edit changes exactly one part, and an unpatchable source reports `regenerated`. Fixtures live in `bottest/tests/fixtures/office-fidelity/` (`Alex_Rivera_Resume_Futuristic.docx`, `Rice_and_Beans_Nutrition.pptx`; the directory also holds `Painel_Financeiro_Completo.xlsx`, which this test does not reference) |
| Fuzz targets that exercise the importers | Present, narrow | Detached `fuzz/` cargo-fuzz package with four targets (`jwt_claims`, `webhook_body`, `basic_compile`, `office_import`) and seeds in `fuzz/corpus/office_import/` (`sheet.csv`, `zip-magic.xlsx`); stable fallback `bottest/tests/fuzz_regressions.rs` runs 256 seeded mutations with six tiny office seeds. The office surface asserts only that a byte sequence imports or returns `Err` — a "never panics" fail-closed rule, not a fidelity score |
| Licensed/de-identified corpus of 100+ files per format, tagged by feature | Not implemented | — |
| Structural plus visual (rasterised page diff) round-trip scoring with a per-feature score | Not implemented | — |
| Feature-coverage matrix generated from the harness ("supported / degraded / dropped") | Not implemented — the four rules above are hand-written, not harness output | — |
| Fidelity dashboard on every PR and nightly with thresholds and a diff gallery | Not implemented | — |
| 24-hour importer fuzz run with zero crashes, OOMs or timeouts and resource caps | Not implemented — the deep run is a nightly job with no 24-hour target | `fuzz/README.md` |
| Cross-browser smoke matrix (Chrome, Firefox, Edge, Safari) for open/edit/save/export | Not implemented | — |

The fixtures and fuzz seeds above are small regression artifacts, not the
100+ file corpus #2457 asks for; there is currently no number that says how
faithful a save is, and no gate that stops a fidelity regression in CI.

## Editing and native-save regressions (#4828)

The per-format editing and native-save closures are pinned by deterministic
offline checks; this table maps the committed child work to its evidence.

| Area | Capability | Evidence |
|---|---|---|
| Docs | Explicit page breaks and keep-with-next agree across preview, PDF and server pagination | `botui/ui/suite/docs/modules/78_layout_paginate.js`, `botserver/crates/botdocs/src/pdf/{flow,layout,portable_pagination}.rs`, `botui/ui/suite/docs/docs-layout-pagination-offline.test.js` |
| Docs | A small edit in a virtualized document travels as a `block_patch`; the save/autosave routes apply it under the version gate, and a 409 merge retries with the whole body | `botserver/crates/botdocs/src/handlers_api/save_block_patch.rs`, `semantic/patch.rs`, `storage_save_version.rs`, `botui/ui/suite/docs/modules/{94d_virtual_revision,96_virtual_integration,02a_save_conflict}.js`, `botui/ui/suite/tests/issue_4828_docs_block_patch_save_offline.js` |
| Docs | Tracked insertions/deletions round-trip a DOCX run through native/WASM decisions | `botserver/crates/botdocs/src/docx_fidelity/revisions/`, `handlers_api/docx_revisions.rs`, `botui/ui/suite/docs/modules/59_docx_revisions.js`, `botui/ui/suite/docs/docs-revisions-offline.test.js` |
| Docs | One DOCX body insertion/deletion carries an explicit operation marker and previews through the shared worker without depending on WASM | `botserver/crates/botdocs/src/docx_patch/body.rs`, `docx_patch_package_tests.rs`, `botui/ui/suite/docs/modules/body-edit.js`, `botui/ui/suite/js/office-body-edit-worker.js`, `botui/ui/suite/docs/docs-body-edit-offline.test.js` |
| Docs | Concurrent block-addressed edits rebase by block id while retries reuse one stable operation id | `botserver/crates/botdocs/src/collab_state/{operations,handlers}.rs`, `botui/ui/suite/docs/modules/48_collab_sync.js`, `botui/ui/suite/docs/docs-collab-block-replace-offline.test.js` |
| Sheets | Cell validation is enforced on HTTP, WebSocket and paste writes | `botserver/crates/botsheet/src/handlers/write_validation.rs`, `botsheet-core/src/validation.rs`, `botui/ui/suite/sheet/tests/issue_4834_sheet_validation_offline.js` |
| Sheets | Sort plans translate moved formulas, recalculate dependents and optionally follow moved records atomically | `botserver/crates/botsheet-core/src/{sort_plan,sort_plan_refs}.rs`, `botsheet/src/handlers/data_ops/{sort_apply,sort_filter_tests}.rs`, `botui/ui/suite/sheet/tests/issue_4835_sheet_sort_offline.js` |
| Sheets | Saved scenarios persist in the workbook and apply as one validated atomic cell batch | `botserver/crates/botsheet-core/src/types/scenarios.rs`, `botsheet/src/handlers/{scenarios,cells_batch}.rs`, `botui/ui/suite/tests/issue_4840_sheet_scenarios_offline.js` |
| Sheets | Regenerated XLSX pivot caches keep text IDs distinct from numbers | `botserver/crates/botsheet-core/src/types/pivot_cache.rs`, `botsheet/src/storage/xlsx_pivots_emit.rs`, `storage/xlsx_pivot_cache_tests.rs` |
| Sheets | XLSB import reads row heights, column widths and hidden flags | `botserver/crates/botsheet/src/storage/import_binary/xlsb_layout.rs`, `xlsb_layout/tests.rs` |
| Sheets | Scheduled workbook PDF reports run with ACL checks and duplicate protection | `botserver/crates/botscale-pg/src/worker/sheet_report.rs`, `botserver/crates/botsheet/src/export/pdf_data.rs`, `botui/ui/suite/tests/issue_4841_sheet_scheduled_reports_offline.js` |
| Slides | Moving an imported top-level group preserves child geometry, connectors and timing | `botserver/crates/botooxml/src/{slide_group,slide_group_codec}.rs`, `botserver/crates/botslides/src/pptx/{group_move,issue_4847_tests}.rs`, `botui/ui/suite/slides/slides-group-move-*.js`, `botui/ui/suite/tests/issue_4847_slides_group_move_offline.js` |
| Slides | Inserted native charts persist editable data and append chart parts without rewriting existing chart bytes | `botserver/crates/botslides/src/pptx/{chart_insert,column_chart}.rs`, `issue_4843_tests.rs`, `botui/ui/suite/tests/issue_4843_slides_chart_insert_offline.js` |
| Slides | Linked chart caches and embedded workbook cells save atomically | `botserver/crates/botslides/src/pptx/{chart_binding,chart_workbook}.rs`, `issue_4842_tests.rs`, `botui/ui/suite/tests/issue_4842_slides_chart_binding_offline.js` |
| Slides | Edits across adjacent formatted runs preserve each run's formatting and address explicit UTF-16 ranges | `botserver/crates/botooxml/src/formatted_range.rs`, `botslides/src/ooxml/{run_selection,range_patch}.rs`, `run_selection_tests.rs`, `botui/ui/suite/slides/slides-formatted-range-*.js`, `botui/ui/suite/tests/issue_4845_slides_formatted_range_offline.js` |
| Slides | Inserting a table row outside a merged region preserves every span | `botserver/crates/botslides/src/pptx/table_merged*.rs`, `issue_4846_tests.rs`, `botui/ui/suite/tests/issue_4846_slides_merged_table_offline.js` |
| Slides | Process diagrams persist as editable nodes and glued connectors | `botserver/crates/botslides/src/{diagram.rs,types/diagram.rs}`, `pptx/issue_4850_tests.rs`, `botui/ui/suite/tests/issue_4850_slides_diagram_offline.js` |
| Slides | Named sections stay aligned across Outline, Delivery and the PPTX section list | `botui/ui/suite/slides/modules/{20_outline_shared,23_sections,54_delivery_sections}.js`, `botserver/crates/botslides/src/pptx/order.rs`, `botui/ui/suite/tests/issue_4851_slides_sections_offline.js` |
| Slides | Verified share-link views are read separately from demo analytics | `botserver/crates/botslides/src/handlers/shared_link.rs`, `botui/ui/suite/slides/modules/74_analytics_init.js`, `botui/ui/suite/tests/issue_4853_slides_verified_analytics_offline.js` |
| Slides | PPTX export writes ordered fade effects and the slide transition natively; preserved packages with authored timing rebuild instead of keeping stale timing | `botserver/crates/botslides/src/pptx/timing_export.rs`, `pptx/preserve_export.rs`, `issue_4849_tests.rs`, `botui/ui/suite/tests/issue_4849_slides_pptx_timing_offline.js` |

## See Also

- [Docs](./docs.md) — documents (in test)
- [Sheets](./sheet.md) — spreadsheets, and the [Sheet Parity Plan](./sheet-parity-plan.md)
- [Slides](./slides.md) — presentations (in test)
- [Drive](./drive.md) — where the original packages are stored

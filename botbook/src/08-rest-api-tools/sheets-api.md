# Sheets API 🟡 BETA

> **The HTTP contract behind the Sheet spreadsheet app.** The route list is
> generated from the router — [API / sheet](./generated/api-sheet.md) — and this
> page documents the bodies, answers and addressing rules.

The crate is `botserver/crates/botsheet/` and the route table is
`botserver/crates/botsheet/src/routes.rs:58-186`. The family is mounted only
with the `sheet` feature; every request is wrapped by
`sheet_user_middleware`, which refuses an unverified principal with
`401 {"error": "authentication required"}` (`botserver/src/sheet/user_middleware.rs:17-60`,
`botserver/crates/botsheet/src/auth.rs:94-107`). The single documented exception
is a desktop-local install, whose stable owner id is derived from the
installation (`botserver/src/sheet/user_middleware.rs:23-52`).

> **The generated page over-reports methods.** `scripts/gen_api_reference.py`
> reads each `.route("…", …)` and every verb in the 400 characters that follow
> it (`scripts/gen_api_reference.py:113-116`). Adjacent `.route` calls therefore
> lend their methods to the path above, so the generated page shows `GET` next
> to paths that only accept `POST`. The table in `routes.rs` is authoritative.

## Table of Contents

- [Route families](#route-families)
- [Addressing](#addressing)
- [Document payloads](#document-payloads)
- [Windows and the oplog](#windows-and-the-oplog)
- [Cells](#cells)
  - [Cell validation](#cell-validation)
- [Structure and data operations](#structure-and-data-operations)
- [Comments and notes](#comments-and-notes)
- [Protection](#protection)
- [Named ranges, array formulas and external links](#named-ranges-array-formulas-and-external-links)
- [Import, export and print](#import-export-and-print)
- [AI](#ai)
- [Other data verbs](#other-data-verbs)
- [Collaboration](#collaboration)
- [Errors](#errors)
- [See Also](#see-also)

## Route families

| Family | Routes |
|---|---|
| Documents | `GET list`, `GET search`, `GET load`, `GET :id`, `GET new`, `POST new`, `POST save`, `POST delete`, `POST fixture`, `POST load-from-drive`, `POST share` |
| Windows and oplog | `GET :id/window`, `GET :id/ops` |
| Cells | `POST cell`, `POST cells`, `POST cells/set`, `POST cells/batch`, `POST range`, `POST format`, `POST formula`, `POST worksheet-meta`, `POST resize`, `POST paste` |
| Scenarios | `GET scenarios`, `POST scenarios/save`, `POST scenarios/delete` |
| Worksheets | `POST worksheets/{add,switch,delete,rename}` |
| Structure | `POST merge`, `POST unmerge`, `POST freeze`, `POST sort`, `POST filter`, `POST filter/clear`, `POST table`, `POST table/delete`, `POST tables` |
| Charts | `POST chart`, `POST chart/update`, `POST chart/delete`, `POST chart/position` |
| Validation | `POST conditional-format`, `POST data-validation`, `POST validate-cell`, `POST note` |
| Comments | `POST comment`, `POST comment/{reply,resolve,delete}`, `POST comments` |
| Protection | `POST protect`, `POST unprotect`, `POST lock-cells` |
| Named ranges and array formulas | `POST named-range`, `POST named-range/update`, `POST named-range/delete`, `GET named-ranges`, `GET named-ranges/export`, `POST named-ranges/import`, `POST array-formula`, `POST array-formula/delete` |
| External workbook links | `POST external-link`, `POST external-link/{refresh,remove}`, `GET external-links` |
| AI | `POST ai`, `POST ai/evaluate-prompt`, `POST ai/batch-evaluate` |
| Data | `POST import`, `POST export`, `POST print-preview`, `POST find-replace`, `POST pivot`, `POST cash-flow` |
| Collaboration | `GET :id/collaborators`, `GET :id/{presence,typing,selections}`, `GET mentions/:user_id`, `GET /ws/sheet/:sheet_id` |

## Addressing

There are two address styles and they are not interchangeable:

- **Zero-based `row` / `col` integers** are the stored model and the body of
  every write: `CellUpdateRequest`, `FormatRequest` (when `range` is absent),
  `MergeCellsRequest`, `FreezePanesRequest`, `SortRequest`, `FilterRequest`,
  `ConditionalFormatRequest`, `DataValidationRequest`, `AddNoteRequest`,
  `AddCommentRequest`, `ProtectSheetRequest`, `LockCellsRequest`, named ranges,
  array formulas and tables.
- **A1 strings** are accepted only as the optional toolbar shorthand `range` on
  `format`, `conditional-format`, `data-validation` and `SetCellsRequest`, and
  in the `data_range`/`label_range` of a chart. `bounds_from_request` parses it
  (`botserver/crates/botsheet-core/src/types/requests/data.rs:42-50`).

The grid rejects a write outside `row < 1_048_576` and `col < 16_384`
(`MAX_ROWS`/`MAX_COLS` in `botserver/crates/botsheet/src/handlers/cell_ops.rs:30-31`).
There is no `sheet_tab` field and no `cell: "A1"` field anywhere in the DTOs;
the worksheet is selected by `worksheet_index`, which is **required** on the
cell-level requests (a missing field is a `400`).

## Document payloads

`Spreadsheet` (`botserver/crates/botsheet-core/src/types/core.rs:146-180`) is
`{id, name, owner_id, worksheets[], created_at, updated_at, named_ranges?,
external_links?, source_bucket?, source_path?, source_bytes?, acl}`.
`SpreadsheetMetadata` (`core.rs:419-430`) is the listing row: `{id, name,
owner_id, created_at, updated_at, worksheet_count, acl}`.

| Route | Body / query | Answer |
|---|---|---|
| `GET /api/sheet/list` | — | bare array of `SpreadsheetMetadata` |
| `GET /api/sheet/search?q=<text>` | `q` optional | bare array, title substring |
| `GET /api/sheet/load?id=<id>` | `id` required | `Spreadsheet`; `400` without id, `404` unknown (`code: "sheet_not_found"`) |
| `GET /api/sheet/:id` | path | `Spreadsheet` read through the session |
| `GET /api/sheet/new` | — | a new unsaved `Spreadsheet` |
| `POST /api/sheet/new` | `CreateSheetRequest` | the created and persisted `Spreadsheet` |
| `POST /api/sheet/delete` | `{"id": "…"}` | `SaveResponse`; `404` with `code: "sheet_not_found"` |
| `POST /api/sheet/save` | `SaveRequest` | `SaveResponse` |
| `POST /api/sheet/fixture` | — | `FixtureSeedOutcome` for the idempotent **Q3 Sales** sample workbook |

`POST /api/sheet/fixture` seeds a deterministic Q3 Sales workbook into the
authenticated caller's own Drive `sheets/` namespace. The workbook id derives
from the caller id and fixture version, so rerunning the seed leaves the stored
bookmark, formulas and edits untouched (`created: false`). Its two worksheets,
SUM/AVERAGE formulas, chart, table/autofilter, filter and list validation are
translated for the caller's `Accept-Language` locale (`en`, `it`, `ru`,
`pt-BR`, `es`, `fr`, `de`, `ja`, `ko`, `zh-CN`) while stored formulas remain
invariant; the workbook contains synthetic data and no outbound links or PII.
The answer carries `{fixture, id, name, created, worksheets, charts,
validations, tables}`; a missing identity is `401 sheet_unauthenticated` and a
missing Drive or write failure is `503 sheet_fixture_failed`.

`CreateSheetRequest` is `{title?, rows?, styles?, formats?, merge?, conditional?}`
where `rows` is a JSON array of arrays (`handlers/create.rs:23-45`).

`SaveRequest` is `{id?, name?, worksheets[], action?}`
(`types/requests/document.rs:8-24`). `action: "rename"` requires `id` and `name`
and only renames the session. An empty `worksheets` array flushes the live
session, or creates the draft the client already holds, instead of replacing
the body with an empty one (`handlers/crud/handle_save_sheet.rs:5-130`). The
answer is `{id, success, message?}` — there is no `saved`, `path` or
`size_bytes` field.

`POST /api/sheet/load-from-drive` accepts `{bucket?, path}`. The bucket is a
request, not an authority: it is resolved against the caller's tenant and a
foreign bucket answers `403`; the path must be under the caller's own
namespace (`handlers/crud.rs:141-230`). The file must be `.xlsx`, `.xls`,
`.xlsb`, `.ods`, `.csv` or `.tsv`; a ZIP signature is treated as `.xlsx` even
when the name lies.

`POST /api/sheet/share` accepts `{sheet_id, email, permission, user_id?}` and
writes one grant into the workbook `acl`, keyed by `user_id` when present and by
`email` otherwise. Only the owner may share; an unsaved workbook answers
`409 {"code": "sheet_not_saved"}` and a non-owner `403`
(`handlers/crud/handle_save_sheet.rs:325-380`).

## Windows and the oplog

`GET /api/sheet/:id/window?range=A1:Z200&sheet=0` returns only the requested
rectangle — `{id, worksheet, worksheet_name, range, version, cells}` — with an
`ETag`; a matching `If-None-Match` answers `304`. The range must be A1:Z-style
and within the window limits (`handlers/window.rs:184-292`).

`GET /api/sheet/:id/ops?since=<n>` returns `{version, ops}` so a reconnecting
client can replay the operations it missed; `since=0` returns all of them
(`handlers/crud/handle_save_sheet.rs:280-305`). Mutations take the session's
write lock, and the version counter is what the grid compares against. Cell
writes accept an optional `since` version cursor; a write based on an older
cell version is rejected with `409 code: "sheet_write_stale"` and a `conflict`
body instead of overwriting silently, and the collaboration socket supplies the
same ordering for concurrent editors.

## Cells

| Route | Body | Answer |
|---|---|---|
| `POST /api/sheet/cell` | `CellUpdateRequest` | `SaveResponse` |
| `POST /api/sheet/cells`, `/cells/set` | `SetCellsRequest` | `SaveResponse` |
| `POST /api/sheet/cells/batch` | `BatchCellsRequest` | `CellUpdateResponse` |
| `POST /api/sheet/range` | `RangeRequest` | `RangeResponse` |
| `POST /api/sheet/format` | `FormatRequest` | `SaveResponse` |
| `POST /api/sheet/formula` | `FormulaRequest` | `{value, error?}` |
| `POST /api/sheet/worksheet-meta` | `RangeRequest` | `{total_rows, total_cols, name, frozen_rows, frozen_cols}` |
| `POST /api/sheet/resize` | `ResizeRequest` | `SaveResponse` |
| `POST /api/sheet/paste` | `PasteRequest` | `SaveResponse` |

`CellUpdateRequest` is `{sheet_id, worksheet_index, row, col, value}` where
`value` is a **string**; a value starting with `=` is evaluated and stored with
its typed result (`handlers/cell_ops.rs:118-200`). An edit preflights the
dependent-formula cascade and refuses with `400 "Recalculation refused: …"` when
the workbook tier's memory budget would be exceeded
(`handlers/cell_ops.rs:41-97`). A protected worksheet rejects edits whose
cells are locked (`handlers/cell_ops.rs:100-116`).

`SetCellsRequest` is `{sheet_id, worksheet_index?, range, values?, styles?,
formats?, merge?, conditional?}`; `sheet_id` also accepts the aliases `id` and
`file_id` (`handlers/create.rs:47-70`). It writes the block at `range` and can
merge or style it in the same call.

`FormatRequest` is `{sheet_id, worksheet_index?, start_row, start_col, end_row,
end_col, style, range?, format?}` where `style` is a `CellStyle`
(`font_family, font_size, font_weight, font_style, text_decoration, color,
background, text_align, vertical_align, border`, `core.rs:298-325`).
`format` is a free-form number-format string such as `"0.00"`.

`FormulaRequest` is `{sheet_id, worksheet_index, formula}` and answers
`{"value": "…", "error": "…"?}`; it evaluates without writing the cell.
`RangeResponse` is `{cells: {"row,col": CellData}, total_rows, total_cols,
range_start, range_end}`.

`RangeRequest` carries zero-based indexes. `POST /api/sheet/range` serves at
most 1,000 rows × 256 columns per request; a larger, inverted or out-of-grid
rectangle is refused with `400` and an `error` naming the requested rectangle
before the worksheet map is walked (`handlers/cell_structure.rs:222-242`,
`handlers/window.rs:90-98`). The grid asks only for the visible window plus a
five-row overscan. `total_rows` and `total_cols` are the last used indexes of
the worksheet, served from a per-session cache keyed by the session, the
worksheet and the session revision plus workbook timestamp, so an unchanged
viewport does not rescan every cell (`handlers/range_bounds.rs:50-106`).

`PasteRequest` is `{sheet_id, worksheet_index, start_row, start_col, html,
mode}` where `mode` is `"all"`, `"values"`, `"formulas"` or `"formats"`, or an
independent combination such as `"values+formats"`; unknown modes are refused
with `400`. `html` is the clipboard's HTML table and may carry
`data-formula`, `data-format` and inline `style` attributes (including
`mso-number-format`). Values mode pastes displayed values without formulas and
preserves destination formatting; formulas mode pastes formulas/values without
source formatting; formats mode replaces styles and number formats while
preserving existing values and formulas (`handlers/paste.rs`,
`handlers/paste_html.rs`). Value and formula modes validate the whole block
before writing any cell, so one invalid cell refuses the entire paste;
`"formats"` changes no values and skips value validation. Tables are created and
deleted with `TableRequest` `{sheet_id, worksheet_index, start_row, start_col,
end_row, end_col, name?}`; `GET`-style listing is `POST /api/sheet/tables` with
the same body and answers the workbook's tables.

`BatchCellsRequest` is `{sheet_id, worksheet_index?, cells: [{row?, col?, ref?,
value, formula?, text?}], since?}`. Each cell names `row`/`col` or an A1 `ref`
(zero-based coordinates win when both are sent); `since` is the optional sheet
version cursor. The whole batch is validated against protection, enterprise
policy and cell rules, preflighted for recalculation and checked against the
cursor before any cell changes. A refused cell rejects the entire batch with
no partial write, one `success: false` body, and a stale cursor answers `409
code: "sheet_write_stale"` with `conflict`. Accepted cells take one sheet
sequence, one undo group, one recalculation and one persistence pass; the
same `seq` is broadcast to collaborators and replayed as a `cells_batch` op.

Saved what-if scenarios live in the workbook JSON under the `scenarios` key
next to `settings` and `policy`:

| Route | Body / query | Answer |
|---|---|---|
| `GET /api/sheet/scenarios?sheet_id=<id>` | `sheet_id` (aliases `id`, `file_id`) | `{success, sheet_id, scenarios[]}` |
| `POST /api/sheet/scenarios/save` | `{sheet_id, scenario: {id?, name, description?, values: [{ref, value}]}}` | `{success, sheet_id, scenarios[]}` |
| `POST /api/sheet/scenarios/delete` | `{sheet_id, scenario_id}` | `{success, sheet_id, scenarios[]}` |

The server trims names/descriptions, normalizes A1 refs to uppercase, rejects
duplicate names or refs, caps a scenario at 500 cells and 32,767 characters per
value and a workbook at 100 scenarios. Deleting an unknown id is idempotent;
an unsaved `current` draft has no shared list and the browser keeps those
scenarios local.

### Cell validation

`POST /api/sheet/data-validation` stores a `ValidationRule` for every cell in
the requested range and answers `SaveResponse` (`{"success": true, "message":
"Data validation applied"}`). `validation_type` (request alias `kind`) accepts
`any`/`none`, `list`, `number`/`decimal`, `integer`/`whole`, `date` and
`text_length`/`textlength`; `operator` accepts `any`, `between`, `notBetween`
and the comparison symbols/names; `value1`/`value2`, `allowed_values` (request
alias `values` as comma-separated text) and `error_message` complete the rule.
`allow_blank` defaults to `false` and `advisory` defaults to `false`
(`types/core.rs:352`, `validation.rs`).

`POST /api/sheet/validate-cell` is a read-only preflight for one
`ValidateCellRequest` `{sheet_id, worksheet_index, row, col, value}` and
answers `ValidationResult` `{valid, error_message?, status?, reason?,
unresolved?, advisory?}` where `status` is `accepted`, `rejected` or
`unresolved`. A formula is evaluated against the current workbook before
checking. An advisory violation answers `valid: false` with `advisory: true`.

Write enforcement is shared by `POST /api/sheet/cell`, `/cells`,
`/cells/set`, `/cells/batch`, `/paste` (value modes), `/find-replace`,
WebSocket cell edits and `offline_replay` (`handlers/write_validation.rs`). Validation runs under the
worksheet write guard after access, protection and enterprise-policy checks,
against the worksheet's current rules; formula results are evaluated against
the proposed workbook state first. A refused block, paste, find-and-replace or
offline replay rejects the entire batch before any cell, sequence, history,
register or peer mutation. The browser preflight shares the evaluator and blocks
obviously invalid batches before optimistic changes, but it never replaces the
server check: a rule changed after a preflight still refuses the write at the
server (`handlers/validation_enforcement_tests.rs`,
`collaboration/validation_write_tests.rs`,
`botui/ui/suite/sheet/tests/issue_4834_sheet_validation_offline.js`).

A blocking violation answers HTTP `422` with this structured body (the same
shape is sent on the WebSocket as a `cell_refusal` frame):

```json
{
  "success": false,
  "error": "Invalid value",
  "message": "Invalid value",
  "code": "sheet_validation_failed",
  "reason": "not_in_list",
  "worksheet": "Rules",
  "worksheet_index": 1,
  "row": 1,
  "col": 1,
  "address": "B2",
  "advisory": false,
  "unresolved": false,
  "violations": [
    {
      "reason": "not_in_list",
      "message": "Invalid value",
      "worksheet": "Rules",
      "worksheet_index": 1,
      "row": 1,
      "col": 1,
      "address": "B2",
      "advisory": false,
      "unresolved": false,
      "code": "sheet_validation_failed"
    }
  ],
  "sheet_id": "sheet-1"
}
```

`code` is `sheet_validation_failed` for a rejected value and
`sheet_validation_unresolved` when the rule cannot be evaluated; unresolved
rules never pass automatically. Top-level fields describe the first violation;
`violations` lists all blocking violations up to 64. Rejected reasons are
`not_in_list`, `blank_not_allowed`, `not_a_number`, `not_an_integer`,
`not_a_date` and `out_of_range`; unresolved reasons are
`unsupported_rule_kind`, `list_unresolved` (dynamic or missing literal list),
`invalid_operator`, `missing_bound` and `invalid_bound`. Advisory rejections do
not block writes: `validate-cell` reports them with `valid: false` and
`advisory: true`.

On the WebSocket a refused edit returns a targeted `cell_refusal` frame to the
writer whose `value` is the last committed cell value and whose `content` is a
JSON string carrying the refusal fields above (including `sheet_id`); no
sequence is reserved and no peer frame is broadcast. An `offline_replay` refusal
is a `msg_type: "refused"` reply with `code`, `message`, `worksheet`,
`worksheet_index`, `row`, `col`, `address`, `reason` and `current_value`, and
leaves the register, undo history, sequence log and cells untouched
(`collaboration/socket_edit.rs`, `collaboration/offline_dispatch.rs`).

## Structure and data operations

| Route | Body |
|---|---|
| `POST /api/sheet/merge` / `unmerge` | `MergeCellsRequest` `{sheet_id, worksheet_index, start_row, start_col, end_row, end_col}` |
| `POST /api/sheet/freeze` | `FreezePanesRequest` `{sheet_id, worksheet_index, frozen_rows, frozen_cols}` |
| `POST /api/sheet/sort` | `SortRequest` `{sheet_id, worksheet_index, start_row, start_col, end_row, end_col, sort_col, ascending, follow_references?}` |
| `POST /api/sheet/filter` | `FilterRequest` `{sheet_id, worksheet_index, col, filter_type, values[], condition?, value1?, value2?}` |
| `POST /api/sheet/filter/clear` | `ClearFilterRequest` `{sheet_id, worksheet_index, col?}` |
| `POST /api/sheet/chart` | `ChartRequest` `{sheet_id, worksheet_index?, chart_type, data_range, label_range?, title?, position?, anchor?}` |
| `POST /api/sheet/chart/update` | `UpdateChartRequest` (all edit fields optional) |
| `POST /api/sheet/chart/delete` | `{sheet_id, worksheet_index, chart_id}` |
| `POST /api/sheet/chart/position` | `MoveChartRequest` `{sheet_id, worksheet_index?, chart_id, position}` |
| `POST /api/sheet/conditional-format` | `ConditionalFormatRequest` |
| `POST /api/sheet/data-validation` | `DataValidationRequest` |
| `POST /api/sheet/validate-cell` | `ValidateCellRequest` `{sheet_id, worksheet_index, row, col, value}` |
| `POST /api/sheet/note` | `AddNoteRequest` `{sheet_id, worksheet_index, row, col, note}` |

A sort plan is shared by the native handler and the WASM/worker planner
(`botsheet-core/src/sort_plan.rs`). Sorting moves the requested rectangle only,
translates relative row references inside moved formulas, recalculates workbook
dependents (including other worksheets) and records one undoable group.
`follow_references` defaults to `false`, which keeps external references
address-based (`=B2` keeps reading `B2`); `true` rewrites external single-cell
references to the destination of the moved record (`=B2` → `=B3`), preserves
quoted literals and sheet names, leaves a range covering the whole permutation
unchanged and refuses a partially overlapping range with `400`
`code: "partial-range"` before mutating cells. Protected targets are refused
before mutation as well; invalid rectangles answer `invalid-range` and a sort
column outside the selection answers `sort-column-outside-range`.

A chart position is `{row, col, width, height}`; the toolbar may send `anchor`
(`"B5"`) instead and the handler derives the position
(`types/requests/charts.rs:8-30`). `ConditionalFormatRequest` uses
`{sheet_id, worksheet_index?, start_row, start_col, end_row, end_col, range?,
rule_type, condition, style, value?, bg_color?}` — the fields are
`rule_type`/`condition`/`style`, not an array of `rules[]`. A data-validation
rule is `{validation_type, range?, values?, operator?, value1?, value2?,
allowed_values?, allow_blank?, advisory?, error_message?}`; `kind` and `values`
are toolbar aliases (`types/requests/conditional.rs:8-70`). See
[Cell validation](#cell-validation) for the refusal and preflight contract.

## Comments and notes

Bodies are cell-addressed and every mutation answers `SaveResponse`:

| Route | Body |
|---|---|
| `POST /api/sheet/comment` | `{sheet_id, worksheet_index, row, col, content}` |
| `POST /api/sheet/comment/reply` | `{sheet_id, worksheet_index, row, col, comment_id, content}` |
| `POST /api/sheet/comment/resolve` | `{sheet_id, worksheet_index, row, col, comment_id, resolved}` |
| `POST /api/sheet/comment/delete` | `{sheet_id, worksheet_index, row, col, comment_id}` |
| `POST /api/sheet/comments` | `{sheet_id, worksheet_index}` → `{comments: [{row, col, comment}]}` |

A `CellComment` is `{id, author_id, author_name, content, created_at,
updated_at, replies[], resolved}` (`core.rs:34-51`).

## Protection

`POST /api/sheet/protect` takes `ProtectSheetRequest`
`{sheet_id, worksheet_index, protection: SheetProtection, password?}`;
`unprotect` takes `{sheet_id, worksheet_index, password?}`; `lock-cells` takes
`{sheet_id, worksheet_index, start_row, start_col, end_row, end_col, locked}`
(`types/requests/protection.rs`). `SheetProtection` carries `protected`,
`password_hash?`, `locked_cells[]` and the `allow_*` switches
(`core.rs:57-88`). There is no per-user `allowed_users` list: the grant model
lives on the workbook `acl`, not on the protection object.

## Named ranges, array formulas and external links

| Route | Body / query |
|---|---|
| `POST /api/sheet/named-range` | `CreateNamedRangeRequest` `{sheet_id, name, scope, worksheet_index?, start_row, start_col, end_row, end_col, comment?}` |
| `POST /api/sheet/named-range/update` | `{sheet_id, range_id, name?, start_row?, …}` |
| `POST /api/sheet/named-range/delete` | `{sheet_id, range_id?, name?}` |
| `GET /api/sheet/named-ranges?sheet_id=<id>` | → `{ranges: [NamedRange]}` |
| `GET /api/sheet/named-ranges/export?sheet_id=<id>` | → `{csv}` |
| `POST /api/sheet/named-ranges/import?sheet_id=<id>` | CSV body → `{added, updated, errors[], entries[]}` |
| `POST /api/sheet/array-formula` | `{sheet_id, worksheet_index, formula, start_row, start_col, end_row, end_col}` |
| `POST /api/sheet/array-formula/delete` | `{sheet_id, worksheet_index, array_formula_id}` |

`/api/sheet/external-link*` is an **external workbook link** — a stored
reference to another file (`source_path`, `link_type`, `target_sheet?`,
`target_range?`), not a public share URL. The body is
`{sheet_id, source_path, link_type, target_sheet?, target_range?}`; refresh and
remove take `{sheet_id, link_id}`; the listing is
`GET /api/sheet/external-links?sheet_id=<id>` → `{links: [ExternalLink]}`.
`refresh` only stamps `last_updated` and sets `status: "refreshed"` — it does
not re-read cells from the source. There is no
`DELETE /api/sheet/external-link/:id` route and no password, expiry or
access-count field (`types/requests/external_links.rs`, `core.rs:92-105`,
`handlers/advanced.rs:291-336`).

## Import, export and print

`POST /api/sheet/export` takes `{id, format, orientation?, scale?}` and streams
the file; it does not return a `download_url`. Supported `format` values:
`csv` (`text/csv`), `xlsx` (Excel package, plus `x-gb-xlsx-fidelity` headers),
`json`, `html`, `ods`, `md`/`markdown` and `pdf`. Any other value is
`400 "Unsupported format"` (`handlers/export_import.rs:55-166`).
`orientation` and `scale` are read for the print preview and ignored by the
data exporters.

`POST /api/sheet/import` accepts either `multipart/form-data` with one `file`
field or `application/json` naming a Drive `path`. The format is detected from
the bytes and the name: `.xlsx`/`.xlsm`, `.xls`, `.xlsb`, `.ods`, `.csv`,
`.tsv`; anything else is `400 "Unsupported format"`. Macro parts are stripped
before parsing and reported in a `notices` array on the returned `Spreadsheet`
(`handlers/export_import.rs:244-430`).

`POST /api/sheet/print-preview` takes the same `ExportRequest` and answers an
HTML modal with the PDF embedded as a data URL, because the export route streams
bytes that HTMX cannot render (`handlers/export_import.rs:169-243`).

## AI

`POST /api/sheet/ai` takes `SheetAiRequest` `{command, selection?, active_cell?,
sheet_id?}` and answers `{response, action?, data?}`. The endpoint does not
mutate the workbook: a requested change comes back as a typed verb in `action`
with its arguments in `data`, for the caller to execute. Allowed verbs are
registered in
`botserver/src/apps/commands/app_commands_extra/table/docs_and_sheet_crud.rs`
(`sheet.cell.set`, `sheet.cells.set`, `sheet.range.set`, `sheet.formula.set`,
`sheet.format.apply`, `sheet.merge`, `sheet.unmerge`, `sheet.sort`,
`sheet.filter.apply`, `sheet.chart.create`, `sheet.pivot.create`); a verb outside
that list is stripped. With no provider configured the answer is
`503 {"error": "ai_unavailable", "reason": "not_configured"}` and
`provider_error` when the call fails (`handlers/ai.rs`).

`POST /api/sheet/ai/evaluate-prompt` and `POST /api/sheet/ai/batch-evaluate`
share the same configuration (`BOT_AI_PROMPT_URL`, optional
`BOT_AI_PROMPT_MODEL`, default `default`) and answer the evaluation types from
`botserver/crates/botsheet-core/src/types/requests_feature.rs`.

## Other data verbs

`POST /api/sheet/find-replace` takes `{sheet_id, worksheet_index?, find,
replace, match_case}` and answers an HTML result. Replacements are validated as
one batch, so a refused replacement leaves the worksheet untouched
(`handlers/find_replace.rs`).

`POST /api/sheet/pivot` accepts `sheet_id`, `worksheet_index`/`worksheet_name`
(required to select the source once a workbook has more than one worksheet; a
stale name answers `409 pivot_source_changed`), `source_range`, `rows`, `cols`,
`values` (strings, arrays or objects; `agg` defaults to `SUM`) and `filter`, plus
`mode` `preview`, `insert`, `update`, `refresh` or `delete` with optional
`pivot_id`, `name`, `destination`, `definition`, `row_fields`, `col_fields`,
`filters`, `preserve_formatting` and `source_version`
(`types/requests_feature.rs:125`). Preview is read-only and answers
`{preview: true, persisted: false, result, ...}`; insert/update/refresh persist
the worksheet result and native pivot definition and answer `{pivot_id,
pivot_name, worksheet_index, worksheet_name, location, destination,
save_outcome, persisted: true, result, ...}`, while `delete` removes the saved
pivot and answers `save_outcome: "deleted"` (`handlers/pivot/mod.rs`).
Exported XLSX pivot parts carry typed cache items in deterministic order: text
`001` stays text and distinct from text `1` and numeric `1`, missing cells stay
distinct from empty text, booleans and errors keep their types, duplicate
values share one first-seen per-field item, and repeated exports are
byte-identical; unresolved indexes, duplicate shared items, blanks in the
shared dictionary and non-finite numbers are rejected before XML
(`botsheet-core/src/types/pivot_cache.rs`, `storage/xlsx_pivots_emit.rs`).
`POST /api/sheet/cash-flow` builds and persists a forecast workbook from a
`CashFlowRequest` and answers the created `Spreadsheet`
(`handlers/cash_flow.rs:287-312`).

## Collaboration

`GET /api/sheet/:id/collaborators` and the `presence`, `typing`, `selections`
and `mentions/:user_id` routes answer collaboration state; the live channel is
`/ws/sheet/:sheet_id` (`routes.rs:184-185`). Frames are `CollabMessage` —
`msg_type, doc_id, user_id, user_name, user_color` plus optional position,
length, content and formatting fields. The generated
[WebSocket protocol](../07-user-interface/ws-protocol.md) owns the frame
catalogue. A refused cell write is addressed to the writer as `cell_refusal`
with the structured validation refusal in `content` and the last committed
value in `value`; `offline_replay` refusals answer `msg_type: "refused"` (see
[Cell validation](#cell-validation)).

## Errors

| Status | Cause |
|---|---|
| `400` | Missing `id`/`sheet_id`, invalid worksheet index, out-of-grid cell, invalid window range, recalculation budget refused, unsupported export format |
| `401` | No verified principal |
| `403` | ACL denies the write (`code: "sheet_acl_denied"`), non-owner share, foreign Drive bucket |
| `404` | Workbook not found (`code: "sheet_not_found"` in the delete path) |
| `409` | Share before save (`code: "sheet_not_saved"`), stale pivot source (`pivot_source_changed`) |
| `422` | Cell validation refused (`sheet_validation_failed` or `sheet_validation_unresolved` with worksheet/address/violations) |
| `413`/`429`/`507` | Admission gate refuses an oversized or over-budget save/export/import |
| `503` | Drive unavailable for `load-from-drive`, or AI not configured |

## See Also

- [API / sheet](./generated/api-sheet.md) — generated route inventory
- [Sheet — Spreadsheets](../07-user-interface/apps/sheet.md) — user-facing feature reference
- [Sheet parity plan](../07-user-interface/apps/sheet-parity-plan.md) — known gaps
- [Files API](files-api.md) — Drive storage

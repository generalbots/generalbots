# Sheets API

The Sheet application exposes authenticated REST endpoints under `/api/sheet`.
Every handler resolves the signed-in user from the session (Bearer token, query
token or the HttpOnly `gb-access-token` cookie) and scope-checks the workbook
before reading or writing. Errors use a stable `code` field; a missing or
inaccessible workbook answers `404` with `sheet_not_found`.

## Fixture seed

`POST /api/sheet/fixture` seeds the deterministic, localized Q3 Sales sample
workbook in the caller's own Drive sheet namespace. The response body is a
`FixtureSeedOutcome` JSON object:

```json
{
  "fixture": "sheet-mvp-v1",
  "id": "<deterministic-workbook-uuid>",
  "name": "Q3 Sales",
  "created": true,
  "worksheets": 2,
  "charts": 1,
  "validations": 3,
  "tables": 1
}
```

The seed is idempotent: rerunning it returns the same `id` with
`"created": false` and never overwrites operator edits. Localized copy is
selected from the standard `Accept-Language` header (for example `pt-BR`,
`es`, `fr`, `de`, `it`, `ru`, `ja`, `ko`, `zh-CN`, with English fallback).
If the Drive working copy cannot be written the route answers `503` with code
`sheet_fixture_failed`.

## Open from Drive

`POST /api/sheet/load-from-drive` accepts `{ "bucket": "...", "path": "..." }`
where the bucket is validated against the caller's tenant and the path must be
owned by the caller.

- Small XLSX/XLSM workbooks import the complete workbook and answer `200`.
  Formulas, charts, validation, tables and the retained source package are
  preserved for save-back and export.
- Oversized workbooks — including narrow 50,000-row sheets below the hard
  import cap — answer `206 Partial Content` with a bounded first viewport
  (60 rows by 32 columns). The response carries `first_viewport` metadata
  (`worksheet`, `range`, `truncated`, `pending`, `status`, `rows_examined`,
  `cells_examined`, `shared_strings_examined` and
  `continuation.next_row`/`continuation.next_col`). Cell keys are `"row,col"`
  in 0-based coordinates; the full package stays server-side in the preview
  session and is never shipped as base64 JSON.
- Later rectangles and deep jumps are read with
  `GET /api/sheet/:id/window?range=A1:Z200&sheet=0`. The window reader skips
  earlier rows without materialising them, caps a window at 1,000 rows by 256
  columns and reports the same truthful `truncated`/`continuation` markers.
- A bounded preview refuses `/api/sheet/save` and `/api/sheet/export` with
  `409` and code `sheet_preview_incomplete` instead of persisting or exporting
  a partial workbook. Small workbooks such as the formula-control fixture keep
  the full import path, preserve formulas across import/export and do not take
  the preview route.

## Related routes

`GET /api/sheet/load?id=<uuid>` returns the bound workbook (or its bounded
preview window), `GET /api/sheet/:id/version` returns the live version/ETag,
and `GET /api/sheet/:id/ops` replays collaboration operations. Range reads use
`POST /api/sheet/range` for small selections, while `/window` is the bounded
viewport path for large sheets. Workbook policy endpoints live under
`/api/sheet/policy`.

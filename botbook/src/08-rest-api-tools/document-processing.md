# Document Processing API 🟡 BETA

> **The OCR and layout surface for scanned documents.** `botvision` reads a PDF
> or a still image into ordered blocks, tables, formulas and a flattened text
> that the knowledge base and Drive search can index. The route list is
> generated from the router — [API / vision](./generated/api-vision.md) — and
> this page explains the body, the answer, the limits and the paths that consume
> a layout.

The previous version of this page described a document service at
`/api/documents` (`upload`, `process`, `process/{id}/status`, `summarize`,
`entities`, `convert`, `search`, `split`, `merge`, `batch`, webhooks and
per-user quotas). None of those routes exists: `api/documents` appears once in
the tree, as a fixture in the compliance classifier's own tests
(`botserver/crates/botcompliance/src/sop_middleware/categorize_tests.rs:52`),
never as a router. The JSON samples on that page were invented and are removed.

## Table of Contents

- [Where it runs](#where-it-runs)
- [Authentication and tenant](#authentication-and-tenant)
- [The four layout routes](#the-four-layout-routes)
- [Submit body](#submit-body)
- [Parse options](#parse-options)
- [What the parser reads](#what-the-parser-reads)
- [The answer (`DocumentLayout`)](#the-answer-documentlayout)
- [Page status and failures](#page-status-and-failures)
- [OCR engine configuration](#ocr-engine-configuration)
- [Jobs](#jobs)
- [The chat path](#the-chat-path)
- [Consumers of a layout](#consumers-of-a-layout)
- [Import and conversion that already exist](#import-and-conversion-that-already-exist)
  - [Office conversion and coexistence](#office-conversion-and-coexistence)
- [Drive handlers that are not mounted](#drive-handlers-that-are-not-mounted)
- [Not present](#not-present)
- [Defects worth knowing](#defects-worth-knowing)
- [See also](#see-also)

## Where it runs

| Item | Value | Source |
|---|---|---|
| Cargo feature | `vision = ["automation", "drive", "cache", "dep:botvision"]`, in the default feature list | `botserver/Cargo.toml:170,300` |
| Router mount | merged into the API router under `#[cfg(feature = "vision")]` | `botserver/src/main_module/routes/feature_merge_office/api_surfaces.rs:86-89` |
| Crate | `botserver/crates/botvision/` | — |
| Parser | `botvision::layout`, issue #3091 | `botserver/crates/botvision/src/layout/mod.rs:1-15` |
| Request size | knowledge-base upload class: 50 MiB | `botserver/crates/botsecurity-core/src/upload_policy.rs:139-145` |
| Parser limit | 32 MiB per document, 8 bytes minimum | `botserver/crates/botvision/src/layout/images.rs:8`, `layout/mod.rs:48` |

## Authentication and tenant

`/api/vision/*` is **not** in the anonymous allowlist
(`botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs:21-203`), so
the global middleware requires a session: `Authorization: Bearer <token>`,
`X-API-Key`, the session cookie or `?token=` for WebSocket-style callers
(`auth_api_utils/extracted.rs:22-124`). Without one the request is refused
before any handler runs (`auth_api/middleware.rs:50-151`).

The handler then reads the tenant from the token's branch claim and falls back
to the nil UUID when the claim is absent
(`botvision/src/handlers.rs:15-18`). A valid token without a branch therefore
writes and reads the nil branch, which is the same scope every anonymous
caller would use — the layout jobs of such tokens are not separated.

## The four layout routes

Every layout route takes a **JSON** body; there is no multipart parser here
(`botvision/src/layout_handlers.rs:1-8`). The file travels as base64.

| Method | Path | Body | Answer |
|---|---|---|---|
| POST | `/api/vision/layout/parse` | `LayoutSubmitRequest` | `DocumentLayout`, 200 |
| POST | `/api/vision/layout` | `LayoutSubmitRequest` | `{"job_id": "…", "status": "queued"}`, 202 |
| GET | `/api/vision/layout/jobs` | — | `{"items": [LayoutJobSummary, …]}`, newest first |
| GET | `/api/vision/layout/jobs/{job_id}` | — | `LayoutJob`, and `outputs` once completed |

Sources: `botvision/src/routes.rs:13-29`, `layout_handlers.rs:36-121`.

The generated page lists ten rows instead of six because its route scanner
collects every HTTP verb found in the 400 characters after a `.route("…")`
literal, so a neighbouring route's `get`/`post` attaches to the previous path
(`scripts/gen_api_reference.py:99-118`). `GET /api/vision/analyze`,
`POST /api/vision/history`, `GET /api/vision/layout` and
`GET /api/vision/layout/parse` are artefacts of that window; only the six rows
of the table above answer.

## Submit body

| Field | Type | Required | Meaning |
|---|---|---|---|
| `file_name` | string | yes | Name handed to the OCR engine, e.g. `receipt.jpg` |
| `mime_type` | string | yes | Declared media type; the magic bytes still decide |
| `data_base64` | string | yes | File bytes, standard base64, no data-URL prefix |
| `document_id` | string | no | Caller identifier; a job id is generated when absent |
| `options` | object | no | `ParseOptions`, below |

Source: `layout_handlers.rs:21-35`. The decoder refuses a payload larger than
`MAX_DOCUMENT_BYTES / 3 * 4 + 8` characters **before** it allocates
(`layout_handlers.rs:124-145`), which is why an oversized upload answers `413`
with the parser's own sentence rather than the body-limit rejection.

## Parse options

| Field | Default | Effect |
|---|---|---|
| `ocr` | `true` | Ask the engine for pages without a text layer |
| `language` | none | Language hint handed to the engine |
| `max_pages` | `50` (`DEFAULT_MAX_PAGES`) | Page budget; a longer document is truncated with a warning |
| `tables` | `true` | Group aligned lines into table cells |
| `formulas` | `true` | Mark formula lines and transliterate them to LaTeX |

Source: `botvision/src/layout/options.rs:6,39-64`. Only the chat verb clamps
`max_pages` (1–200, `layout_verbs.rs:332-334`); the REST routes use the value
as sent.

## What the parser reads

| Container | Accepted | How |
|---|---|---|
| PDF | `%PDF-` signature, born-digital or scanned | Text layer read with real glyph positions; pages without text go to the engine |
| Image | PNG, JPEG, GIF, WebP, BMP, TIFF | Header sniffed for dimensions; the bytes go to the engine |

Source: `layout/mod.rs:147-159`, `layout/images.rs:5-45`. Anything else is
`400` `"unsupported file type: expected a PDF or an image"`. A PDF is never
unlocked: an encrypted file answers `400` `"file is password protected; remove
the password and try again"` (`layout/pdf.rs:21-24`, `layout/errors.rs:25-38`).

## The answer (`DocumentLayout`)

| Field | Type | Meaning |
|---|---|---|
| `document_id` | string | Caller value or a generated UUID |
| `source` | `pdf` \| `image` | Container the magic bytes selected |
| `page_count` | integer | Pages actually parsed |
| `pages` | array | `PageLayout`, in document order |
| `warnings` | array of strings | Non-fatal notes: page cap reached, OCR skipped, engine failure |
| `markdown` | string | Human rendering; tables become pipe tables, formulas `$$…$$` |
| `searchable_text` | string | Flattened text in reading order — what search indexes |

Source: `layout/types.rs:198-214`, `layout/render.rs:1-70`.

A `PageLayout` carries `page` (one-based), `width`/`height` in the visual frame,
`rotation_deg` (applied before blocks were built), `status`, `blocks` in reading
order and a sanitized `error` when the page failed
(`layout/types.rs:182-196`).

A `Block` carries `id` (`p{page}-b{reading_order}`), `kind`, `text`, `bbox`,
`reading_order`, `confidence` (1.0 for text measured from the PDF text layer),
`bbox_source` (`text_layer`, `engine` or `reconstructed`), `cells` for a table
and `latex` for a formula (`layout/types.rs:163-178`). Geometry is normalised to
`0.0..=1.0`, origin top-left, `y` growing downwards, so a consumer never has to
reason about `/Rotate` (`layout/types.rs:1-6,68-95`).

Block kinds: `title`, `heading`, `text`, `list_item`, `table`, `formula`,
`image`, `handwriting`, `stamp`, `header`, `footer`, `caption`, `unknown`
(`layout/types.rs:36-55`). A table cell is `row`/`column` (zero-based), `text`,
`bbox`, `row_span`, `column_span` (`layout/types.rs:152-160`).

## Page status and failures

| `status` | Meaning |
|---|---|
| `completed` | Blocks were produced from the text layer |
| `ocr_completed` | The page had no text layer and the engine answered |
| `failed` | Nothing readable; `error` carries a sanitized reason |

A page without text and without an OCR answer fails on its own
(`"page has no readable text and the OCR engine returned nothing"`); the rest of
the document still parses (`layout/analyze.rs:44-50`). A machine without an OCR
engine is **not** an error: the answer carries the warning
`"OCR engine is not configured; pages without a text layer were skipped"`
(`layout/mod.rs:171-184`).

| Condition | Status | Body |
|---|---|---|
| Unsupported container | 400 | `"unsupported file type: expected a PDF or an image"` |
| Truncated or corrupt file | 400 | `"file is corrupt or truncated"` |
| Password-protected PDF | 400 | `"file is password protected; remove the password and try again"` |
| Payload over 32 MiB | 413 | `"file is too large to parse"` |
| Engine answered unusably | 500 | `"document layout OCR engine failed"` |

Source: `layout/errors.rs:12-70`, `layout_handlers.rs:147-155`. File problems
are the caller's to fix (400); engine problems are the server's (500). Error
bodies are the sanitizer's plain message, not a stack trace.

## OCR engine configuration

The parser builds its engine from the installer-owned endpoint and a Vault
credential (`layout/ocr.rs:142-181`):

| Source | Use |
|---|---|
| `botcore::config::botmodels_base_url()` | Base address; the stack default or the per-bot `botmodels-host` |
| Vault `secret/gbo/system/models` field `api_key` | Sent as `X-API-Key`; absent is treated as no key |

The retired `BOTMODELS_HOST` / `BOTMODELS_URL` / `BOTMODELS_PORT` /
`BOTMODELS_API_KEY` process variables are no longer read here (#3242/#3243).

The engine call is `POST {base}/api/vision/ocr`, multipart with `file`, optional
`page` and `lang`, and a 180-second timeout per call
(`layout/ocr.rs:140,184-235`,
`botserver/crates/botcore/src/urls/botmodels_vision_qrcode.rs:11`). It is called
only for pages that have no text layer, so a born-digital PDF never pays for a
round-trip (`layout/mod.rs:55-63,161-169`).

## Jobs

`POST /api/vision/layout` parses on the server's async runtime and answers
`202` with `{job_id, status}` (`layout_handlers.rs:36-57`). A caller that sends
the same `document_id` again — a retry after a lost answer, or a second tab —
gets `200 {job_id, status, reused: true}` for the existing job instead of a
second paid parse (`layout_handlers.rs:43-54`, `queue.rs:190-206`). A failed job
is never reused, so a deliberate resubmission still starts a new one. A job
record carries
`id`, `branch_id`, `document_id`, `file_name`, `status` (`queued`, `running`,
`completed`, `failed`), `page_count`, `pages[]` with
`{page, status, blocks, error}`, `error`, `created_at`, `updated_at` and — once
completed — `outputs` with `markdown`, `searchable_text` and the JSON layout
(`queue.rs:28-101`, `layout_handlers.rs:76-106`).

The queue is process-local and holds at most 200 jobs; the oldest **finished**
job is dropped when it fills up (`queue.rs:26,214-232`). A restart loses every
job, running or finished (`queue.rs:1-10`). `GET …/jobs` answers the caller's
100 newest summaries `{id, document_id, file_name, status, page_count,
failed_pages, created_at}` (`queue.rs:191-201`, `layout_handlers.rs:108-113`).
A job id from another branch is treated as unknown and answers a sanitized
`404` (`queue.rs:183-189`, `layout_handlers.rs:82-95`).

## The chat path

A chat turn cannot base64 a multi-megabyte scan, so the API command catalog
offers one executable verb, `vision.layout.parse`
(`botserver/src/core/bot/api_catalog/layout_verbs.rs:3-10,118-158`):

| Parameter | Meaning |
|---|---|
| `path` | Document already in the bot's Drive, e.g. `docs/scan.pdf` |
| `max_pages` | Optional page budget, clamped to 1–200 |
| `ocr` | Optional switch for pages without a text layer |

The path is resolved inside the bot's own Drive location, the answer is a
bounded summary (page status, table shapes, failed pages, a 2 000-character
excerpt) and never a generated file (`layout_verbs.rs:236-352`).

## Consumers of a layout

| Consumer | What it does | Source |
|---|---|---|
| Drive search | When the plain extractors return nothing, reads the same bytes with the parser so a scan-only phrase is still a hit | `botdrive/src/drive_handlers/search_files.rs:300-320` |
| Knowledge-base sidecar | `index_scanned_layout` writes the text into a sidecar document — **no caller today** | `botdrive/src/layout_ingest.rs:141` |

## Import and conversion that already exist

`botvision` only reads documents. Turning one into an editable document or
another format is owned by `botdocs`:

| Route | Contract | Limit |
|---|---|---|
| `POST /api/docs/import` | multipart `file`; DOCX, ODT, RTF, MD, HTML, TXT, PDF → editor HTML, answered as a `Document` | 25 MiB (`DocumentImport` class) |
| `GET /api/docs/export/{pdf,docx,odt,md,html,txt}` | current document as a file | — |
| `POST /api/sources/kb` | knowledge-base ingestion upload | 50 MiB (`KnowledgeBase` class) |

Sources: `botdocs/src/lib.rs:140-153`, `handlers_api/import.rs:94-296`,
`upload_policy.rs:139-154`, `botsources/src/routes.rs:18-30`. The Docs import
reads the PDF **text layer only**: an image-only PDF answers `400` with
`"The PDF has no extractable text: it may contain only scanned images"`
(`botdocs/src/import_pdf.rs:31-57`). A scan must go through the layout routes
first; the two paths do not chain automatically.

The full Docs contract is [Docs API](./docs-api.md); the KB side is
[Indexing](/standard/en/08-knowledge/sources-indexing.html).

### Office conversion and coexistence

| Capability | Status | Source |
|---|---|---|
| DOCX / ODT import into the Docs model | Implemented (HTML intermediate) | `botdocs/src/handlers_api/import.rs` maps `docx` to `convert_docx_to_html` and `odt` to `odt_zip_to_html` |
| DOCX / XLSX round-trip package preservation | Implemented | `botdocs/src/storage_docx_source.rs`, the `x-gb-docx-fidelity` export header and `botsheet/src/storage/xlsx_passthrough.rs` |
| ODF exports: ODT, ODS, ODP | Implemented as hand-built ODF 1.2 packages | `botdocs/src/utils_ooxml.rs`, `botsheet/src/export/ods.rs`, `botslides/src/ui/odp.rs` |
| PDF export | Implemented, built-in Helvetica only | `botdocs/src/pdf/writer.rs`; routes in `botdocs/src/lib.rs` |
| Google Sheets clipboard paste | Implemented, clipboard HTML table only | `botsheet/src/handlers/paste_html.rs` |
| WOPI / Office for the web / Office Online | Not implemented | No `wopi` reference in `botserver/src`, `botserver/crates`, `botlib/src` or `botui/ui` |
| Google Workspace import/export connector | Not implemented | No Google API import handler in the docs, sheet or slides crates |
| Font substitution, metric fallback, font embedding | Not implemented | The PDF writer embeds no fonts |
| Embedded objects / OLE round-trip | Not implemented | `botdocs/src/import_security.rs` never reads non-XML parts |
| PDF form fill and save | Not implemented | No form-fill handler |
| Cross-format compare | Not implemented | Tracked in issue #2463 |

A DOCX or XLSX patched in place keeps its original package, and ODT/ODS/ODP
output is produced locally. A file cannot be opened and saved in Office for the
web, a Google Docs file cannot be imported through a connector, and a missing
corporate font is not substituted. Those gaps are tracked in #2463, not shipped
features.

## Drive handlers that are not mounted

`botserver/crates/botdrive/src/document_processing/` contains
`export_document`, `import_document`, `merge_documents`, `convert_document` and
`fill_document`. They accept `{bucket, source_path, output_path, format, …}`
and convert **text formats only** (`txt`↔`md`, `json`→`csv`). The module is
declared (`botdrive/src/lib.rs:3`) but no `configure`/`route` references any of
these functions, so no URL reaches them. The old page's `POST /documents/merge`,
`/convert` and `/split` were modelled on this dead code.

## Not present

| Claim from the old page | Reality |
|---|---|
| `/api/documents/*` family | No such router |
| Multipart upload on the layout routes | JSON with base64 only |
| `process/{id}/status` with a percentage | Jobs report per-page status, never a percentage |
| Summarize, entities, convert, search-within-document, split, merge | No handler |
| Batch processing and webhooks | No table, no dispatcher |
| Per-user quotas (50 uploads/hour, …) | Only the shared HTTP limiter: 100 req/s, burst 200 per client (`rate_limiter.rs:43-44`) |
| DOCX, XLSX, PPTX, HTML, XML parsing by the layout parser | PDF and six image containers only |
| Output formats PDF/Text/Markdown/HTML/JSON/CSV from a conversion API | Docs export produces PDF/DOCX/ODT/MD/HTML/TXT from an existing document |

## Defects worth knowing

| Behaviour | Why it matters | Source |
|---|---|---|
| A 33–50 MiB body passes the route limit and then answers `413` from the decoder | Two limits, two messages; a client sizing against 50 MiB still fails | `upload_policy.rs:139`, `layout/images.rs:8` |
| `max_pages` is unclamped on the REST routes | A large PDF is truncated at the sent value instead of a server cap | `layout/options.rs:47,54-63` |
| Jobs are lost on restart | A long scan cannot be resumed; the client must resubmit | `queue.rs:1-10` |
| Branch falls back to the nil UUID | A token without a branch claim shares the nil scope with every other such token | `botvision/src/handlers.rs:14-17` |
| `index_scanned_layout` is unwired | Scans are searchable through Drive search but are not indexed into the knowledge base by this module | `botdrive/src/layout_ingest.rs:141` |
| `POST /api/vision/analyze` reports `unsupported`, not OCR | It measures the upload (SHA-256, size, container, dimensions) and records that evidence; no recognition engine is wired, so `labels` stays empty and confidence is zero | `botvision/src/handlers.rs:70-140`, `evidence.rs:67-110` |

## See also

- [API / vision](./generated/api-vision.md) — generated route table
- [Docs API](./docs-api.md) — import, export and the editor contract
- [Files API](./files-api.md) — storage for the uploaded originals
- [Vision](../07-user-interface/apps/vision.md) — the suite app
- [Indexing](/standard/en/08-knowledge/sources-indexing.html) — knowledge-base ingestion

> The Vision app page explains why `/api/vision/ocr`, `/objects`, `/damage`,
> `/license-plate`, `/models` and a per-id history export are BotModels or
> historical names. None of them is mounted by botserver; this page is the
> accurate contract for the OCR surface.

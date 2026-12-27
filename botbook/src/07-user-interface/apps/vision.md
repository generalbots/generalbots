# Vision 🟡 PREVIEW - Image Recognition

> **The suite's image-analysis surface: upload a picture, choose one of six
> modes, and read the answer — with explicit evidence when a mode is not
> implemented on this server.**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/vision-screen.svg" alt="Vision Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Vision is a suite app in the `ai` category (`botserver/src/apps/registry/entries.rs`)
whose page opens six tabs: **OCR**, **Object detection**, **Damage analysis**,
**License plate recognition**, **Read codes** and **Write alternative text**
(`botui/ui/suite/vision/vision.html`). The first four tabs post to
`POST /api/vision/analyze` with a different `kind`. OCR on that endpoint is
connected to the BotModels OCR engine through the document layout parser when
an engine is configured. Object detection, damage analysis and licence-plate
recognition are not implemented: the server measures the upload and records an
explicit `unsupported` answer together with verifiable file evidence. **Read
codes** and **Write alternative text** call BotModels directly instead of the
Vision analyze endpoint.

| Path | What it is | What it reads |
|---|---|---|
| `POST /api/vision/analyze` on **botserver** | the Vision app's analysis endpoint | measures the upload and stores verifiable evidence in `vision_analysis`; for `kind = "ocr"` and a readable image it calls the layout OCR engine and can return recognized text and words; `objects`, `damage` and `plates` return explicit `unsupported` |
| `POST /api/vision/ocr` on **BotModels** | the OCR service | decodes the upload as an image and runs Tesseract or PaddleOCR-VL |
| `POST /api/botmodels/api/vision/barcode` | **Read codes** transport used by `vision.js` | multipart image upload returning detected barcodes |
| `POST /api/botmodels/api/vision/describe` | **Write alternative text** transport used by `modules/23_alt_text.js` | multipart image upload returning an editable English description draft |

The document layout parser (`botvision::layout`) is the server-side component
that turns a PDF or an image into ordered blocks, tables and searchable text. It
reaches BotModels over HTTP and is documented in
[Document Processing API](../../08-rest-api-tools/document-processing.md).

---

## What each tab asks for, and what it gets

The analyze endpoint normalises `kind` (trimmed, lower case) and accepts `ocr`,
`objects`, `damage`, `plates`, `barcodes`, `describe` and `general`; any other
value receives `400 Unsupported analysis kind`. For the four analyze tabs,
`image_url` is a data URL built in the browser from the selected file and
`parameters` carries the tab name, the file name and — when the user framed an
area — the normalised region and source digest (`vision.js`). Uploads are
limited to 10 MiB on both client and server; non-empty image files are accepted
by MIME type or PNG/JPEG/GIF/WEBP extension.

| Tab (`kind`) | Request | What botserver does today |
|---|---|---|
| `ocr` | `{"image_url": "data:image/…", "kind": "ocr", "parameters": {"analysis_type": "ocr", "filename": "…"}}` | Measures the file. For a readable image, runs the layout OCR parser with `ocr: true`, `max_pages: 1`, `tables: false`, `formulas: false` against the configured BotModels engine: non-empty searchable text yields `status = completed`, `capability = recorded`, `engine = botmodels`, `text` and optional `words`; an unconfigured engine or empty text yields `unavailable`; a parse error yields `failed`. A non-image payload is recorded as `rejected`; an undecodable data URL is refused with `400`. |
| `objects` | same body, `kind = "objects"` | For a readable image, records `status = unsupported`, `capability = not_implemented`, `engine = none` with the measured SHA-256, size, container and dimensions in `evidence`. A non-image payload is `rejected`; an undecodable data URL is refused with `400`. |
| `damage` | same body, `kind = "damage"` | Same measured evidence and explicit `unsupported` status as `objects`. |
| `plates` | same body, `kind = "plates"` | Same measured evidence and explicit `unsupported` status as `objects`. |
| `barcodes` | multipart form field `file` posted to `/api/botmodels/api/vision/barcode` | Does not call `/api/vision/analyze`. Renders detected codes, overlays and a selected crop; a response with no codes shows **No barcode found in image**. |
| `describe` | multipart form (`file`, `prompt`) posted to `/api/botmodels/api/vision/describe` by `modules/23_alt_text.js` | Does not call `/api/vision/analyze`. Opens an editable alternative-text panel; the suggestion is a draft, manual writing stays available, and only reviewed text is copied. Only English is offered as a supported caption language. |

For analyze rows, `labels` stays empty and `confidence` stays zero; neither is
rendered as a finding. The digest, size, declared and detected media types, and
dimensions are the only fields treated as facts (`evidence.rs`). The
`vision_analysis` table records the request and its measured evidence. It is
per branch: the handler resolves the tenant from the token claim and falls
back to the nil UUID (`handlers.rs`).

Consequences a reader will notice:

- The results panel shows the status, a localized explanation and the evidence
  facts. There are no confidence bars and no stored label is promoted into a
  finding (`modules/21_vision_evidence.js`). HTML `<details>` exposes the raw
  server record.
- Nothing in this repository implements object detection, damage assessment or
  plate recognition. The tabs are clickable, show the unsupported-mode notice,
  and record explicit `unsupported` runs with evidence instead of pretending to
  recognise anything.
- The history panel is the review view: `GET /api/vision/history` lists the
  latest 500 metadata rows newest first; selecting a run requests
  `GET /api/vision/history/:id` and reopens its status, evidence, stored image
  and text. A legacy row without evidence renders as **No verifiable evidence
  was recorded for this run.**, never as its old constant label or confidence.
- The gap is recorded in
  [Document Processing API](../../08-rest-api-tools/document-processing.md#defects-worth-knowing),
  so the unsupported tabs are a known limitation, not an undocumented deviation.

### States, mode notices and refusals

The static loading and service-unavailable banners were removed from
`vision.html`; `modules/31_vision_app_state.js` loads before `vision.js` and
maps each failure to localized copy. Selecting `objects`, `damage` or `plates`
shows the notice: **Recognition for this mode is not available on this server
yet. Upload an image to record verifiable evidence and an explicit unsupported
result.**

| Failure | User-visible message |
|---|---|
| Analyze `401` | **Sign in to analyze images.** |
| Analyze `403` | **You do not have permission to analyze images.** |
| Analyze `400`, `415` or `422` | **The server could not read this file as a supported image.** |
| Analyze `413` | **File too large (max. 10 MB)** |
| Analyze `429` | **Too many requests. Wait a moment and try again.** |
| Other analyze failure | **Analysis failed** |
| History `401` | **Sign in to view your analysis history.** |
| History `403` | **You do not have permission to view this analysis history.** |
| Other history failure | **Could not load history** with **Retry** |
| Review `401` / `403` / `404` | **Sign in to reopen this analysis.** / **You do not have permission to reopen this analysis.** / **This analysis run is no longer available.** with **Retry** |
| Other review failure | **Could not reopen this analysis. Check your connection and try again.** with **Retry** |

A file that is empty, not an image, or larger than 10 MiB is refused in the
browser before a request is sent. The copy for these states ships in all ten
locale catalogs (`botlib/locales/*/vision-scan.ftl`).

**Choosing an area before reading.** The preview owns a selection rectangle
before anything is sent (`botui/ui/suite/vision/modules/23_vision_selection.js`).
The rectangle lives in normalised source space over the displayed,
orientation-corrected image, so a rotated label keeps the frame the user drew.
The crop is derived from the original file only when the user presses **Read
selection** (`23_vision_selection_core.js::cropFile`); the OCR, barcode and
table requests carry that crop instead of the full image. **Choose area** and
**Reset area** change the rectangle without starting a request, moving it while
a request is outstanding invalidates the answer, and the bounds are editable as
percentages so keyboard and screen-reader users have the same control as the
draggable handles.

---

## Text extraction and page layout

Real OCR is served by BotModels and consumed by `botvision::layout`. Three
things are worth knowing before using it.

**The engine is chosen by deployment tier.**
`botmodels/src/services/backends/ocr.py` selects Tesseract through
`pytesseract` for the min tier and PaddleOCR-VL for the max tier;
`botmodels/src/core/mode.py` maps the `ocr` capability to that backend.
The licences of both are recorded in `LICENSES-desktop.md`, section 4.1.

**A scan is sent as its page image, not as a PDF.**
`botvision` lifts the page's embedded `/DCTDecode` stream when the page has no
text layer and posts that JPEG with the page number and the language
(`botserver/crates/botvision/src/layout/mod.rs`). A PDF whose image is CCITT,
JBIG2 or JPX has no JPEG stream to lift: the parser then sends the whole
document, and BotModels decodes every upload with `PIL.Image.open`
(`botmodels/src/services/ocr_service.py`), so that page comes back failed with
a sanitized reason instead of being read.

**The answer is a page tree, not a paragraph.**
`DocumentLayout` carries `markdown` and `searchable_text` derived from the same
ordered blocks (`layout/render.rs`). Each page reports one status and a list of
blocks:

| Field | Meaning | Source |
|---|---|---|
| `status` | `completed`, `ocr_completed` or `failed` | `layout/types.rs` |
| `blocks[].kind` | `title`, `heading`, `text`, `list_item`, `table`, `formula`, `image`, `handwriting`, `stamp`, `header`, `footer`, `caption`, `unknown` | `layout/types.rs` |
| `blocks[].bbox` | normalised `x, y, width, height` in the page's **visual** frame (rotation already applied) | `layout/types.rs` |
| `blocks[].bbox_source` | `text_layer` (glyph-measured), `engine` (reported by OCR), `reconstructed` (inferred) | `layout/types.rs` |
| `blocks[].id` and `reading_order` | `p{page}-b{order}` and the zero-based order it was placed in | `layout/reading_order.rs` |
| `blocks[].cells` | table cells with `row`, `column`, `text`, `bbox`, spans (currently always 1) | `layout/types.rs` |
| `pages[].words` | word-level review units (text, normalised box, engine score or `null`) when the OCR engine returned words | `layout/types.rs`, `layout/analyze.rs` |
| `pages[].error` | short, path-free reason when the page failed | `layout/errors.rs` |

Reading order is two columns when a vertical gap is never crossed by a block
with at least two blocks on each side; otherwise top-to-bottom, left-to-right
(`layout/reading_order.rs`).

---

## Reopening a document scan

The app's **Scan document** control queues a multi-page PDF or image through
`POST /api/vision/layout` and keeps the accepted job id in `sessionStorage`
(`vision/modules/24_scan_job_controller.js`). Reopening the app, switching to
the tab again or pressing Refresh reads that job with
`GET /api/vision/layout/jobs/{job_id}` — it never uploads the document a
second time. When the POST was sent but its answer was lost, the stored
`document_id` is matched against **Recent document jobs** instead of starting
another job, and the server returns the existing job for a repeated
`document_id` (`layout_handlers.rs`). Choosing a file is the only path that
starts a new scan; that button carries the cost hint.

The panel shows every page the server reported, the failed pages by number and
the returned text, Markdown or JSON. A completed job with a failed page is
labelled **Completed with failed pages** and carries an explicit "this document
is not complete" warning; it is never presented as a full scan. A job the
server no longer retains answers `404`, explains that jobs live in memory and
offers **Retry status** — no automatic reprocessing. A failed status read does
the same. Polling runs only while the page is visible, backs off from 0.6 s to
4 s and stops at `completed`, `failed` or expiry. Two same-name jobs switch by
id; every read carries a generation so the first response arriving last cannot
replace the selected job (`24_scan_job_controller.js`), and a partial job shows
only the outputs it returned.

---

## Reviewing uncertain OCR words

An invoice reference such as `AB10` can be read as `AB1O`. The overall
confidence number says a page may be wrong but not which character to check.
Vision therefore carries the engine's words through the contract and adds a
word-level review queue (`vision/modules/23_vision_word_review.js`).

**The engine contract.** Both Tesseract routes in
`botmodels/src/services/backends/ocr.py` and RapidOCR return a `words` array
next to `text`: `id`, `text`, a source-pixel `box`, a normalised `confidence`
and the `image` pixel size. Tesseract reports 0-100 and the backend divides it
once; RapidOCR's polygon is reduced to a box. PaddleOCR-VL returns no word
scores, so it returns no `words` at all. A word without a score keeps
`confidence: null`; it is never coerced to zero.

**The service contract.** `botvision::layout` parses those words into
`ReviewWord` entries (`layout/analyze.rs`): `id` is `p{page}-w{index}`, the box
is normalised to the page's visual frame and the optional score is preserved.
`POST /api/vision/analyze` returns them as `words` and stores the same list as
`evidence.ocr_words`, so reopening a history run restores the queue without a
new engine call (`handlers.rs`). `/api/vision/history` and
`/api/vision/history/:id` expose `words` from that stored evidence.

**Review state is client-side and bound to the run.** The reviewer's value
lives in an edit map keyed by source digest + run id + word id. Two identical
words at different positions therefore stay separate, a different run of the
same file starts with no corrections, and the engine result is never
overwritten. The panel offers Next uncertain word, Keep original, Correct, Undo
and Redo, a threshold slider with its explanation, a remaining count, the
original and current text, the source area, and a correction trail. Words
without any score are listed for manual review instead of being ranked. The
trail is exported as `{run_id, digest, threshold, engine_text, reviewed_text,
corrections}` and is not sent to telemetry.

An engine that returns no word list at all — PaddleOCR-VL answers with markdown
and no per-word scores — therefore has no queue; its text is still reviewed in
the recognized-text editor. The panel never invents words, boxes or scores to
fill the gap.

---

## Sample fixture

When the dedicated sample branch (`70000000-0000-0000-0000-000000000003`)
exists, Vision schema preparation (`botvision/src/storage.rs`) calls the
idempotent sample seeder and logs a warning if it is skipped. The seeder inserts
three deterministic `vision_analysis` rows with `ON CONFLICT (id) DO NOTHING`,
scoped to that branch and marked `parameters.source = "sample-fixture"`:

- one completed `ocr` run on `sample-receipt.png` with evidence including the
  SHA-256 and text `SAMPLE RECEIPT 1001` / `Two sample items, total 42.00`;
- one `unsupported` `objects` run and one `unsupported` `plates` run on
  `sample-shelf.png` with measured evidence and no OCR text.

The fixture documents live in `botui/ui/suite/vision/fixtures/`:
`sample-receipt.png` (64 × 32), `sample-shelf.png` (80 × 48) and
`sample-invoice.pdf` (`%PDF-1.4`). The crate also exports
`seed_drive_documents` to place those three files in the sample bot's Drive
folder, but no caller invokes it in this repository. The offline regression
test `botui/ui/suite/vision/tests/issue_4788_vision_offline_test.js` checks the
fixture dimensions, unsupported states, error copy and locale keys.

---

## API Reference

Routes truly mounted by botserver, read from
`botserver/crates/botvision/src/routes.rs`:

| Method | Endpoint | Description | Source |
|---|---|---|---|
| POST | `/api/vision/analyze` | Measure the upload; run OCR when configured or record an explicit status and evidence | `routes.rs` |
| GET | `/api/vision/history` | The caller's 500 newest analysis rows, newest first; metadata and evidence without the stored image URL | `routes.rs`, `handlers.rs` |
| GET | `/api/vision/history/:id` | One analysis run for the caller's branch, including its stored image URL; `404` when absent | `routes.rs`, `handlers.rs` |
| POST | `/api/vision/layout/parse` | Parse one document and answer with its full layout | `routes.rs` |
| POST | `/api/vision/layout` | Queue a multi-page scan and answer `202` with a job id | `routes.rs` |
| GET | `/api/vision/layout/jobs` | The caller's recent layout jobs | `routes.rs` |
| GET | `/api/vision/layout/jobs/{job_id}` | One job: status, per-page status, and the outputs once completed | `routes.rs` |

The layout routes take a JSON body
(`file_name`, `mime_type`, `data_base64`, optional `document_id` and `options`)
and carry the knowledge-base upload budget; the parser itself refuses a
document over 32 MiB (`layout/images.rs`, `layout_handlers.rs`). The body and
answer contract, the parse options and the job lifecycle are in
[Document Processing API](../../08-rest-api-tools/document-processing.md); the
router-derived route list is [API / vision](../../08-rest-api-tools/generated/api-vision.md).

**Routes that are not botserver's.** Earlier versions of this page listed
`/api/vision/ocr`, `/objects`, `/damage`, `/license-plate`, `/models` and a
per-id history export. `grep -rn "api/vision" botserver --include=*.rs` finds no
botserver route for any of those; the only hits for `/api/vision/ocr` outside
the mounted router are BotModels path constants
(`botserver/crates/botcore/src/urls/botmodels_vision_qrcode.rs:5-12`). That
route is the OCR engine the layout parser calls; `/api/vision/describe`,
`/api/vision/barcode` and `/api/vision/qrcode` are BotModels routes used by the
multimodal pipeline and the Vision UI's direct modes
(`botmultimodal/src/multimodal/from_provider_all.rs`,
`botmultimodal/src/multimodal/speech_to_text.rs`, `vision.js`,
`modules/23_alt_text.js`). The per-id route that does exist on botserver is the
history detail endpoint `/api/vision/history/:id`, not an export.

---

## Related Pages

- [Document Processing API](../../08-rest-api-tools/document-processing.md) — the layout body, answer, limits and consumers
- [API / vision](../../08-rest-api-tools/generated/api-vision.md) — the router-derived route table
- [Indexing](../../03-knowledge-ai/indexing.md) — knowledge-base ingestion of parsed documents
- [Suite Apps](./) — the app catalog

# Vision 🟡 PREVIEW - Image Recognition

> **The suite's image-analysis surface: upload a picture, choose one of four
> analysis tabs, and read the answer — with the caveat that only the document
> layout parser reads a page today.**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/vision-screen.svg" alt="Vision Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Vision is a suite app in the `ai` category (`botserver/src/apps/registry/entries.rs:129-139`)
that opens four tabs — OCR, object detection, damage analysis and licence-plate
recognition (`botui/ui/suite/vision/vision.html:11-14`). Every tab posts the
same request with a different `kind`. The app's own endpoint does not call a
recognition model: it decodes the upload, measures the bytes and records an
explicit `unsupported` answer together with that evidence. The app renders the
evidence and a review list of past runs (`botvision/src/handlers.rs:70-190`,
`botui/ui/suite/vision/modules/21_vision_evidence.js:186-254`).

Two different pieces of software answer image questions, and they are easy to
confuse:

| Path | What it is | What it reads |
|---|---|---|
| `POST /api/vision/analyze` on **botserver** | the Vision app's own endpoint | measures the upload and records verifiable evidence in `vision_analysis`; it does not call a model |
| `POST /api/vision/ocr` on **BotModels** | the OCR service | decodes the upload as an image and runs Tesseract or PaddleOCR-VL |

The document layout parser (`botvision::layout`) is the server-side component
that turns a PDF or an image into ordered blocks, tables and searchable text. It
reaches BotModels over HTTP and is documented in
[Document Processing API](../../08-rest-api-tools/document-processing.md).

---

## What each tab asks for, and what it gets

The four tabs all call the same handler. `image_url` is a data URL built in the
browser from the selected file; `parameters` carries the tab name and the file
name (`vision.js:192-263`).

| Tab (`kind`) | Request | What botserver does today |
|---|---|---|
| `ocr` | `{"image_url": "data:image/…", "kind": "ocr", "parameters": {"analysis_type": "ocr", "filename": "…"}}` | Decodes the bytes, records `status = unsupported` for a readable image, and stores the SHA-256, size, container, dimensions and `engine = none` in `evidence` (`handlers.rs:70-140`, `evidence.rs:67-110`) |
| `objects` | same body, `kind = "objects"` | same measured evidence, same explicit `unsupported` status |
| `damage` | same body, `kind = "damage"` | same measured evidence, same explicit `unsupported` status |
| `plates` | same body, `kind = "plates"` | same measured evidence, same explicit `unsupported` status |

A payload whose magic bytes are not PNG, JPEG, GIF or WEBP is recorded as
`rejected`; a data URL that cannot be decoded is refused with `400`. The digest,
size, declared and detected media types, and dimensions are the only fields the
app treats as facts (`evidence.rs:95-110`). `labels` stays empty and
`confidence` stays zero; neither is rendered.

Consequences a reader will notice:

- The results panel shows the status, a localized explanation and the evidence
  facts. There are no confidence bars and no stored label is promoted into a
  finding (`21_vision_evidence.js:130-214`).
- The `vision_analysis` table records the request and its measured evidence. It
  is per branch: the handler resolves the tenant from the token claim and falls
  back to the nil UUID (`handlers.rs:14-17,70-129`).
- Nothing in this repository implements object detection, damage assessment or
  plate recognition. The tabs exist; the analysis behind them does not.
- The history panel is the review view: selecting a run reopens its status,
  evidence and stored image (`vision.js:298-342`, `21_vision_evidence.js:216-254`).
  A legacy row without evidence renders as "no verifiable evidence recorded",
  never as its old constant label or confidence.
- The gap is recorded in
  [Document Processing API](../../08-rest-api-tools/document-processing.md#defects-worth-knowing),
  so the unsupported tabs are a known limitation, not an undocumented deviation.

---

## Text extraction and page layout

Real OCR is served by BotModels and consumed by `botvision::layout`. Three
things are worth knowing before using it.

**The engine is chosen by deployment tier.**
`botmodels/src/services/backends/ocr.py:1-8` selects Tesseract through
`pytesseract` for the min tier and PaddleOCR-VL for the max tier;
`botmodels/src/core/mode.py:36-44` maps the `ocr` capability to that backend.
The licences of both are recorded in `LICENSES-desktop.md`, section 4.1.

**A scan is sent as its page image, not as a PDF.**
`botvision` lifts the page's embedded `/DCTDecode` stream when the page has no
text layer and posts that JPEG with the page number and the language
(`botserver/crates/botvision/src/layout/mod.rs:191-230`). A PDF whose image is
CCITT, JBIG2 or JPX has no JPEG stream to lift: the parser then sends the whole
document, and BotModels decodes every upload with `PIL.Image.open`
(`botmodels/src/services/ocr_service.py:16-19`), so that page comes back failed
with a sanitized reason instead of being read.

**The answer is a page tree, not a paragraph.**
`DocumentLayout` carries `markdown` and `searchable_text` derived from the same
ordered blocks (`layout/render.rs:11`). Each page reports one status and a list
of blocks:

| Field | Meaning | Source |
|---|---|---|
| `status` | `completed`, `ocr_completed` or `failed` | `layout/types.rs:57-67` |
| `blocks[].kind` | `title`, `heading`, `text`, `list_item`, `table`, `formula`, `image`, `handwriting`, `stamp`, `header`, `footer`, `caption`, `unknown` | `layout/types.rs:36-54` |
| `blocks[].bbox` | normalised `x, y, width, height` in the page's **visual** frame (rotation already applied) | `layout/types.rs:68-95` |
| `blocks[].bbox_source` | `text_layer` (glyph-measured), `engine` (reported by OCR), `reconstructed` (inferred) | `layout/types.rs:24-33,173` |
| `blocks[].id` and `reading_order` | `p{page}-b{order}` and the zero-based order it was placed in | `layout/reading_order.rs:17` |
| `blocks[].cells` | table cells with `row`, `column`, `text`, `bbox`, spans (currently always 1) | `layout/types.rs:152-161` |
| `pages[].error` | short, path-free reason when the page failed | `layout/errors.rs:25-40` |

Reading order is two columns when a vertical gap is never crossed by a block
with at least two blocks on each side; otherwise top-to-bottom, left-to-right
(`layout/reading_order.rs:17-95`).

---

## API Reference

Routes truly mounted by botserver, read from
`botserver/crates/botvision/src/routes.rs:7-30`:

| Method | Endpoint | Description | Source |
|---|---|---|---|
| POST | `/api/vision/analyze` | Measure the upload and answer with its status and evidence | `routes.rs:11` |
| GET | `/api/vision/history` | The caller's 500 newest analysis rows, newest first, with evidence | `routes.rs:12`, `handlers.rs:142-190` |
| POST | `/api/vision/layout/parse` | Parse one document and answer with its full layout | `routes.rs:18-22` |
| POST | `/api/vision/layout` | Queue a multi-page scan and answer `202` with a job id | `routes.rs:13-17` |
| GET | `/api/vision/layout/jobs` | The caller's recent layout jobs | `routes.rs:23-26` |
| GET | `/api/vision/layout/jobs/{job_id}` | One job: status, per-page status, and the outputs once completed | `routes.rs:27-30` |

The layout routes take a JSON body
(`file_name`, `mime_type`, `data_base64`, optional `document_id` and `options`)
and carry the knowledge-base upload budget; the parser itself refuses a
document over 32 MiB (`layout/images.rs:8`, `layout_handlers.rs:124-145`). The
body and answer contract, the parse options and the job lifecycle are in
[Document Processing API](../../08-rest-api-tools/document-processing.md); the
router-derived route list is [API / vision](../../08-rest-api-tools/generated/api-vision.md).

**Routes that are not botserver's.** Earlier versions of this page listed
`/api/vision/ocr`, `/objects`, `/damage`, `/license-plate`, `/models` and a
per-id history export. `grep -rn "api/vision" botserver --include=*.rs` finds no
botserver route for any of them; the only hits for `/api/vision/ocr` outside the
mounted router are BotModels path constants
(`botserver/crates/botcore/src/urls/botmodels_vision_qrcode.rs:5-12`). That
route is the OCR engine the layout parser calls; `/api/vision/describe`,
`/api/vision/barcode` and `/api/vision/qrcode` are BotModels routes used by the
multimodal pipeline (`botmultimodal/src/multimodal/from_provider_all.rs:195`,
`botmultimodal/src/multimodal/speech_to_text.rs:64`).

---

## Related Pages

- [Document Processing API](../../08-rest-api-tools/document-processing.md) — the layout body, answer, limits and consumers
- [API / vision](../../08-rest-api-tools/generated/api-vision.md) — the router-derived route table
- [Indexing](../../03-knowledge-ai/indexing.md) — knowledge-base ingestion of parsed documents
- [Suite Apps](./README.md) — the app catalog

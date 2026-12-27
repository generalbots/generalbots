# Docs 🟡 PREVIEW — IN TEST

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/docs-screen.svg" alt="Docs editor screen" width="960" height="600"></div></figure>

> **In test.** Docs is a preview application and is **not part of the supported surface**. It is functional and actively being tested, but behaviour and interface may change, and edge cases are not guaranteed. Decide accordingly before depending on it.

Docs is the suite's collaborative document editor: rich text, comments, tracked changes and citation support, with AI assistance.

## Table of Contents

- [What the shipped editor exposes](#what-the-shipped-editor-exposes)
  - [Editing](#editing)
  - [Structure and content](#structure-and-content)
  - [Collaboration](#collaboration)
  - [Sharing](#sharing)
  - [References and AI](#references-and-ai)
- [Translation workspace](#translation-workspace)
- [What changed in this page](#what-changed-in-this-page)
- [Opening it](#opening-it)
- [When to use something else](#when-to-use-something-else)
- [See Also](#see-also)

## What the shipped editor exposes

Verified from the app's own toolbar and module layout (`botui/ui/suite/docs/`).

### Editing

| Capability | Notes |
|---|---|
| Formatting | Rich text with headings, quotes, lists, inline code and links |
| Offline drafts | An autosave that cannot reach the server keeps the pending body and rename in browser storage under the signed-in identity, workspace and branch. The draft is offered back as **Restore** after a reload by that same editor for up to seven days; signing out removes it, another account never sees it, and an expired, unreadable or older-version draft is explained instead of restored silently. The explanation never prints draft content. A local recovery is promised only after the storage write actually succeeds: when storage is full or blocked (or the write is denied) the status says the changes were **not saved** and offers **Retry** plus **Save a copy**, which downloads the current body as an HTML file. A server failure while the browser is online is never described as "offline", and a rejected replacement leaves any older valid draft untouched |
| Startup and session expiry | Opening Docs announces **Loading documents…** in the file area. An expired session (401/403) explains that sign-in is needed and offers **Sign in**, which returns to the same document after login; a connectivity failure (offline, 5xx) offers **Try again** instead. The copy and the log never include the request path or the HTTP status, the save status keeps describing saving only, a failed load creates no blank document, an edited article is left untouched, and only the newest request may fill the file list. Implementation: `botui/ui/suite/docs/modules/00b_load_state.js` and the startup path in `00_boot.js` |
| Large document load path | An experimental **Large document load path** workspace previews how big documents are handled in the browser. A generated fixture scales by block count for 5/10/20 MB, and viewport windowing mounts only the visible block range with stable ids and a scoped `contenteditable`, so the mounted count stays bounded as the document grows. Saves queue changed blocks instead of re-sending the body; an automatic/manual toggle, bytes-sent comparison, ETag/If-Match field and a stale-save rejection (queue preserved, nothing silently lost) are shown. Exceeding a 2 MB ceiling produces a clear "use incremental save" state instead of a generic failure, and an incremental save still succeeds. Above a size threshold the document opens read-only with a banner and an explicit "enable editing anyway" action. A baseline table (size, peak heap estimate, time-to-first-paint, keystroke latency, autosave duration, wire bytes) is populated from the fixture and labelled a local estimate. State is document-scoped browser storage under `docs-large:<docId>`: streaming DOCX import, real server body limits, compression, real ETag enforcement, async export and measured performance are not implemented |
| Find & Replace | Search within the document, with regular-expression, formatting and scope options; replace-all is one undoable action. A read-only document still searches, but Replace, Replace all and Undo are refused and queue no save; Escape cancels a Find without editing the document |
| Navigation pane | Heading tree with bookmarks and drag-to-reorder, opened from the Navigation pane control |
| Quick parts and autotext | Reusable content blocks with variables and `/shortcut` expansion |
| Language tools | Local-first spelling, style and readability review. Suggestions are accepted individually and reversed with one undo; no document text is sent to a server and AI assistance is off by default |
| Table editing | A contextual Table tools toolbar for insert/delete rows and columns, merge/split cells, header toggle, banding, borders/shading, padding, vertical alignment, width/autofit and column sort; text↔table conversion and `Ctrl+Alt+T` to reopen the tools. Structural edits keep valid table markup and are one undo step. An accessibility check lists missing header scope, uneven column counts and unlabelled tables and jumps to each one |
| Undo / Redo | Per-author history over the document's operation log: an undo reverts your own last operation, not a collaborator's (`botui/ui/suite/docs/modules/70_model_ops.js`). The stacks are kept in the browser's own storage and are not part of the server payload (`68_model_state.js`), so a second browser or another collaborator does not share the history |
| DOCX body paragraphs | In a file opened from Drive, press Enter at the end of a plain paragraph and type the new text, or select a whole paragraph and press Delete. Save one structural change at a time and reopen the source before the next one. Docs requires a unique paragraph ID in the opened revision. A missing or repeated ID, a section break, a field or a table cell can prevent write-back. Check the save notice before leaving the editor. |
| Save / write-back | Saving a document opened from Drive writes the edit back to that object. A `.docx` is patched paragraph by paragraph — only the paragraphs whose text changed are rewritten, every other part keeps its bytes (`botserver/crates/botdocs/src/docx_patch/mod.rs`) — and `.html` is written as text. The response names the object written and whether it was overwritten. A destination that moved on is refused with `doc_save_conflict` (retry with `overwrite`), a read-only one with `doc_save_read_only`, and a package that cannot be patched with `doc_save_fidelity_refused`, which leaves the opened file untouched and reports `fidelity: model_only` (`botserver/crates/botdocs/src/storage_save_back.rs`, `storage_save_back_error.rs`). Any other format keeps the Docs copy and says so |
| **Track Changes** | Record edits as suggestions rather than applying them silently. Accepting or rejecting all changes is admin-only: non-admins receive a typed `403 docs_acl_denied` with reason `insufficient-role`, and an unresolved role is denied as `no-identity`. The role is resolved by the server from RBAC group membership, never from the request |
| **Compare Documents** | Diff two documents against each other |
| **Version history** | Browse and restore earlier states |
| Activity log | What happened to the document, when, and from which address. `GET /api/activity` rows include a nullable `ip` taken from the request's peer address; rows written before the field existed return `null` |
| Export | Toolbar Export menu downloads the active document as `.docx`, `.odt`, `.pdf`, `.html`, Markdown or plain text; if the document has no stored copy the editor content is exported instead. Every format is authorized against the document's object role before any content is loaded: a caller without sufficient role gets `403` with `code: docs_acl_denied` and no document data, and a document with no stored grants stays owner-only |

### Structure and content

| Capability | Notes |
|---|---|
| Table of Contents | Generated navigation for the document |
| Header & Footer | Page furniture |
| Insert Table / Image | Structured and visual content. The Insert Table dialog is a named modal with Rows focused on entry: Tab/Shift+Tab cycle its controls, and Escape cancels it — focus returns to the toolbar button, the document selection is kept, and nothing is inserted, saved or closed |
| Insert Equation | Equation editor opened from the toolbar's equation button: a symbol palette and six templates (fraction, root, integral, sum, matrix, cases) with a LaTeX-style input and live MathML preview. Equations are inserted inline or as display blocks with an accessible description; display equations are numbered per section with right-aligned numbers, and a reference picker inserts cross-references that update on demand. An equation list searches, re-edits, renumbers and deletes equations. LaTeX source is kept as a searchable, re-editable attribute. DOCX OMML round-trip, server persistence and print-quality layout are not implemented |
| Document structure | The toolbar's **Document structure** button opens a dialog with six panels. Numbering applies style-bound multilevel numbers (decimal or legal, with restart-per-higher-level and continue-previous options) as in-document attributes. Captions number figures and tables automatically and regenerate a Table of Figures and Table of Tables in place. Cross-reference fields point to headings, bookmarks, figures and tables and resolve to a number, text or both; a fields panel edits targets and a single Update-all pass refreshes every field. Each edit is one undoable commit that preserves contenteditable markup. A **Page numbers** panel chooses footer/header placement, a starting number and a format (1, Page 1, Page 1 of N), writing a `{page}`/`{pages}` template into the document header/footer zone; the PDF renderer substitutes real page numbers, DOCX writes PAGE/NUMPAGES fields and honours the start number. Page cross-references resolve to the page each heading/caption lands on in the computed editor layout, recalculated after edits. The exported file may paginate differently from the editor, and HTML/Markdown/Text exports cannot paginate; both limits are disclosed before export. Leader dots remain unimplemented |
| Templates and forms | A toolbar workspace with four panels. **Templates** provides a searchable gallery of five built-in documents (blank, formal letter, meeting notes, project report, invoice) with a preview and local insertion. **Content controls** insert plain-text, dropdown, date, checkbox and repeating-section fields with an inspector for label, options, default and required state, and validation before use. **Mail merge** accepts pasted or uploaded quoted CSV, maps columns to document fields, previews individual records with next/previous, and runs a local merge into a combined document preview. **Protect document** previews form/comment-only editing with a banner and blocked body input; signature and redaction markers are shown as explicit previews. All state is document-scoped browser storage labelled "Local only — not saved to the server": real DOCX content-control round-trip, signing, irreversible redaction, server submission and server-enforced permissions are not implemented |
| Pages and layout (computed) | An experimental **Pages and layout** workspace adds a local preview pagination engine. A deterministic pass maps line boxes to pages with y-offsets; editing repaginates while reusing unchanged page boxes. Page setup covers paper size, orientation, margins, gutter, mirrored margins and 1–3 columns, with section breaks that can restart numbering and carry their own headers/footers. Headers/footers support first/even/odd variants and fields (page X of Y, date, title, author, watermark) computed from the real pages. Keep rules (keep-with-next, keep-lines-together, widow/orphan, table-row split, inline/float anchoring) are applied by the pass, and footnotes stay on their computed page. Explicit page breaks only start a new page when the current page has content, so leading, consecutive and trailing breaks add no blank page; a keep-with-next heading before an explicit break stays on the preceding page, while a heading before ordinary content moves with it. The preview, the PDF exporter and its server pagination preview follow the same page-break and keep-with-next contract (`botui/ui/suite/docs/modules/78_layout_paginate.js`, `botserver/crates/botdocs/src/pdf/flow.rs`, `pdf/layout.rs`, `pdf/portable_pagination.rs`). Thumbnails, go-to-page, the current-page indicator and a print-preview overlay are all driven by the computed layout, not a stored counter, with a layout inspector showing sections, geometry and per-page line counts. State is document-scoped browser storage under `docs-layout:<docId>` and labelled a local preview: the workspace is not the PDF renderer; export uses the server's print-quality, tagged PDF writer. |
| Document model inspector | An experimental **Document model inspector** (Ctrl+Alt+M) exposes a local, versioned structured projection of the document: eight typed block kinds and seven inline marks with stable IDs preserved across split/merge/paste and an explicit re-anchor on replace. Every edit goes through a single operation log carrying author, timestamp, sequence and an inverse, with per-author undo/redo so one collaborator's undo never reverts another's. HTML, Markdown and JSON are generated one-way from the schema as previews, with a paste-normalisation preview, selection summary and an inspector tree/op-log view. The model and its per-author operation log are persisted server-side as one versioned sidecar per document (`GET|PUT /api/docs/:id/model`); browser storage is only the first paint, and a stale write is refused with `409 stale_version`. The legacy editor still writes whole HTML as the body, and server-side validation and merge of the text-operation stream and a DOCX/ODT round-trip of the model are not implemented |
| Insert Footnote / Endnote | Scholarly referencing |
| Insert Page Break | Page control |
| From Template | Start from an existing template |

### Collaboration

| Capability | Notes |
|---|---|
| Collaborators & follow | See who is in the document and follow their cursor |
| Comments | Discussions attached to a position in the text |
| Review workflow | The **Review changes** toolbar workspace provides in-context change balloons with author, time and insert/delete/format type. Accept or reject each change independently — neighbouring changes are untouched and the action is individually undoable — or act per author. Five view modes cover all markup, simple markup, no markup, original and final; **Suggestion mode** records edits without applying them and **Protect (comments only)** blocks content edits. Comments are threaded and anchored to a stable id + offset so a mid-paragraph thread survives edits above it; replies, resolve/reopen, @mention chips and open/mine/mentions filters are supported through a focus-trapped composer instead of a native prompt. **Compare documents** builds a redline with per-hunk accept/reject and a merge preview, and a review dashboard summarises author counts, unresolved threads, time in review and sign-off. A permissions matrix previews owner/editor/commenter/viewer capabilities; the matrix is served by `GET /api/docs/:id/permissions`, the review status, reviewer and decision comment are persisted server-side (`GET|POST /api/docs/:id/review`), and every transition is authorized against the persisted matrix. A decision made while the connection is down is kept in the browser and replayed when it returns: the server rebases it onto the current status (`POST /api/docs/:id/review/replay`) and reports a conflict instead of overwriting a peer's review. Browser storage remains the first paint for the panel's view mode. Simultaneous autosaves are guarded at block granularity: each save reads the current revision, merges independent top-level paragraphs/tables/comments, keeps both revisions when the same block moved on, and reports the conflict instead of painting a clean save; a version mismatch keeps the local draft. The save carries that revision as `expected_version` and the server refuses a stale one with `409 doc_save_version_conflict` plus the current revision and body, which the editor merges and retries; for a virtualized body the editor identifies blocks by stable save id and computes a `block_patch` carrying only the changed top-level blocks (`botui/ui/suite/docs/modules/94d_virtual_revision.js`, `96_virtual_integration.js`), sends it through the normal save/autosave route, and falls back to the whole body when the captured body or a conflict merge no longer matches the model (`02a_save_conflict.js`); the server applies it all-or-nothing with the same version gate (`semantic::patch::apply_block_patch`, `storage_save_version::versioned_block_patch`, `handlers_api/save_block_patch.rs`) and refuses an invalid patch with `doc_save_block_patch_invalid`, while a 409 still merges and retries with the whole body. Mention notifications and merged change tracking across browser-side suggestions are not implemented; pending DOCX text revisions are handled server-side as described in the next row |
| **DOCX tracked changes** | The Review changes workspace embeds a **DOCX tracked changes** panel (`botui/ui/suite/docs/modules/59_docx_revisions.js`) for a DOCX package saved in Docs. It loads `GET /api/docs/:id/revisions?view=markup`, shows Original and Final previews and each pending insertion/deletion with author, date and text, and offers **Accept** / **Reject** per revision. A decision posts to `POST /api/docs/:id/revisions/decide` with the loaded version as `expected_version` and refreshes the revision view; the panel distinguishes **Revision saved**, **Preview only — not saved**, **Preview unavailable — your draft is unchanged**, **Browser preview unavailable — showing the server calculation**, **Ignored a late preview response** and **No DOCX revisions pending**. The original and final Review view modes request the matching revision view; the other modes request `markup`. Browser preview runs in a Web Worker with `botooxml.wasm` (`GBRV1` codec, UTF-8 byte offsets) and falls back to the server revision calculation when the worker is unavailable, disabled or fails; previews never save. Decisions require the persisted review matrix's `review` capability (owner/editor by default); tracked-replacement writes require `edit`. The server binds the author and server date, refuses stale versions, Drive-bound packages, header/footer zones, fields, moves, overlapping revisions and invalid selections without changing the document, and advances the stored DOCX package/body/version only on a changed write. The controller also exposes `POST /api/docs/:id/revisions/track` for recording one replacement inside a plain run, but the panel has no control that calls it; header/footer story tracking and tracked moves are not implemented. See the [Docs API](../../08-rest-api-tools/docs-api.md#docx-tracked-text-revisions) for payloads and refusals |
| Presence | Collaborator indicators when a realtime collaboration endpoint is configured; the shipped server exposes REST presence/comments and no `/ws/{app}` collaboration socket, so the editor reports offline instead of retrying a missing route |

### Sharing

The Share control opens the shared access dialog (people grants, public links,
ownership transfer). A **public link** is read-only by design:

| Behaviour | Where it is implemented |
|---|---|
| The dialog mints a token and copies `…/suite/docs/shared.html?link=<token>` | `botui/ui/suite/js/collab-share.js` (`POST /api/collab/links`), `botui/ui/suite/docs/shared.html` |
| Opening the link renders the document in a standalone viewer with **no toolbar and no editor**, marked **Read-only** | `botui/ui/suite/docs/shared-viewer.js` |
| The server resolves the token — never a document id in the URL — and returns the document shell with `read_only: true`; the body itself is released only to roles with source capability | `GET /api/docs/shared/:token` in `botserver/crates/botdocs/src/shared_link.rs` |
| A **viewer** link returns document metadata with an empty `content` field — the editable HTML source never leaves the server. `commenter`, `editor` and `owner` links still receive it, and an unrecognised role fails closed | `role_allows_source` / `body_for_link` in `botserver/crates/botdocs/src/shared_link.rs` |
| Token shape and expiry are re-checked at the body boundary, so a malformed token or an expired link yields no source bytes; expired, revoked and unknown links still answer `404` | `body_for_link` in `botserver/crates/botdocs/src/shared_link.rs` |
| The link cannot write: every mutating Docs route requires a signed-in `DocUser`, and the token route is declared a capability (read methods only) | `botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs` |
| Docs can set an optional expiry date before minting; role, expiry, help text and **Create link** live in a fixed footer below the scrollable body, so the action stays visible and clickable from desktop down to a 390px phone | `botui/ui/suite/docs/modules/15_readonly.js` |
| The Share button shows a dot while a read-only link is active | `botui/ui/suite/docs/modules/15_readonly.js` |

Links can be revoked in the same dialog; expired, revoked and unknown tokens all
answer `404`, so a link never reveals whether a document exists.

A people grant also reaches the document storage: once `POST /api/collab/permissions`
resolves a caller, the Docs loader reads the saved document from the owner's
namespace instead of only the caller's, so the grantee can open the shared
document. The Share dialog binds to the active Docs window, so the grant and
public links address the document the user can actually see, not an unrelated
editor window earlier in the desktop DOM.

### References and AI

| Capability | Notes |
|---|---|
| Citations & References | Source management inside the document |
| AI Assistant | Ask for edits and improvements in natural language. When the deployment has no LLM configured the panel says the document was not changed and points at the matching control — it never returns a fake rewrite, translation or summary. Summarize falls back to an honest excerpt of the selection. |

Before selected text is sent, the assistant shows the endpoint the server will
really call: host, provider, the configured region when one is recorded, the
document classification and the size of the passage. The send waits for an
explicit consent; editing the passage clears that consent. A destination that
is disallowed for the classification, or that cannot be confirmed, leaves the
text in the editor. The destination comes from the same `ModelSettings` read as
the AI request (`botserver/crates/botdocs/src/handlers_api/ai.rs`), the form
carries it (`botserver/crates/botdocs/src/ui_fragments/toolbar.rs`), and the
policy and notice live in
`botui/ui/suite/docs/modules/04d_ai_destination_policy.js` and
`04d_ai_destination_notice.js`.

Localisation ships with `en` and `pt-BR`.

## Translation workspace

The Docs sidebar carries one **Translation workspace** button (`docsTranslationBtn`
in `botui/ui/suite/docs/docs.html`) that reveals a hidden panel and builds it on
first open (`botui/ui/suite/docs/modules/40_translation_workspace.js`). The panel
has three text inputs — **Source language**, **Target language** and an optional
**Glossary** — and the actions **Detect language**, **Create draft**, **Translate**
and **Approve**.

The feature behind it is a review workspace, not a one-shot translate call. A
document or a chat turn becomes a *draft*: the source is sanitised, split into
segments, and each segment carries its own target text and the glossary terms it
honoured. Approving a draft snapshots every segment into a numbered version that
stays restorable — restoring an earlier version writes a new one instead of
overwriting history.

| Limit | Value |
|---|---|
| Longest source text | 40 000 characters (`MAX_SOURCE_CHARS`) |
| Most segments per draft | 400 (`MAX_SEGMENTS`) |
| Longest title | 120 characters (`MAX_TITLE_CHARS`) |
| Targets accepted | `en`, `pt-BR`, `es`, `fr`, `de`, `it`, `ru`, `ja`, `zh-CN`, `ko` (`detect::targets()`) |

### Two independent axes

The *workspace* status (`draft` or `approved`) belongs to the reviewer and says
whether the text was signed off. The *run* state says what the engine is doing,
and it is the axis a client polls:

| Run state | Meaning |
|---|---|
| `queued` | the request landed; nothing has been sent to a provider |
| `running` | the model is answering |
| `done` | terminal state; `GET …/result` is available |
| `failed` | terminal state, with a typed `failure.reason` |
| `cancelled` | terminal state; a cancel that arrives while the model answers wins, and the text it produced is not written back |

A run may move from `queued` to `running`, `failed` or `cancelled`, and from
`running` to `done`, `failed` or `cancelled` (`can_transition` in
`botserver/src/main_module/translation/job.rs`). `running → running` is legal on
purpose: a request that died mid-run leaves a row behind, and the next request
for that job continues it instead of being locked out.

### Run routes

`botserver/src/main_module/translation/handlers.rs` mounts the workspace under
`/api/translation`, authenticated and scoped to the caller:

| Route | Effect |
|---|---|
| `POST /api/translation/jobs` | start a job: sanitise and segment the source, detect its language, queue the run |
| `POST /api/translation/jobs/:job_id/translate` | execute a queued job, charging the run against the caller's budget |
| `GET /api/translation/jobs/:job_id/status` | the state a client polls: `{job, states}` |
| `POST /api/translation/jobs/:job_id/cancel` | stop a queued or running job; a repeated cancel answers the cancelled job with `idempotent: true` |
| `GET /api/translation/jobs/:job_id/result` | the finished run: every segment with its source and target, plus the glossary terms it honoured |
| `GET /api/translation/jobs/:job_id/stream` | the run as server-sent events |

The stream emits `segment` (one finished slice), `budget` (the spend so far),
`error` (a typed `code`) and `done` (the summary), with a keep-alive; it is read
with `fetch`, because an `EventSource` cannot carry the bearer token. A draft with
nothing left to translate answers `translation_nothing_pending` instead of opening
a stream that would never emit a segment.

The rest of the family — `GET /api/translation/strategies`, `POST
/api/translation/detect`, the draft list and reads, `PATCH
/api/translation/segments/:segment_id`, the glossary routes, the version routes
and `GET /api/translation/budget` — is listed in the [generated REST
reference](../../08-rest-api-tools/generated/api-translation.md).

### Starting twice creates one job

`POST /api/translation/jobs` fingerprints the request — owner, canonical text
(CRLF normalised and trimmed), target language, mode, the sorted glossary ids and
the sorted per-request terms — with SHA-256 and stores it in
`translation_jobs.idempotency_key` (`fingerprint` in `job.rs`). A partial unique
index, `(owner_id, idempotency_key) WHERE idempotency_key <> ''` (migration
`6.9.30-translation_run_state`), makes a repeated request answer the job it
already started with `created: false`, instead of translating — and charging — a
second time. Ordering of the glossary selection does not matter, because the sets
are sorted before hashing.

The mode decides the default strategy and whether terminology is mandatory:
`fast` (the default) is one pass, `faithful` rereads the result against the source
and refuses to start without a glossary or at least one term.

### Typed refusals

Every refusal carries a `code` the client branches on; the workspace's own
sentence is the `error` field, and a provider's message never reaches the caller.

| Code | Status | Cause |
|---|---|---|
| `translation_unauthenticated` | 401 | the request carries no verified identity |
| `translation_empty_source` | 400 | the sanitised text is empty |
| `translation_source_too_long` | 400 | more than 40 000 characters |
| `translation_too_many_segments` | 400 | the text splits into more than 400 segments |
| `translation_unknown_mode` | 400 | `mode` is neither `fast` nor `faithful` |
| `translation_unknown_strategy` | 400 | `strategy` is not one of the picker's options |
| `translation_glossary_required` | 422 | a `faithful` run without a glossary or a term |
| `translation_glossary_not_found` | 400 | a selected glossary is not the caller's |
| `translation_unsupported_target` | 422 | the target is not one of the ten; the body also carries `allowed[]` |
| `translation_budget_exhausted` | 429 | the run's cost cap stopped it; the body carries `cap_micro` and `spent_micro` |
| `translation_provider_unavailable` | 503 | no provider is configured for this bot or deployment |
| `translation_failed` | 502 / 500 | the model failed, or the workspace failed (the cause is logged, never returned) |
| `translation_not_found` | 404 | the draft is not the caller's or does not exist |
| `translation_busy` | 409 | the job is already running |
| `translation_already_finished` | 409 | the job is `done`; a translate request answers the finished job instead of a second run |
| `translation_cancelled` | 409 | the job was cancelled |
| `translation_not_ready` | 409 | `GET …/result` before the run reached `done` |

An unsupported target is a well-formed request asking for a value the workspace
does not support, so it answers `422` and lists what it would have accepted; a
malformed request answers `400`. A regional spelling resolves to its base
language (`en-GB` and `PT_br` both resolve, `zh-hans` becomes `zh-CN`), so a
supported request is never refused for its spelling.

### Budget

Cost is charged in micro-USD per translated batch; `cap_micro == 0` means
unlimited. `POST …/translate` accepts `max_cost_micro`, and the stricter of that
value and the deployment's cap applies to the run. A cancelled run writes no
result back, and a run that stops on its cap is saved as `failed` with reason
`budget_exhausted` while the response is the `429` above.

### What the shipped panel does not do

The panel is a shell around the routes, not a working translator. Its three
inputs are languages and a glossary name; it has no field for the text to
translate.

| Gap | Evidence |
|---|---|
| A draft cannot be created from the panel | The submit handler posts `source_text` (the *source-language* field) and `glossary_id`, while `StartBody` reads `text` and `glossary_ids`, so the route sees an empty body and answers `translation_empty_source` |
| Detect is sent a language, not text | The Detect handler posts the source-language field as `text`; `POST /api/translation/detect` answers the detected language of that string, not of the document |
| The event stream is never opened | `GET …/stream` is written for a client that reads it with `fetch`; the panel calls the synchronous `…/translate` route instead |
| A reload loses the draft being edited | The panel keeps `jobId` and the segments in one in-memory `state` object, so nothing is restored after a refresh; `GET …/status` still reports the run's state |

## What changed in this page

Earlier revisions listed a precise feature matrix — font size ranges, alignment options, a fixed set of formatting buttons — presented as finished behaviour. Those specifics could not be verified against the shipped editor, so they have been replaced with the capability list above, which is taken from the actual toolbar and module layout.

## Opening it

Docs is a **preview** application and is additionally gated behind Preview mode as an in-test app. Turn on the **Preview** switch in the left sidebar, then open **Docs** from the app menu.

## When to use something else

| Need | Use |
|---|---|
| A supported rich document, today | [Paper](./paper.md) — also preview, but the simpler authoring surface |
| Tables of data rather than prose | [Sheets](./sheet.md), the most advanced preview app |
| Presentations | [Slides](./slides.md) — also in test |

## See Also

- [Paper](./paper.md) - Notes and documents
- [Slides](./slides.md) - Presentations (in test)
- [Office fidelity contract](./office-fidelity.md) - What a save preserves in DOCX/PPTX/XLSX
- [Explorer](./drive.md) - Where documents are stored
- [Apps overview](./) - Stability classification for the whole suite

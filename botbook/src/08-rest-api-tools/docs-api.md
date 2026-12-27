# Docs API 🟡 BETA

> **The HTTP contract behind the Docs word processor.** The route list is
> generated from the router — [API / docs](./generated/api-docs.md) — and this
> page explains the bodies, the answers and the cases in which a route refuses.

The crate is `botserver/crates/botdocs/`. All `/api/docs/*` handlers derive
their namespace from the verified owner; the router is mounted with
`docs_user_middleware` (`botserver/src/docs/user_middleware.rs:17-26`), and a
request without a verified principal is refused before any handler runs with
`401 {"error": "authentication required"}`
(`botserver/crates/botdocs/src/auth.rs:89-115`). The whole family is gated on
the `docs` feature (`botserver/src/main_module/routes/feature_merge_office/sub_routes.rs:141-214`).

Documents are stored as HTML strings in Drive under the owner's namespace, not
as ProseMirror JSON. `Document.content` is markup; every renderer converts it.

## Route families

| Family | Routes |
|---|---|
| Documents | `GET list`, `GET search`, `GET load`, `GET :id`, `GET new`, `POST new`, `POST save`, `POST autosave`, `POST history`, `POST delete`, `POST open-from-drive` |
| Anonymous read | `GET /api/docs/shared/:token` |
| Citation search | `GET /api/docs/kb/search` |
| AI | `POST ai`, `POST ai/{summarize,expand,improve,spellcheck,review-pair,simplify,translate,custom}` |
| Export / import | `GET export/{pdf,docx,odt,md,html,txt}`, `POST import`, `GET /api/files/office-preview` |
| Comments | `POST comment`, `POST comment/{reply,resolve,delete}`, `GET comments` |
| Track changes | `POST track-changes/enable`, `POST track-changes/{accept-reject,accept-reject-all}`, `GET track-changes` |
| DOCX revisions | `GET :id/revisions`, `POST :id/revisions/track`, `POST :id/revisions/decide` |
| Structure | `POST toc/generate`, `POST toc/update`, `POST outline`, `POST compare`, `GET :id/ast` |
| Notes and styles | `POST footnote`, `POST footnote/update`, `POST footnote/delete`, `GET footnotes`, the same four for `endnote`, `POST style`, `POST style/update`, `POST style/delete`, `POST style/apply`, `GET styles` |
| Templates | `GET template/{blank,meeting,report,letter}` |
| Collaboration | `GET :id/{collaborators,presence,typing,selections}`, `GET mentions/:user_id`, `GET /ws/docs/:doc_id` |

`GET /api/docs/:id` and the static template paths share the `/api/docs/` prefix;
Axum resolves the literal segments first, so `template/blank` is never read as
a document id.

## Document payloads

A `Document` (`botserver/crates/botdocs/src/types_core.rs:220-246`) has
`id, title, content, owner_id, storage_path, created_at, updated_at,
collaborators[], version` plus the optional `track_changes, comments, footnotes,
endnotes, styles, toc` arrays and `track_changes_enabled`. A listing row is a
smaller `DocumentMetadata`: `id, title, owner_id, created_at, updated_at,
word_count, storage_type` (`types_core.rs:249-257`).

### List and search

`GET /api/docs/list` reads every document in the caller's namespace, appends the
documents shared with the caller and answers a **bare JSON array** of
`DocumentMetadata`, newest first. No `page`, `limit`, `sort` or `order`
parameter is read (`handlers_api/crud.rs:222-278`).

`GET /api/docs/search?q=<text>` filters that same listing by a case-insensitive
substring of the **title** and also answers a bare array
(`handlers_api/crud.rs:280-305`). It does not search body text; the structured
search is `GET /api/docs/kb/search`.

### Load, save and delete

| Route | Body | Answer |
|---|---|---|
| `GET /api/docs/load?id=<id>` | — | `Document`; `400` without `id`, `404` unknown |
| `GET /api/docs/:id` | — | `Document`; same resolution |
| `POST /api/docs/save` | `DocsSaveRequest` | `DocsSaveResponse`; `409` when `expected_version` is stale |
| `POST /api/docs/autosave` | `DocsSaveRequest` | Same handler, same answer, same `409` |
| `POST /api/docs/delete` | `{"id": "…"}` | `{"id": "…", "success": true}` |

`DocsSaveRequest` is `{id?, title?, content, mode?, drive_source?,
expected_version?}` (`types_core.rs:355-394`). `title` is optional: an empty
title keeps the stored one, which is what the editor's keystroke autosave
relies on. `mode: "append"` concatenates `content` to the stored body instead of
replacing it. The id `"current"` is reserved and answers `400`.

`expected_version` is optional optimistic concurrency (#3710). The editor sends
the sidecar `version` it loaded; the save is written only when the stored
version still equals it. A stale value writes nothing and answers `409` with
`code: "doc_save_version_conflict"`, `expected_version`, `current_version`,
`current_content`, `current_title` and `current_updated_at`, so the client can
merge that body and retry from `current_version`. Omitting the field (or sending
`null`) keeps the historical unconditional write, which is what every
non-editor caller — chat `docs.update`, imports, comments — relies on.

A save by a collaborator writes the owner's copy only when the grant allows
editing; a commenter or viewer is refused rather than given a divergent private
copy (`handlers_api/crud.rs:33-71,101-143`). `POST /api/docs/history` takes
`{"id": "…", "action": "undo"|"redo"}` and returns the restored `Document`, or
`204` when the in-memory stack has nothing to walk
(`handlers_api/history.rs:14-61`). That stack lives in process memory: after a
restart there is nothing to undo.

### Create and open from Drive

`GET /api/docs/new` returns a fresh, unsaved `Document`. `POST /api/docs/new`
accepts `{title?, content?}` (`CreateDocumentRequest`), persists it and returns
the `Document` with the id a deep link can open
(`handlers_api/crud.rs:185-220`).

`POST /api/docs/open-from-drive` accepts `{bucket, path}`. The bucket is only a
request: it is validated against the caller's tenant before the object is read,
and a foreign bucket answers `403` (`handlers_api/crud.rs:456-`). Binary office
formats are converted to HTML; `.txt`, `.md` and `.html` are used as-is.

### Shared link (anonymous)

`GET /api/docs/shared/:token` is the only read side that does not require a
`DocUser`. A valid token returns
`{id, title, content, read_only, role, updated_at}` where `read_only` is always
`true` and `role` is the role recorded on the link. An unknown, wrong-type or
expired token answers the same `404` — no existence hint
(`botserver/crates/botdocs/src/shared_link.rs:55-64,91-151`).

### Citation-only KB search

`GET /api/docs/kb/search?q=<text>&limit=<n>` searches the in-process index built
from saved and ingested documents. Hits are permission-filtered by tenant and
document ACL and contain citation identity only — never document bytes. `q` is
required (whitespace-only is rejected), `limit` defaults to 10 and is capped at
50; the answers are fixed: `query is required`, `limit must be between 1 and 50`
(both `400`) and `authentication required` (`401`). The body is
`{hits, found, not_found, message}`: each hit carries `id, document_id, file,
version, source_ref, section, score, citation` (the citation label is
`file · source · [section] · vN`), `found` is true when hits exist, `not_found`
is its inverse, and `message` is `Found N cited passage(s).` or
`Not found in the knowledge base.` (`handlers_api/kb_search.rs:103-180`).

## AI

There are two contracts in this family, and they differ.

**`POST /api/docs/ai`** accepts `DocsAiRequest`: optional `command`, `action`,
`text`, `extra`, `selected_text`, `doc_id`, `prompt`
(`types_core.rs:317-334`). The editor posts `{id, action, prompt}`. The answer is
`{"response": "…"}` (`DocsAiResponse`). When no LLM is configured the handler
still answers `200` with a plain-language explanation of what it could not do;
it never fabricates a rewrite (`handlers_api/ai.rs:129-198`).

**`POST /api/docs/ai/{summarize,expand,improve,simplify,translate,custom,spellcheck}`**
accept `AiRequest`: `document_id`, `prompt`, `action`, optional `selected_text`
and `translate_lang` (`types_core.rs:279-288`). Text actions answer a wrapper
`{result, content, error?}` where `result` is `"success"` or `"unavailable"`;
`spellcheck` answers `{corrections: [{from, to}], error?}`. Without a provider
every non-summarize action returns the input unchanged and sets `error`, and
`summarize` falls back to a 200-character excerpt
(`handlers_api/ai.rs:200-330`).

`POST /api/docs/ai/review-pair` returns the review findings type
(`handlers_api/review_pair.rs`). None of these routes mutates the document.

## Export and import

Each export takes only `?id=<document id>` and streams the file — there is no
JSON envelope with a `download_url`:

| Route | Content type | Notes |
|---|---|---|
| `export/pdf` | `application/pdf` | `html_to_pdf` bytes |
| `export/docx` | Word package | Honours the preserved `.docx` package; rebuilds from HTML only when that path fails |
| `export/odt` | ODF package | Built from the HTML model |
| `export/md` | `text/markdown; charset=utf-8` | `attachment` |
| `export/txt` | `text/plain; charset=utf-8` | `attachment` |
| `export/html` | `application/octet-stream` | `attachment` plus a sandbox CSP; the title is escaped |

Every format authorizes the caller against the document's object role before
content is loaded. A caller without the role gets
`403 {"error": "Document not found or access denied", "code": "docs_acl_denied",
"reason": "…"}` and no document data; unresolved roles and permission-store
failures deny as well (`handlers_api/export.rs:43-360`,
`handlers_api/export_acl.rs`). A document with no stored grants stays
owner-only.

`POST /api/docs/import` is `multipart/form-data` with one `file` field. The
extension, the declared content type and the magic bytes must agree; macro
parts are stripped before conversion. Secrets and PII are redacted from the
converted content before the document is saved or projected to the KB; only the
number of findings is logged, never the matched value. It returns the created
`Document` plus a `notices` array when executable parts were removed
(`handlers_api/import.rs:94-300`, `import_security.rs:258-280`).

`GET /api/files/office-preview` renders an office file for the app's preview
pane; it is registered by the Docs router
(`botserver/crates/botdocs/src/lib.rs:67-70`).

## Comments

Bodies are anchored by character offsets, not by a rich-text position object:

| Route | Body | Answer |
|---|---|---|
| `POST /api/docs/comment` | `{doc_id, content, position, length}` | `{success: true, comment}` |
| `POST /api/docs/comment/reply` | `{doc_id, comment_id, content}` | `{success: true}` |
| `POST /api/docs/comment/resolve` | `{doc_id, comment_id, resolved}` | `{success: true}` |
| `POST /api/docs/comment/delete` | `{doc_id, comment_id}` | `{success: true}` |
| `GET /api/docs/comments?doc_id=<id>` | — | `{comments: [DocumentComment]}` |

A `DocumentComment` is `{id, author_id, author_name, content, position, length,
created_at, updated_at, replies[], resolved}`
(`types_core.rs:19-42`, `handlers_api/comments.rs:17-240`). The list route reads
`doc_id` from the query string, not `document_id`.

## Track changes

`POST /api/docs/track-changes/enable` takes `{doc_id, enabled}` and returns
`{success: true, enabled}`. `accept-reject` takes
`{doc_id, change_id, accept}` with a **boolean** `accept` (not an
`action: "accept"` string) and returns `{success: true}`. `accept-reject-all`
takes `{doc_id, accept}`, requires an admin role, and answers `403` for a
non-admin or an unresolved caller. `GET /api/docs/track-changes?doc_id=<id>`
returns `{changes, enabled}` with `TrackChange` rows
(`types_core.rs:5-16`, `handlers_api/track_changes.rs:99-280`).

## DOCX tracked text revisions

These routes (#4830) operate on pending WordprocessingML text revisions in the
stored DOCX package (`word/document.xml`) of a document saved in Docs. They are
separate from the JSON `track-changes` family above. The pure resolution rule is
`botooxml::text_revision::resolve_text_revision`; the native server wraps it
with XML scan/rewrite in `botdocs::docx_fidelity::revisions`, and the WASM build
exports the same rule through `gb_resolve_text_revision` with the bounded
`GBRV1` line codec.

| Route | Body / query | Contract |
|---|---|---|
| `GET /api/docs/:id/revisions?view=markup\|original\|final` | `view` defaults to `markup` | Returns `{id, view, version, revisions}` where `revisions` is `{part, original_text, final_text, pending[], paragraphs[]}`. `pending[]` items carry `part, paragraph, revision_id, kind` (`insert`/`delete`), `author, date, text, bold, italic, underline, markup_start, markup_end`; paragraphs carry `index, original_text, final_text, markup_text, runs[], revisions[]`, and runs carry `text, bold, italic, underline, protected, mark {kind, id} \| null`. A bad view answers `400 docx_revision_invalid_view`. This is a read: any caller who can resolve the document (owner or ACL view grant) may read it. |
| `POST /api/docs/:id/revisions/track` | `{paragraph, start, end, replacement, expected_version?}` | Requires `Capability::Edit` under the persisted review matrix. `start`/`end` are UTF-8 byte offsets in the paragraph's displayed text. Tracks one replacement inside a single plain run: splits prefix/tail, emits `w:del` (`w:delText`) for removed text and `w:ins` (`w:t`) for the replacement with new numeric `w:id`s, preserving run properties, whitespace and XML escaping. The author is the authenticated user's display name and the date is server UTC; the replacement is limited to 8192 bytes. Answers `{id, changed, version, previous_version, revisions}`. |
| `POST /api/docs/:id/revisions/decide` | `{revision_id, kind, decision, selection_start?, selection_end?, expected_version?}` | Requires `Capability::Review`. `kind` is `insert` or `delete`; `decision` is `accept` or `reject`. An accepted insertion becomes ordinary text, a rejected insertion is removed, an accepted deletion is removed, and a rejected deletion becomes ordinary `w:t` text. Neighbouring revisions stay pending. Answers the same `DocxRevisionResponse` shape. |

**Scanning and refusals.** Scanning rejects tracked moves (`w:moveFrom`,
`w:moveTo`) as `unsupported-move`, nested/overlapping revisions as
`overlapping-revision`, duplicate or missing `w:id`s, fields as
`protected-field`, and unsupported markup. Tracking also refuses selections that
cross more than one run, protected fields, or `rPrChange`. A decision with no
matching revision id/kind answers `404 revision-not-found`; a decision that
changes nothing answers `changed: false` and writes no object. The shared
resolver has a 1 MiB text limit per paragraph request.

**Persistence, ownership and failures.** A write reuses the owner namespace,
document save lock, optimistic version check, Drive-binding refusal and
package/fingerprint persistence used by story saves. A stale `expected_version`
answers `409 doc_save_version_conflict` with the current revision and body; a
document still bound to a Drive source answers `409 docx_revision_drive_bound`;
a document whose HTML carries header/footer editor zones answers
`409 docx_revision_editor_zones`; invalid ids answer
`400 docx_revision_invalid_document_id`; a missing document or package answers
`404`; unreadable packages and conversion failures answer `422`; storage failure
answers `502 docx_revision_storage_failed`; an unreadable permission store
answers `500 docx_revision_permissions_failed`. Ownership is resolved as the
caller's own document (`owner`) or the ACL owner plus the caller's role (default
`viewer` when no role row exists), then the persisted permission matrix decides
`edit`/`review`; a denial answers `403 docs_acl_denied` with
`reason: "insufficient-role"` and no document id. A changed write rewrites the
DOCX package, re-renders HTML, updates metadata and increments the document
version. Refused or no-op calls leave the stored body, metadata and package
byte-identical. There is no separate audit object for revisions; failures are
logged server-side while the existing document version/history remains the
record of successful writes.

**Browser preview path.** The Docs review panel loads `GET …/revisions?view=markup`
and previews through a classic Web Worker (`docs-revisions-worker.js`) running
`botooxml.wasm` with the `GBRV1` codec; offsets are converted from DOM
characters to UTF-8 bytes (`docs-revisions-codec.js`). If the worker is absent,
disabled, fails, times out or returns an unsupported result, the controller
falls back to the authorized server `GET /api/docs/:id/revisions?view=…`
calculation. Preview responses never report `saved`; only the explicit
`POST …/revisions/decide` write changes server state. A late preview response
whose selection, serial or revision token moved on is ignored.

## Table of contents, outline, notes and styles

| Route | Body | Answer |
|---|---|---|
| `POST /api/docs/toc/generate` | `{doc_id, max_level, show_page_numbers, use_hyperlinks}` | `{toc: TableOfContents}` |
| `POST /api/docs/toc/update` | `{doc_id}` | Regenerates with the stored options, `{toc}` |
| `POST /api/docs/outline` | `{doc_id}` | `{items: [OutlineItem]}` |
| `POST /api/docs/compare` | `{original_doc_id, modified_doc_id}` | `{comparison: DocumentComparison}` |
| `POST /api/docs/footnote` | `{doc_id, content, position}` | `{success: true, footnote}` |
| `POST /api/docs/footnote/update` | `{doc_id, footnote_id, content}` | `{success: true}` |
| `POST /api/docs/footnote/delete` | `{doc_id, footnote_id}` | `{success: true}` |
| `GET /api/docs/footnotes?doc_id=<id>` | — | `{footnotes: [Footnote]}` |
| `POST /api/docs/style` | `{doc_id, style}` | `{success: true, style}` |
| `POST /api/docs/style/apply` | `{doc_id, style_id, position, length}` | `{success, style, position, length}` |
| `GET /api/docs/styles?doc_id=<id>` | — | `{styles: [DocumentStyle]}` |

The endnote routes mirror the footnote ones. Footnotes are numbered `1, 2, …`
and endnotes use Roman numerals (`handlers_api/notes.rs:18-70`). TOC entries are
built from `<h1>`…`<hN>` tags in the stored HTML and carry `text`, `level`,
`position` (`handlers_api/toc.rs:10-130`); `OutlineItem` adds `id`, `length`
and `style_name` (`types_core.rs:114-121`). `DocumentComparison` reports
`differences[]` and a `summary` with `insertions/deletions/modifications/
total_changes` (`types_core.rs:124-148`). The style body is a full
`DocumentStyle` object (`id, name, style_type, based_on, next_style` and the
optional font fields), not a flat `{name, font, size}` record
(`types_core.rs:78-110`).

`GET /api/docs/:id/ast` is the compact structured read used by agents and chat:
optional `?tokens=`, `?page=`, `?from=` select a window and a token budget; the
answer is `AstDocument` with `schema_version, doc_id, version, total_nodes,
total_pages, returned_nodes, budget_tokens, used_tokens, truncated, next_index,
nodes` (`handlers_api/ast.rs:63-87,370-`). It applies the same ACL as export.

## Templates

The four template routes return `{id, title, content}` where `content` is HTML
(`TemplateResponse`, `handlers_api/templates.rs:5-95`). They are not ProseMirror
documents and they are not persisted: `id` is a freshly generated UUID.

## Collaboration

`GET /api/docs/:id/collaborators|presence|typing|selections` and
`GET /api/docs/mentions/:user_id` answer collaboration state; the live channel
is the WebSocket at `/ws/docs/:doc_id`
(`botserver/crates/botdocs/src/lib.rs:240-241`). The envelope is
`CollabMessage` — `msg_type, doc_id, user_id, user_name, user_color` plus
optional `position, length, content, removeLength, format` and timestamp
(`types_core.rs:151-182`). The frame catalogue is maintained by the generated
[WebSocket protocol](../07-user-interface/ws-protocol.md); this page does not
reproduce it.

The app itself is rendered from HTMX fragments under
`/suite/docs/fragments/*` and `/suite/docs/forms/*`
(`botserver/crates/botdocs/src/ui_fragments/mod.rs:40-141`). They answer HTML,
are not part of `/api/docs`, and are the surface the UI uses.

## Errors

| Status | Cause |
|---|---|
| `400` | Missing `id`/`doc_id`, reserved id `"current"`, malformed body, invalid KB query, invalid DOCX revision id/view/kind/decision, replacement over 8192 bytes |
| `401` | No verified principal (`{"error": "authentication required"}`) |
| `403` | Object ACL denied (`code: "docs_acl_denied"`), foreign Drive bucket, non-admin accept-all, DOCX revision caller lacks `edit`/`review` capability |
| `404` | Document, style, share token, DOCX package or tracked revision not found |
| `409` | Stale `expected_version` (`doc_save_version_conflict`), drive-bound DOCX revision write, or header/footer editor zones on a revision write |
| `413`/`429`/`507` | Admission gate refuses an oversized or over-budget save/export/import (`handlers_api/admission.rs`) |
| `422` | DOCX revision refused: protected field, unsupported move/markup, overlapping/duplicate revision, invalid selection, unreadable package or conversion failure |
| `500` | Storage failure or unreadable review permissions; detail logged and sanitized |
| `502` | DOCX revision package storage failed (`docx_revision_storage_failed`) |

## See Also

- [API / docs](./generated/api-docs.md) — generated route inventory
- [Paper API](paper-api.md) — lightweight notes
- [Sheets API](sheets-api.md) — spreadsheets
- [Slides API](slides-api.md) — presentations

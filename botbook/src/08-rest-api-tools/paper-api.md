# Paper API 🟡 BETA

> **The fragment endpoints behind the Paper app.** Every route answers an HTML
> fragment for an HTMX swap. There is no JSON resource API for documents:
> a client that wants JSON has to read the Drive objects directly.

The app itself (editor, sidebar, export modal) is documented in
[Paper](../07-user-interface/apps/paper.md). This page is the wire contract.

---

## Mount point

| Item | Value | Source |
|---|---|---|
| Feature gate | `paper` (implies `automation`, `drive`, `cache`, `dep:botpaper`) | `botserver/Cargo.toml:107` |
| Router | `configure_paper_routes()` | `botserver/crates/botpaper/src/lib.rs:73-101` |
| Mount | merged into the office sub-router with `paper_user_middleware` | `botserver/src/main_module/routes/feature_merge_office/sub_routes.rs:219-233` |
| Base path | `/api/ui/paper` | `botserver/crates/botpaper/src/lib.rs:46-71` |

Paths are `const`s, and the generated reference only reads `.route("…")`
literals — that is why `/api/ui/paper/*` does not appear in
[the generated table](./generated/README.md). This page is the source for those
routes.

---

## Authentication and ownership

Every handler takes the `PaperUser` extractor. The identity is published by
`paper_user_middleware` from the platform `AuthenticatedUser` extension
(`botserver/src/paper/user_middleware.rs:13-29`), so the caller authenticates
the same way as the rest of the suite: session cookie or
`Authorization: Bearer <token>`.

| Situation | Answer |
|---|---|
| No verified identity | `401 Unauthorized`, body `div.error-message` "Authentication required" (`botpaper/src/auth.rs:64-72`) |
| Document id absent from the caller's prefix | `404`, body `div.error-message` "Document not found" (`handlers.rs:160-177`) |
| Drive write failure on save | `200` with an error fragment (see [Save](#save)) |
| Drive read failure on list/search | `200` with the empty-state fragment; the error is logged only (`handlers.rs:71-77`, `:120-122`) |

`anonymous@local` is never a valid owner: `PaperUser::verified` rejects it, which
closed the shared-document store found in #2137 (`auth.rs:35-45`). A build
without the `security` feature has no middleware, so every Paper route answers
`401` (`user_middleware.rs:33-36`).

### Storage layout

The owner id is sanitised (`/\:*?"<>|` → `_`) and lowercased, then used as the
first path segment; nothing about the prefix comes from a request header
(`botpaper/src/storage.rs:24-29`).

```
users/{owner}/papers/current/{id}.md                     # working copy
users/{owner}/papers/named/{title}/document.md           # named copy
users/{owner}/papers/named/{title}/metadata.json         # id, title, times, word_count
users/{owner}/exports/{title}.{md,html,txt}              # Export output
```

Documents written before #2137 under `users/anonymous@local/papers/` and
`users/{email}/papers/` are quarantined in place: they are still on Drive and no
verified identity resolves to them (`storage.rs:12-16`).

---

## Response contract

Responses are `text/html`; handlers build them with `Html(...)`. Fragments are
not wrapped in an envelope, and only some of them carry the `hx-*` attributes
that keep the sidebar in sync.

| Route kind | Body |
|---|---|
| `new`, templates | `div.paper-editor` with `contenteditable` title and body (`utils.rs:30-51`) |
| `list` | `div.paper-list` of `div.paper-item` rows, or the empty state with a create button (`handlers.rs:79-108`) |
| `search` | `div.paper-search-results` with the same rows (`handlers.rs:133-150`) |
| `{id}` | `div.paper-editor` |
| `save` | `div.save-success` "Saved" (`handlers.rs:196-204`) |
| `autosave` | `span.autosave-indicator` "Auto-saved" (`handlers.rs:258-264`) |
| `import` | `div.paper-import-success` plus a script that refreshes `#paper-list` (`handlers.rs:230-238`) |
| `delete/{id}` | `div.delete-success` plus a `hx-get` back to the list (`handlers.rs:277-280`) |
| `ai/*` | `div.ai-response` with Copy / Insert / Replace buttons (`utils.rs:53-76`) |
| `export/*` | a `<script>alert(…)</script>` string, not a file (`export.rs`) |
| Errors | `div.error-message` with the message escaped (`utils.rs:78-87`) |

Unknown JSON fields in a request body are ignored by serde; the fields listed
below are the ones the handlers read.

---

## Route table

| Method | Path | Reads | Answers |
|---|---|---|---|
| `POST` | `/api/ui/paper/new` | — | editor fragment; creates `current/{uuid}.md` first |
| `GET` | `/api/ui/paper/list` | — | document list |
| `GET` | `/api/ui/paper/search?q=…` | `q` | filtered list |
| `GET` | `/api/ui/paper/{id}` | path `id` | editor fragment or `404` |
| `POST` | `/api/ui/paper/save` | JSON `SaveRequest` | save fragment |
| `POST` | `/api/ui/paper/autosave` | JSON `SaveRequest` | autosave fragment |
| `POST` | `/api/ui/paper/import` | JSON `SaveRequest` | import fragment (called from Research, `botui/ui/suite/research/research-inline.js:167`) |
| `POST` | `/api/ui/paper/delete/{id}` | path `id` | delete fragment or `404` |
| `POST` | `/api/ui/paper/template/{blank,meeting,todo,research,report,letter}` | — | editor fragment; writes a new document |
| `POST` | `/api/ui/paper/ai/{summarize,expand,improve,simplify,translate,tone,custom}` | JSON `AiRequest` | `div.ai-response` |
| `GET` | `/api/ui/paper/export/{pdf,docx,md,html,txt}?id=…` | `id` | alert script |

The two request types are `botpaper/src/models.rs:31-51`.

---

## Save

`POST /api/ui/paper/save`, body `application/json`:

| Field | Type | Default when omitted |
|---|---|---|
| `id` | string | a new UUID v4 |
| `title` | string | `"Untitled"` |
| `content` | string | `""` |
| `save_as_named` | bool | `false` — `true` writes the named copy instead of `current/{id}.md` |

`content` is stored verbatim as Markdown (`storage.rs:63-65`). The answer is
`<div class="save-success">Saved</div>`; it does **not** echo the id, so a caller
that omits `id` cannot learn the id of the document it just created. A failed
write logs the error and still answers `200` with an error fragment
(`handlers.rs:191-209`).

`autosave` accepts the same body, always writes the non-named copy, and always
answers `Auto-saved` — a failure is a log line, not a status
(`handlers.rs:247-265`). `import` ignores `id` and always creates a new document
titled `"Imported from Research"` when no title is sent
(`handlers.rs:212-245`).

---

## List, search, open

| Route | Behaviour |
|---|---|
| `GET /list` | Lists `current/*.md` and `named/*/metadata.json`. A `current` document has no sidecar, so its title is rendered `Untitled (<first 8 characters of the id>)` (`storage.rs:123-143`); a named document reads its `metadata.json` (`:145-188`). Sorted by `updated_at`, newest first. |
| `GET /search?q=` | Lowercases `q` and keeps documents whose **title** contains it (`handlers.rs:118-131`). It does not search body text, and it lists every document before filtering. An empty `q` returns the full list. |
| `GET /{id}` | Reads `current/{id}.md` only — a named copy cannot be opened by id. The title is the first line of the file with leading `#` removed (`storage.rs:95-100`), so a title edited in the toolbar is lost unless it is also the first line. |

---

## Templates

Each template route creates and persists a real document, then answers the
editor fragment for it; they are not read-only previews.

| Path suffix | Title | Notes |
|---|---|---|
| `blank` | `Untitled` | delegates to `handle_new_document` (`templates.rs:16-21`) |
| `meeting` | `Meeting Notes` | date filled with the server's current date (`:35`) |
| `todo` | `To-Do List` | one checked example row (`:63`) |
| `research` | `Research Notes` | topic, questions, sources, findings, analysis (`:82-89`) |
| `report` | `Report` | date filled; findings and recommendations sections (`:108-122`) |
| `letter` | `Letter` | dated with `%B %d, %Y` (`:146`) |

All six are `POST`; the sidebar exposes the first four and has no button for
`report` or `letter` (`botui/ui/suite/paper/partials/01_sidebar.html:65-110`).

---

## AI operations

All seven routes take the same `AiRequest` (`models.rs:39-51`):

| Field | Wire name | Read by |
|---|---|---|
| `selected_text` | `selected-text` | every handler except `custom`/`tone`, where `text` is the fallback |
| `text` | `text` | fallback for `custom` and `tone` |
| `tone` | `tone` | `tone` (empty → "neutral") |
| `prompt` | `prompt` | `custom` (required) |
| `translate_lang` | `translate-lang` | `translate` (default `es`) |
| `selected_text_alt` | `selectedText` | nothing |
| `document_id` | `document_id` | nothing |

| Route | Prompt the handler sends | Empty input |
|---|---|---|
| `summarize` | summarize concisely, key points only | "Please select some text to summarize." |
| `expand` | add detail, examples, context | "…to expand." |
| `improve` | clarity, grammar, style, flow | "…to improve." |
| `simplify` | plain language, shorter sentences | "…to simplify." |
| `translate` | translate to the named language | "…to translate." |
| `tone` | rewrite in the requested tone | "…to adjust." |
| `custom` | apply the caller's instruction | "Please select text and enter a command." |

`translate` maps `es, fr, de, pt, it, zh, ja, ko, ar, ru` to language names; any
other code becomes "the target language" (`ai_handlers.rs:121-133`). The answer
text is HTML-escaped (`utils.rs:62`), so model output cannot inject markup into
the panel.

There is no error status. When `call_llm` fails, the handler logs the error and
returns deterministic fallback text — truncation for `summarize`, the original
text prefixed `[Improved]:`, `[Simplified]:`, `[Translation to …]:` or
`[<tone> tone applied]:` for the others (`ai_handlers.rs:27-37`, `:53-62`,
`:78-82`, `:99-107`, `:142-149`, `:209-217`). A reader cannot tell a real answer
from a fallback through the API.

---

## Export

`GET /api/ui/paper/export/{format}?id={id}` (`export.rs`). The handlers load the
document, then answer a `<script>alert(…)</script>` string; none of them returns
a file or a download URL.

| Format | Effect |
|---|---|
| `md` | writes `users/{owner}/exports/{title}.md` (`:45-80`) |
| `html` | renders Markdown to HTML, writes `users/{owner}/exports/{title}.html` (`:82-123`) |
| `txt` | strips Markdown markers, writes `users/{owner}/exports/{title}.txt` (`:125-162`) |
| `pdf` | **placeholder** — alerts "PDF export started…" and writes nothing (`:13-27`) |
| `docx` | **placeholder** — alerts "Word export started…" and writes nothing (`:29-43`) |

The export path is `exports/{title}`, not `exports/{id}`, so two documents with
the same title overwrite each other. A missing `id` or an unreadable document
answers "Please save your document first."

---

## Known gaps

Verified against the code; each one is a defect, not a design choice.

| Gap | Evidence |
|---|---|
| No JSON API and no pagination, tags, pinning or word-count fields in any response (`DocumentMetadata.word_count` is stored for named copies but never rendered) | `handlers.rs:79-150`, `storage.rs:73` |
| The list markup and the post-create script build their target with `PAPER_BY_ID.replace(":id", …)`, but the constant is `/api/ui/paper/{id}` — no `:id` occurs, so the emitted `hx-get` is the literal `/api/ui/paper/{id}`. Clicking a row, or creating a note, requests the id `{id}` and gets the 404 fragment. | `utils.rs:14`, `handlers.rs:52`, `lib.rs:52` |
| `POST /api/ui/paper/delete/{id}` has no caller in the suite | grep of `botui/` for `paper/delete` |
| The suite posts these routes as `application/x-www-form-urlencoded` (`hx-post` + `hx-include`, `htmx.ajax({values})`), while the handlers extract `Json` — axum answers `415`. Paper does not load `htmx-json-enc.js`, the extension the Tickets and Docs apps load for exactly this reason. | `botui/ui/suite/paper/partials/02_toolbar.html:171`, `modules/01_paper_core.js:300`, `botui/ui/suite/tickets/tickets.html:5-8` |
| The export modal sends no `?id=`, so the server answers "Please save your document first." — and the modal swaps nothing, so the alert is discarded | `botui/ui/suite/paper/partials/07_export_modal.html:25-65`, `export.rs:26,42,79,122,161` |
| `save_as_named` is never sent, so the `named/` layout is produced only by a hand-written client | grep of `botui/` for `save_as_named` |
| `selectedText` and `document_id` are deserialised and never read | `models.rs:43-50`, `ai_handlers.rs` |

## See Also

- [Paper](../07-user-interface/apps/paper.md) — the editor, sidebar and export UI
- [Generated REST reference](./generated/README.md) — every route the generator can see
- [Docs API](docs-api.md) — rich-text word processor
- [Slides API](slides-api.md) — presentation creation
- [Research API](research-api.md) — research collections

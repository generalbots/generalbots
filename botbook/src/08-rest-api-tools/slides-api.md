# Slides API 🟡 PREVIEW — IN TEST

> **Deck REST surface of the `botslides` crate: presentation storage, slide and
> element editing, collaboration cursors, prompt-to-deck generation, the AI
> assistant and export.**

The crate is `botserver/crates/botslides`. The router is built by
`routes.rs::configure_slides_routes` and mounted by
`botserver/src/main_module/server/server_layers.rs` (`add_slides_routes`, feature
`slides`). The same router also serves the shell's HTML fragments under
`/suite/slides/fragments/*`, `/suite/slides/forms/*` and
`/suite/slides/modals/*`, and the collaboration socket at
`/ws/slides/:presentation_id`.

## Table of Contents

- [Route inventory](#route-inventory)
- [Authentication and ownership](#authentication-and-ownership)
- [Presentations](#presentations)
- [Generation (prompt to deck and poster)](#generation-prompt-to-deck-and-poster)
  - [Identity snapshot (#3169)](#identity-snapshot-3169)
- [Slides and elements](#slides-and-elements)
- [Media](#media)
- [Collaboration](#collaboration)
- [Presenter](#presenter)
- [AI assistant](#ai-assistant)
- [Import and export](#import-and-export)
- [Not present](#not-present)
- [See Also](#see-also)

## Route inventory

The generated page owns the route list:
[API / slides](./generated/api-slides.md). It reports 47 routes in this family
and marks every one `Inventory: no` — none of them is registered in the API
command catalog, so chat cannot call them by name.

Read that table with one caveat: the generator records a path once with every
method it found on the router, so a POST-only path such as
`/api/slides/save` appears as both `GET` and `POST`. The mounted verbs are the
ones in `routes.rs`; a method the handler does not accept is answered by axum
with `405`. `POST /api/slides/import` is attributed to
`handlers/import_tests.rs` because that file contains the literal string; the
real registration is `routes.rs:95-100`.

Groups, all under `/api/slides`:

| Group | Paths |
|---|---|
| Presentations | `list`, `search`, `load`, `save`, `rename`, `delete`, `new`, `:id`, `shared/:token` |
| Generation | `generate`, `refine`, `history` |
| Slides | `slide/add`, `slide/delete`, `slide/duplicate`, `slide/reorder`, `slide/notes` |
| Elements | `element/add`, `element/update`, `element/delete` |
| Theme and transitions | `theme`, `transition`, `transition/all`, `transition/remove` |
| Media | `media`, `media/update`, `media/delete`, `media/list` |
| Collaboration | `cursor`, `cursors`, `selection`, `selections`, `:id/collaborators`, `:id/presence`, `:id/typing`, `:id/selections`, `:id/questions`, `:id/presenter-control`, `mentions/:user_id` |
| Presenter | `presenter/start`, `presenter/update`, `presenter/end`, `presenter/notes` |
| Import and export | `import`, `export` |
| Assistant | `ai` |

`GET /api/slides/shared/:token` is registered before `/api/slides/:id` so the
literal segment is not captured as a deck id (`routes.rs:31-36`).

## Authentication and ownership

Every handler except the share-link reader takes the `SlidesUser` extractor
(`auth.rs`). A request without a verified identity is answered
`401 {"error":"Authentication required"}`; there is no shared fallback owner.
The identity is published by `slides/user_middleware.rs`, which converts the
platform `AuthenticatedUser` into `SlidesUser` and rejects the legacy literal
owner `default-user`.

A deck is one object per owner:

| Object | Key |
|---|---|
| Deck JSON | `users/{owner}/presentations/{id}.json` |
| Preserved import | `users/{owner}/presentations/{id}.pptx` |
| Generation history | `users/{owner}/presentations/{id}.history.json` |

All three live in the deck bucket `gbo` (`storage.rs`). Deck keys written before
the owner split live under `users/default-user/` and are quarantined: no
verified identity resolves to that prefix.

Read, write and delete are separate grants (`access.rs`): a collaborator with an
editor grant may save, add slides and refine; a viewer may only read; deleting a
deck is owner-only (`handlers/presentations.rs:368-372`). A refused write is
`403` with the typed ACL error, not a silent success.

## Presentations

| Route | Request | Success |
|---|---|---|
| `GET /list` | — | array of `PresentationMetadata` |
| `GET /search` | `?q=` | array of `PresentationMetadata` |
| `GET /load` | `?id=` | `Presentation` |
| `GET /:id` | path id | `Presentation` |
| `GET /new` | — | a fresh unsaved `Presentation` |
| `POST /new` | `{title?, slides?}` | saved `Presentation` |
| `POST /save` | `{id?, name?, slides?, theme?, revision?, new_blank?, diagram_updates?}` | `PresentationSaveResponse` |
| `POST /rename` | `{presentation_id, title}` | `PresentationSaveResponse` |
| `POST /delete` | `{id}` | `SaveResponse` |

`PresentationMetadata` is `{id, name, owner_id, slide_count, created_at,
updated_at}` (`types/mod.rs:363-371`). The list is the caller's own prefix plus
decks explicitly shared with them, de-duplicated and sorted by `updated_at`
descending (`handlers/presentations.rs:61-105`). There is no pagination, sort
field or order parameter: the old page's `page`, `limit`, `sort` and `order`
were never read.

Search takes only `q`, compares it case-insensitively against the deck **name**
and returns the same metadata array (`handlers/presentations.rs:114-132`). With
no `q` it returns every visible deck. There is no relevance score, snippet or
content search.

`GET /load` with no `id` is `400 {"error":"id is required"}`; a deck the caller
may not read is `403`, a missing one `404`, and a build without Drive is `503
{"error":"Drive not configured"}`.

`POST /new` accepts an optional title and an optional array of `{title, body}`
slides; the first slide is rendered as the title slide and the rest as content
slides (`storage.rs:308-373`). `GET /new` returns the unsaved default deck: one
title slide, the default theme, name `Untitled Presentation`.

`POST /save` is a merge, not a replace: it loads the stored deck first, then
applies whichever of `name`, `slides`, `theme` and `diagram_updates` (alias
`diagrams`) were sent, so a payload with only `{id, action}` does not wipe the
deck. `slides`, when present, replaces the slide list, and `diagram_updates` is
an array of `{slide_index, diagrams}` applied after it. `revision` is an
optional model revision: when it does not match the stored deck the save is
`409` with `{error, code: "stale_revision", revision, current_revision,
retryable: false}`. `new_blank` is accepted in the request body, but the current save handler does
not branch on it. The id `current` is rejected with `400`; a missing id creates
a new deck under a fresh UUID. Response is `PresentationSaveResponse`:
`{id, success, message?, target?, fidelity?, reason?, patch?, code?,
retryable?, conflict?, source_version?, model_revision?,
source_baseline_revision?}`. `target` names the durable object;
`fidelity` is `preserved`, `regenerated`, `regenerated+theme`, `model_only`
(deck JSON only) or `not_written` (the source write-back failed); `patch`
carries `{slides_patched, preserved, re_emitted, warnings}` and each warning has
a stable `code`.

A full `slides` save validates every slide's diagrams even without
`diagram_updates`, and all diagram validation happens before any write: an
invalid diagram, duplicate slide update or out-of-range slide index returns
`422` with `{error, code, retryable: false, slide_index?}` and neither the name
nor the slides change. When the deck was opened from a Drive `.pptx`, the
packaged export is written back to the opened object in place when the
preserved patch succeeds; a rebuilt package goes to a `{stem}.gbslides.pptx`
sibling instead of replacing the source, and a destination the caller may not
write is refused with `source_not_writable` (`handlers/presentations/save.rs`,
`save_target.rs`). A refused patch leaves the original package untouched and
the deck JSON still saves; the response has `fidelity: "not_written"`, no
`target`, and `code`/`reason` naming the failure with the warning codes in
`patch`.

`POST /rename` is the save path with only the name changed. `POST /delete` is
owner-only, cascades nothing else, and answers `404` for an unknown id rather
than reporting success.

## Generation (prompt to deck and poster)

`POST /api/slides/generate` turns one prompt into a deck **and** a poster
(`deckgen/mod.rs`, `handlers/deckgen.rs`). The outline builder is offline and
deterministic: the same prompt produces the same spec, no model is called.

Request fields (`GenerateDeckRequest`, `deckgen/wire.rs`):

| Field | Type | Default | Meaning |
|---|---|---|---|
| `prompt` | string | required | Topic, audience and page count in free text; `command` is an alias |
| `page_count` | integer | prompt value, else 6 | Clamped to 2–30 |
| `audience` | string | prompt value | Overrides the audience parsed from the sentence |
| `theme` | string | identity theme | Trusted preset name from the theme table |
| `name` | string | spec topic | Deck name |
| `poster` | boolean | `true` | `false` skips the poster entirely |
| `identity` | object | identity defaults | Active `--id-*` snapshot (see below) |

Success returns `{deck, poster, spec, history}`: two full `Presentation` objects,
the `DeckSpec` that produced them and the deck's history entries
(`GeneratedDeckResponse`). A prompt that does not validate is
`422 {"error": ...}`; a generation is only written to Drive when Drive is
configured. The deck and the poster are saved as separate presentations, and a
skipped poster writes nothing.

### Identity snapshot (#3169)

The deck generator has no palette of its own. The Slides shell resolves the
active `--id-*` custom properties and posts them as `identity`
(`botui/ui/suite/slides/modules/00_identity.js::snapshot`,
`86_deck_prompt.js`). `DeckIdentity` (`identity/mod.rs`) is the typed form:

| Field | Token | Fallback |
|---|---|---|
| `accent` | `--id-accent` | documented identity accent |
| `accent_text` | `--id-accent-text` | documented accent text |
| `paper` | `--id-paper` | documented paper |
| `surface` | `--id-surface-solid` | documented surface |
| `ink` | `--id-ink` | documented ink |
| `text` | `--id-text` | documented text |
| `muted` | `--id-muted` | documented muted |
| `line` | `--id-line` | documented line |
| `heading` | `--id-font-heading` | documented heading stack |
| `body` | `--id-font-sans` | documented body stack |
| `text_xs` … `text_lg` | `--id-text-xs` … `--id-text-lg` | documented steps |
| `series` | accent-derived ladder | six colours built from accent/ink/muted |

Every value is validated before it reaches a slide (`normalized`): a colour must
be a hex/rgb/hsl literal, a font a plain family stack, a type step must stay
between 6 and 96, and the series ladder is capped at six entries. An invalid
value falls back to the documented default instead of rejecting the request.

The snapshot becomes the deck theme: `series[0]` fills bands and chart series 1,
`series[1]` is series 2, `series[2]` series 3, `background` is the surface,
`text` is the ink and `text_light` the muted neutral. The person's text-size
preference scales every generated font size by `text_base / default`, clamped to
0.5–2.0. With no snapshot (older client, direct API call) the documented
identity defaults are used, never a vendor palette.

`POST /api/slides/refine` applies one command to one deck (`RefineDeckRequest`):

| Field | Type | Notes |
|---|---|---|
| `presentation_id` | string | Required; `id` is an alias; `current`/`new` are refused with `400` |
| `command` | string | The refinement sentence; `prompt` is an alias |
| `slide_index` | integer | The slide the editor has open; used when the sentence names none |
| `identity` | object | Keeps an identity-themed deck following the active identity |

Success is `{deck, applied, action, summary, history}`. A deck whose theme is the
identity theme has its theme replaced from the snapshot before the refinement is
applied; a deck with a designed theme keeps it. An applied refinement is saved;
the history entry is written even when nothing was applied, and a history write
failure only logs a warning. The shell currently posts
`{"presentation_id":"current", ...}` (`86_deck_prompt.js:93`), which this
handler refuses — refine works when the client sends a real deck id.

`GET /api/slides/history?presentation_id=...` returns
`{presentation_id, history}`. Each entry is `{id, presentation_id, command,
action, summary, slide_index?, created_at}`; the newest 100 are kept and the
oldest dropped (`deckgen/history.rs`). A missing or unreadable history file is
an empty history, not an error. The read follows the deck's read grant.

## Slides and elements

`POST /slide/add` takes `{presentation_id, layout, position?}` and returns
`SaveResponse`. `layout` is one of `title`, `content`, `two_column`, `section`,
`image`, `chart`, `poster`, `blank` (`layouts::LAYOUTS`); an unknown value falls
back to a content slide. `position` is a 0-based insert index: omitted appends,
a value greater than the deck length appends, and `n` inserts before the current
slide at `n`. The toolbar dialog defaults it to the slide on screen plus one.

`slide/delete`, `slide/duplicate`, `slide/reorder` and `slide/notes` take the
deck id plus a `slide_index` (reorder takes `slide_order`, which must have the
same length as the deck). An out-of-range index or a mismatched order is `400`;
success is `SaveResponse` with the message naming the operation.

Element routes take `{presentation_id, slide_index, element}` for add and update,
and `{presentation_id, slide_index, element_id}` for delete. `element` is the
full `SlideElement` (`types/mod.rs:171-189`): position, size, rotation, content,
style, animations and z-index. Element add and update accept the presentation
import body limit.

Transitions: `transition` takes `{presentation_id, slide_index, transition?}`
plus the flat toolbar fields `transition_type`, `duration` and `direction`;
`transition/all` takes one `TransitionConfig`; `transition/remove` takes the
deck and slide index. `theme` takes `{presentation_id, theme?, theme_name?,
action?, master_id?}` so the picker can send only a preset name and the master
form can set a master without resetting the deck theme.

**Diagrams.** `Slide.diagrams` stores process diagrams owned by the deck
(`version: 1`); there is no separate diagram route, so they are persisted only
through `POST /save`. `ProcessDiagram` accepts `version`, `id`, `preset`,
`flowMode` (alias `flow_mode`), `grouped`, `slideIndex` (alias `slide_index`),
`origin`, `nodes` and `connectors`; nodes use `id`, `text`, optional `title`,
`x`, `y`, `w`, `h`, `color`, `icon`, `level` and `parentId` (alias
`parent_id`), and connectors use `id`, `from`, `to`, optional `fromPort` and
`toPort` (aliases `from_port`, `to_port`). Update validation is all-or-nothing:
a duplicate slide update is `duplicate-slide-update`, an index past the deck is
`invalid-slide-index`, and a diagram error is returned as `422` with `code` one
of `empty-diagram-id`, `duplicate-diagram-id`,
`unsupported-diagram-version`, `too-many-nodes`, `too-many-edges`,
`invalid-node-id`, `duplicate-node-id`, `invalid-node-text`, `invalid-bounds`,
`invalid-edge-id`, `duplicate-edge-id`, `duplicate-object-id`,
`dangling-edge`, `self-loop` or `invalid-port`, always with `retryable: false`
and the offending `slide_index` (`handlers/presentations/diagram_save.rs`,
`diagram.rs`). The same validation runs on every diagram in a full `slides`
save. The regenerated PPTX writer validates every diagram and fails rather than
dropping an invalid graph; valid diagrams become ordinary editable node shapes
and glued `p:cxnSp` connectors (not SmartArt).

## Media

Media is metadata only: there is no binary upload endpoint. `POST /media` takes
`{presentation_id, slide_index, media?}` or the flat `{url|src, media_type?}`
pair and appends a `MediaElement` with a fresh id; neither a URL nor a media
object is `422 {"error":"image url required"}`. `media/update` accepts the
playback flags (`autoplay`, `loop_playback`, `muted`, `volume`, `start_time`,
`end_time`); `media/delete` removes by id. All three answer
`{"success":true, ...}` and save the deck.

`GET /media/list?presentation_id=...&slide_index=N` returns `{media:
[MediaElement]}` for one slide. Both parameters are required in practice: a
missing deck id becomes an empty string and fails as `404`, a missing index
defaults to slide 0, and an out-of-range index is `400`. There is no
`total_size_bytes` and no `used_in_slides`.

## Collaboration

Cursor and selection writes are in-memory maps keyed by the canonical deck UUID
(`handlers/collab.rs`). Before a write the handler parses the deck id as a UUID
(`400` otherwise), refuses the shared/empty owner (`401`), and loads the deck
under the caller's owner (`404` otherwise), so a key from another deck cannot be
injected. The cursor carries `{user_id, user_name, user_color, slide_index,
element_id?, x?, y?, last_activity}`; the selection carries `{user_id,
user_name, user_color, slide_index, element_ids}`. Both are keyed by the email
of the platform user, or its id, or `default`.

`GET /cursors` and `GET /selections` take `presentation_id` and return the maps
for that key. These reads do not re-check ownership; they only echo what an
authorized writer stored.

The remaining collaboration reads (`:id/collaborators`, `:id/presence`,
`:id/typing`, `:id/selections`, `:id/questions`, `:id/presenter-control`,
`mentions/:user_id`) and the WebSocket at `/ws/slides/:presentation_id` live in
`collaboration/`.

## Presenter

`presenter/start` takes `{presentation_id, settings?}` and returns
`{session}` with `{id, presentation_id, current_slide, started_at,
elapsed_time?, is_paused, settings}`. `presenter/update` takes `{session_id?,
presentation_id?, current_slide?, is_paused?, settings?}`; `presenter/end`
takes the same identifiers. `GET presenter/notes?…` returns
`{slide_index, notes?, next_slide_notes?, next_slide_thumbnail?}` and resolves
the stable `slide_id` before the numeric index so a reorder never returns
another slide's notes. `GET presenter/summary?presentation_id=…` returns the
pre-show disclosure `{presentation_id, slides, builds, animations, transitions,
media, timing, static_fallback}`: the presenter view combines it with the open
model so unsupported transitions, builds, animations and media are listed
instead of silently ignored, and preserved PowerPoint package timing/media is
scanned as well. Sessions are keyed by deck id and survive slide changes.

## AI assistant

`POST /api/slides/ai` sends the instruction to the configured LLM and returns
its answer as JSON (`handlers/ai.rs`). It never mutates the deck: when the model
asks for a change it sets a typed verb in `action` and its arguments in `data`,
which the caller executes through the matching verb endpoint. There is no
keyword-to-instruction fallback.

Request (`SlidesAiRequest`): `command` (required, `prompt` accepted as an
alias), `slide_index?`, `presentation_id?`. Success is
`{response, action?, data?}`. `action` and `data` are omitted unless the model
selected one of the nine verbs bound in
`apps/commands/verb_endpoints/table/office_endpoints.rs`:
`slides.slide.add`, `slides.slide.delete`, `slides.slide.duplicate`,
`slides.slide.notes`, `slides.element.add`, `slides.element.delete`,
`slides.media.add`, `slides.theme.set`, `slides.transition.set`. A verb outside
that list is stripped, and a `data` value that is not an object is dropped.

Configuration is `LLM_URL` and `LLM_KEY` (both required) with optional
`LLM_MODEL`, defaulting to `default`; the call is OpenAI-compatible chat
completions with a JSON-object response format, temperature 0.3 and a 60-second
timeout. Missing configuration is `503 {"error":"ai_unavailable","reason":
"not_configured"}`; a failed call or unusable response is the same body with
`reason: "provider_error"`. Provider details are logged, never returned.

## Import and export

`POST /api/slides/import` is a multipart upload (`file`, optional `bucket` and
`path`), limited by `UploadClass::PresentationImport`, passed through the shared
hostile-file gate. It imports a `.pptx` package, Markdown or a deck JSON and
returns the created `Presentation` plus its id; the source bucket and path are
stored for save-back.

`POST /api/slides/export` takes `{id, format, slide_index?, width?, revision?}`
(`id` also accepted as `presentation_id`). A supplied `revision` that does not
match the stored model revision is `409` with `code: "stale_revision"`. Formats:

| Format | Content type | Notes |
|---|---|---|
| `html` | `text/html` | deck as one page |
| `json` | `application/json` | deck object |
| `svg` | `image/svg+xml` | first slide, 960×540 |
| `md`, `markdown` | `text/markdown` | text outline |
| `odp` | OpenDocument presentation | generated package |
| `pptx` | OOXML presentation | preserved package patched for supported edits, otherwise rebuilt; `x-gb-pptx-fidelity` says which |
| `pdf` | `application/pdf` | generated |
| `png` | `image/png` | one slide; `slide_index` defaults to 0, `width` defaults to 1920 and is clamped to 64–8192 |

Any other format is `400 {"error":"Unsupported format"}`. An empty deck cannot
export `svg` or `png` (`400`), and a PNG index outside the deck is `400`.

PPTX export prefers the preserved original package: supported text, table,
shape, slide-order and linked-chart cache/workbook edits patch it in place
(`x-gb-pptx-fidelity: preserved`), while other structural edits rebuild from
the model (`regenerated` or `regenerated+theme`). Headers report
`x-gb-pptx-fidelity`, `x-gb-pptx-fidelity-reason`, `x-gb-pptx-preserved`,
`x-gb-pptx-re-emitted`, `x-gb-pptx-warnings` and
`x-gb-pptx-warning-codes`. A refused patch answers `409` with
`{"error": ..., "code": "slides_export_refused", "reason": "patch_refused",
"warnings": "<comma-separated codes>", "retryable": false}` (or `503`/`403`
for a temporary/inaccessible source) instead of a regenerated download, and
leaves the source package untouched (`handlers/export.rs`).

Linked chart numeric edits use the same atomic path on save-back and export:
the chart cache `<c:v>` values and the linked embedded `.xlsx` worksheet cells
are staged together, both parts are reparsed and verified before the single
package rewrite, and only the planned cells change while every other chart or
workbook part keeps its bytes. Cache-only and external-linked charts update
only the cache and never fetch an external workbook; a workbook already holding
the requested value is a verified no-op that leaves the workbook bytes
untouched. Refusals are typed patch warnings: `chart_binding_unsupported` (for
example a named range, non-A1 formula or two-dimensional range),
`chart_workbook_missing`, `chart_binding_conflict` (two charts assign different
values to one shared cell) and `chart_cell_mismatch` (the cell holds neither the
cached nor the requested value, or a patched part does not verify). A refused
chart edit leaves the source package untouched; an unrelated title edit keeps
the chart and workbook parts byte-identical (`pptx/chart_binding*`,
`pptx/chart_workbook.rs`, `pptx/chart_xml.rs`).

## Not present

The page this replaces invented a second, unrelated API. These do not exist:

| Claim | Reality |
|---|---|
| `page`/`limit`/`sort`/`order` on list | no query parameters |
| search `match_score`/`snippet`/`total` | name filter over the metadata list |
| `GET /api/slides/:id` returns one slide | it returns the whole `Presentation` |
| `POST /save` returns `saved_at` | `PresentationSaveResponse` |
| `POST /delete` returns `{deleted, id}` | `SaveResponse` |
| `POST /theme` returns `slides_affected` | `SaveResponse` |
| binary media upload, `position=background/inline/float`, `total_size_bytes` | metadata-only media, no upload, no totals |
| `POST /cursor` returns `updated:true`, cursors carry `updated_at` | `{"success":true}`; cursors carry `last_activity` |
| a `chart` slide type distinct from a layout | `chart` is one of the eight layouts |
| per-endpoint pagination, thumbnails, `thumbnail_url` | no such fields |

## See Also

- [API / slides (generated)](./generated/api-slides.md) — the full route table
- [Slides app](../07-user-interface/apps/slides.md) — the editor shell
- [Docs API](docs-api.md) — word processor documents
- [Paper API](paper-api.md) — notes and simple documents
- [Research API](research-api.md) — research collections and web search

# Designer API 🟡 PREVIEW

> **Server side of the `botdesigner` crate: a dialog file list and canvas,
> BASIC validation, a JSON AI surface and the plugin manifest routes.**

The crate is `botserver/crates/botdesigner`. Its router is assembled by
`main_module/routes/feature_routers/resolve_default_bot_id.rs::make_designer_router`
(feature `designer`) and merged in
`main_module/routes/feature_merge_office/tail.rs`. It merges three routers:

| Router | Prefix |
|---|---|
| `designer_api::configure_designer_routes` | `/api/ui/designer/*`, `/api/ui/editor/magic` |
| `ui::configure_designer_ui_routes` | `/suite/designer`, `/suite/designer/new`, `/suite/designer/edit/:id` |
| `plugin_manifest::configure_plugin_routes` | `/api/ui/plugins*`, `/suite/plugins` |

`canvas_api::canvas_routes` exists in the crate but no router merges it, so the
canvas paths the generator lists from `canvas_api/handlers.rs` are unreachable.

## Route inventory

The generated reference spreads this family over several pages because most
handlers carry no `/api` literal of their own:
[api-misc-3](./generated/api-misc-3.md), [api-param](./generated/api-param.md),
[api-misc](./generated/api-misc.md), [api-files](./generated/api-files.md).
The mounted route set is small:

| Method | Path | Handler |
|---|---|---|
| GET | `/api/ui/designer/files` | `handle_list_files` |
| GET | `/api/ui/designer/load` | `handle_load_file` |
| POST | `/api/ui/designer/save` | `handle_save` |
| POST | `/api/ui/designer/validate` | `handle_validate` |
| GET | `/api/ui/designer/export` | `handle_export` |
| GET | `/api/ui/designer/dialogs` | `handle_list_dialogs` |
| POST | `/api/ui/designer/dialogs` | `handle_create_dialog` |
| GET | `/api/ui/designer/dialogs/{id}` | `handle_get_dialog` |
| POST | `/api/ui/designer/modify` | `handle_designer_modify` |
| POST | `/api/ui/designer/magic` | `handle_magic_suggestions` |
| POST | `/api/ui/editor/magic` | `handle_editor_magic` |
| GET/POST/DELETE | `/api/ui/plugins`, `/api/ui/plugins/:id`, `/api/ui/plugins/:id/toggle`, `/api/ui/plugins/upload` | plugin manifest |

None of these is in the API command catalog, so chat cannot call them.

## Authentication and identity

Handlers take `State<Arc<DesignerState>>` only; there is no auth extractor and no
per-request owner. The state is built once with server-owned values
(`DesignerState`, `lib.rs:30-42`):

| Field | Wiring |
|---|---|
| `bucket_name` | from `AppState`, never the query string |
| `get_default_bot` | resolves the branch, returns the literal name `default` |
| `get_stack_path` | `/opt/gbo/stack` |
| `load_from_drive`, `write_to_drive` | stubs returning `Err("not available")` |
| `call_llm` | stub returning `Ok("")` |
| `get_config` | stub returning `Ok("")` |
| `get_designer_error_context` | stub returning `None` |

The deployment therefore runs the Designer without Drive reads and without an
LLM: the AI routes answer, but their model output is empty. Only
`POST /api/ui/designer/modify` returns `401` when the platform has no bot row at
all (`llm_integration.rs:178-191`).

## Files, load, save

`GET /api/ui/designer/files` ignores query parameters and answers an **HTML**
fragment (`<div class="file-list">` … `</div>`), built from the newest 50
`designer_dialogs` rows; when the table is empty or the pool fails it renders a
built-in sample list (`configure_designer_routes.rs:16-81`). There is no `bot`
or `path` filter.

`GET /api/ui/designer/load` reads only `path` (default `welcome`). The server
resolves the bot and bucket itself and classifies the path
(`resolve_designer_drive_key`, `types.rs:50-79`):

| `path` shape | Result |
|---|---|
| no `/`, no `\`, no `.gbapp` | treated as a dialog id and read from the DB |
| `{bot}.gbapp/…` | valid Drive key; the Drive read is stubbed, so the default content is rendered |
| any other prefix, `..`, `\`, NUL, or a nil bot | denied; default content |

The response is an **HTML** canvas (`<div class="canvas-loaded" data-content="…">`
plus parsed nodes and `<script>initializeCanvas()</script>`), not file JSON.

`POST /api/ui/designer/save` accepts `SaveRequest` (`types.rs:5-11`):
`name?`, `content?`, `nodes?`, `connections?`. It always inserts a fresh UUID
row into `designer_dialogs` with `bot_id = "default"`, `is_active = false`, so
the `ON CONFLICT (id)` clause never fires and `nodes`/`connections` are ignored.
The answer is an **HTML** `<div class="save-result success|error">`, not
`{success, path, size…}`.

## Validation and export

`POST /api/ui/designer/validate` takes `ValidateRequest` `{content?, nodes?}`
and runs a line scanner (`validators.rs`): an `IF` without `THEN`, a `FOR`
without `TO`, an odd number of quotes, unclosed `IF`/`FOR`/`SUB` blocks, and
warnings for `GOTO` and lines longer than 120 characters. The response is an
HTML validation panel; a per-line error is `<li data-line="N">Line N: message`
and a warning the same shape. There is no keyword table, so unknown keywords are
not reported.

`GET /api/ui/designer/export?path=` is a stub. It ignores the path and answers
`<script>alert('Export started. File will download shortly.');</script>`
(`configure_designer_routes.rs:282-289`). No `.ast`, no `format` parameter and
no file download exist.

## Dialogs

`GET /api/ui/designer/dialogs` and `GET /api/ui/designer/dialogs/{id}` answer
HTML cards or a code preview. `POST /api/ui/designer/dialogs` takes the same
`SaveRequest` as save and inserts a new row with the name (default
`New Dialog`) and the default dialog content when `content` is absent. All three
render `.json()`-incompatible HTML; the `/suite/designer*` pages and the suite
app nevertheless call them with `response.json()` (see below).

## AI surface

`POST /api/ui/designer/modify` (`DesignerModifyRequest`):
`app_name` (required, must be a safe slug — letters, digits, `-`, `_`, at most
64 characters), `current_page?`, `message`, `context?` with `page_html?`,
`tables?`, `recent_changes?`. It rejects a bad slug with `400`, then asks the
LLM for a JSON change list. A change is applied only when its `file` is a safe
single file name; the target is confined to
`{site}/{org}/{bot}/{app}/{file}` (`path_guard::confined_write_path`) and the
Drive key to `{bot}.gbapp/{app}/{file}`. The response is
`DesignerModifyResponse`: `{success, message, changes[], suggestions[], error?}`
with each change `{change_type, file_path, description, preview?}`. With the
stubbed LLM the parse fails and the handler answers the generic "could you
rephrase" message with zero changes.

`POST /api/ui/designer/magic` is deterministic, not a model call: it inspects the
submitted node types and connection count and returns `MagicSuggestion[]`
(`{type, title, description}`) — no `HEAR` node, more than five `TALK` nodes,
no `IF`/`SWITCH` with more than three nodes, fewer connections than nodes, an
empty graph, plus one accessibility tip.

`POST /api/ui/editor/magic` takes `{code}` and returns
`EditorMagicResponse` `{improved_code?, explanation?, suggestions?}`. It asks
the LLM first; when the call or the parse fails it falls back to rules over the
code (missing `hx-`, missing `hx-indicator`, no ARIA role, inline `onclick`).

## Plugins

`GET /api/ui/plugins` lists signed manifests from the Drive prefix
`plugins/`; `POST /api/ui/plugins/:id/toggle` and `DELETE /api/ui/plugins/:id`
change one manifest. The manifest name is reduced to a strict slug before the
object key is rebuilt (`plugin_object_key`), so traversal cannot escape the
server-owned bucket. With the stubbed Drive functions the list is empty and the
writes are logged as failures. `/suite/plugins` renders the page.

## The suite app's contract

`botui/ui/suite/designer.html` and its inline modules call:

| Call | Reality |
|---|---|
| `hx-get="/api/ui/designer/files"`, `/load`, `hx-post …/save`, `…/validate` | HTML, works |
| `GET /api/ui/designer/export` | HTML `alert`, never a download |
| `fetch('/api/designer/save')` | not mounted; the real path is `/api/ui/designer/save` |
| `fetch('/api/designer/magic')` | not mounted; the real path is `/api/ui/designer/magic` |
| `fetch('/api/ui/designer/dialogs').then(r => r.json())` | endpoint answers HTML |
| `POST /api/ui/designer/dialogs` then `d.id` | answers an HTML div |
| `/api/files/read`, `/api/files/write`, `/api/files/versions` | the file API, not Designer |

## Not present

The replaced page invented a JSON CRUD API for `.gbdialog` files:

| Claim | Reality |
|---|---|
| `GET /files?bot=&path=` returning `{files, directories}` | HTML list, no parameters |
| `GET /load?bot=&path=&version=` returning content JSON | HTML canvas, no version |
| `POST /save` returning `{success, size, line_count, syntax_valid, saved_at}` | HTML save panel; content saved to a new DB row |
| `POST /validate` returning `{valid, errors, warnings}` JSON with an unknown-keyword error | HTML panel from a line scanner |
| `GET /export?format=ast|json` downloading compiled bytecode | `alert()` stub |
| dialog CRUD returning JSON with `file_count`, `template`, `files` | HTML list/create/get, no templates or file arrays |
| status codes 201/409 and conflict detection | only 200 responses; no ETag or conflict check |
| a `bot` parameter selecting another bot | bot and bucket are server-owned |

## See Also

- [File Operations](files-api.md) — raw file management
- [Compilation](compilation.md) — BASIC compilation pipeline
- [Tool Definition](tool-definition.md) — how tools are registered
- [Storage API](files-api.md) — Drive (OtterIO) integration

# Designer API 🟡 PREVIEW

> **Server side of the `botdesigner` crate: graph-persisted BASIC dialogs,
> validation, export, deploy, version history, a sample fixture, the canvas and
> the plugin manifest routes.**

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
The mounted route set is:

| Method | Path | Handler |
|---|---|---|
| GET | `/api/ui/designer/files` | `handle_list_files` (`?format=json` for JSON) |
| GET | `/api/ui/designer/load` | `handle_load_file` (legacy HTML canvas) |
| GET/POST | `/api/ui/designer/graph` | `handle_load_graph` / `handle_save_graph` |
| POST | `/api/ui/designer/save` | `handle_save` (`?format=json` for JSON) |
| POST | `/api/ui/designer/validate` | `handle_validate` (`?format=json` for JSON) |
| GET/POST | `/api/ui/designer/export` | `handle_export` / `handle_export_graph` |
| POST | `/api/ui/designer/deploy` | `handle_deploy` |
| GET | `/api/ui/designer/history` | `handle_history` |
| POST | `/api/ui/designer/history/restore` | `handle_history_restore` |
| POST | `/api/ui/designer/fixture` | `handle_seed_fixture` |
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
(`DesignerState`, `lib.rs` and `make_designer_router`):

| Field | Wiring |
|---|---|
| `bucket_name` | from `AppState`, never the query string |
| `get_default_bot` | resolves the default branch and returns the name `default` |
| `get_stack_path` | `/opt/gbo/stack` |
| `site_path` | `None`; `apply_file_change` derives `{stack}/sites` |
| `load_from_drive`, `write_to_drive`, `delete_from_drive` | bridge `app_state.drive` through `block_on_drive`; answer `Drive service not available` when no Drive is configured |
| `call_llm` | returns `Ok("")` |
| `get_config` | returns `Ok("")` |
| `get_designer_error_context` | returns `None` |

With the empty LLM stub the AI routes answer, but `POST /api/ui/designer/modify`
cannot parse a change list and returns the rephrase response with zero changes.
Only `POST /api/ui/designer/modify` returns `401` when the platform has no bot row
at all (`llm_integration.rs`).

## Files, graph persistence, load and save

`GET /api/ui/designer/files` without `format` answers the legacy **HTML** file
list (`<div class="file-list">` … `</div>`). With `format=json` it answers
`{templates, dialogs, scripts}`:

| Array | Source |
|---|---|
| `templates` | Key, name and description of the two committed fixture templates |
| `dialogs` | Newest 50 `designer_dialogs` rows (`id`, `name`, `updated_at`) |
| `scripts` | Top-level `.bas` names in the resolved bot `.gbdialog` Drive prefix (`name`, `path`, `bucket`) |

On the dedicated sample branch every read first runs the idempotent sample
fixture seed. The JSON list has no `ok` wrapper; every other JSON endpoint below
includes `ok`.

`GET /api/ui/designer/load` reads only `path` (default `welcome`) and renders the
legacy HTML canvas (`<div class="canvas-loaded" data-content="…">` plus parsed
nodes). The active graph endpoint is `GET /api/ui/designer/graph`:

| Query | Result |
|---|---|
| `template=<key>` | Parsed fixture `GraphDocument` (`source: "template"`) |
| `id=<dialog-id>` | Graph loaded from `designer_dialogs` (`source: "dialog"`); `404 not_found` when absent |
| `path=<drive-key>` | Drive script confined to the resolved bot `.gbdialog`/`.gbapp` prefix (`source: "drive"`); foreign prefixes, `..`, `\` and NUL answer `403 forbidden` |

A drive script whose content starts with `{` and parses as a `GraphDocument`
envelope keeps its graph; otherwise its BASIC is parsed by
`graph/parser.rs`. The response is a `LoadedGraph` with `ok: true`:
`{source, id, name, content, graph, bucket, path, updated_at, deployed_path}`.

`POST /api/ui/designer/graph` and `POST /api/ui/designer/save` (with
`?format=json`) take `SaveRequest` (`types.rs`): `id?`, `name?`, `content?`,
`nodes?`, `connections?`, `path?`. When `nodes` is an array the graph is parsed
and the BASIC regenerated deterministically by `graph/generator.rs`; otherwise
`content` is parsed by `graph/parser.rs`. The graph is stored as JSON
(`gb-designer-graph-v1`) in `designer_dialogs.description` and the BASIC in
`content`. A caller-supplied `id` (strict slug: alphanumerics, `-`, `_`) upserts
that row; an absent `id` creates a new UUID. Saving does not reject an invalid
graph, so drafts remain saveable; validation warnings and errors are returned in
`SaveOutcome.validation`. Without `format=json`, `POST /api/ui/designer/save`
still answers the legacy HTML save panel. Saving a Drive-opened script in the
suite UI writes through `/api/files/write` instead of this endpoint.

## Validation and export

`POST /api/ui/designer/validate` takes `ValidateRequest`
`{content?, nodes?, connections?, name?}`. With `?format=json` it answers a
`ValidationResult` `{valid, errors[], warnings[]}` directly (no `ok` wrapper).
Validation combines the BASIC line scanner (`validators.rs`: `IF` without
`THEN`, `FOR` without `TO`/`IN`, odd quote count, unclosed `IF`/`FOR`/`SUB`,
warnings for `GOTO` and lines over 120 characters) with graph checks
(`graph/validate.rs`): empty graph, missing/duplicate node ids, unknown node
types, connections to missing nodes, self-connections, duplicate connections
(warning) and unconnected `IF` branches (warning). Without `format=json` the
endpoint renders the legacy HTML validation panel.

`GET /api/ui/designer/export` accepts `id`, `path` or `template`, loads the
dialog through `load_graph` and answers the generated BASIC as a
`text/plain; charset=utf-8` attachment named by `safe_bas_file_name`.
`POST /api/ui/designer/export` accepts `SaveRequest` and answers JSON
`{ok, filename, content, validation}`. Export is deterministic: the generator
emits `' Generated by General Bots Designer` and no timestamp, so repeated
exports of the same graph match. The suite toolbar downloads the same
client-generated BASIC through a Blob.

**Deploy** is `POST /api/ui/designer/deploy` with `SaveRequest`. It validates the
graph first; an invalid graph answers `400 validation_failed` with the
`validation` payload. The target is confined to the server-resolved bot folder:
a plain file name is sanitized with `safe_bas_file_name` and placed under
`{workspace}.gbai/{bot}.gbdialog/` (or `{bot}.gbdialog/` in the standalone
layout), while an explicit `path` must already be a confined `.gbdialog/` or
`.gbapp/` key in that bot and end in `.bas`; anything else answers
`403 forbidden`. The BASIC is written with `write_to_drive` (failure answers
`502 drive_unavailable`), the dialog row is upserted and a change snapshot is
recorded. The response is `DeployOutcome` plus `ok: true`:
`{id, name, content, graph, bucket, path, history_id, validation}`.

## Version history

`GET /api/ui/designer/history?id=<dialog-id>` (or `?path=<target>`) returns
`{ok, items}` from the newest 50 `designer_changes` rows scoped to the resolved
bot and branch and matching `file_path`. Each item is
`{id, change_type, description, file_path, created_at, preview, deployed_path}`.
The snapshot envelope in `new_content` is a `GraphDocument` (`format`, `name`,
`content`, `graph`, optional `deployed_path`); `preview` is the first 120
characters of the BASIC content and `deployed_path` is set when the row was
recorded by deploy. Saves that change content or graph and every deploy record a
new row; unchanged saves do not.

`POST /api/ui/designer/history/restore` takes `{change_id, dialog_id?}`. The
change must belong to the resolved bot and branch. It restores the snapshot into
the `designer_dialogs` row named by the change `file_path` (a caller-supplied
`dialog_id` must match that id, otherwise the request answers `400 invalid_id`),
upserts the row and records the restore as a new `TOOL` change. A change row
whose `file_path` is not a dialog slug returns the preview `LoadedGraph` with
`id: null` and writes nothing.

## Sample fixture and templates

`botserver/crates/botdesigner/fixtures/designer_mvp_4737.json` is compiled into
the crate by `fixture.rs`. It defines two templates (`welcome` Welcome Dialog
and `support` Support Queue), each with graph JSON, BASIC source, expected
validation and two history snapshots, plus an invalid BASIC sample with pinned
expected errors. Ids are derived from the branch with
`Uuid::new_v5(NAMESPACE_OID, "gb-sample:{branch}:designer:{key}")`.

`POST /api/ui/designer/fixture` seeds the fixture only when the resolved branch
is `SAMPLE_BRANCH_ID`; every other branch answers `403 fixture_forbidden` and is
not modified. Inserts into `designer_dialogs` and `designer_changes` use
`ON CONFLICT (id) DO NOTHING`, and `.bas` files already present in the bot
`.gbdialog/` prefix are skipped. The response reports
`{ok, fixture, branch_id, dialogs_inserted, dialogs_skipped, changes_inserted,
changes_skipped, drive_written, drive_skipped, drive_failed}`; a Drive failure is
counted without rolling back database rows. The fixture JSON contains no
secrets, PII, outbound sends, payments, VM starts or model calls.

## Dialogs

`GET /api/ui/designer/dialogs` answers JSON `{ok, dialogs}` with the newest 50
rows (`id`, `name`, `updated_at`). `POST /api/ui/designer/dialogs` takes
`SaveRequest`, saves through the same graph persistence path and answers
`{ok, id, name, updated_at}`. `GET /api/ui/designer/dialogs/{id}` answers the
`LoadedGraph` JSON with `ok: true` (or `404 not_found`). The `/suite/designer*`
list, create and edit pages consume these JSON responses.

## AI surface

`POST /api/ui/designer/modify` (`DesignerModifyRequest`):
`app_name` (required, must be a safe slug — letters, digits, `-`, `_`, at most
64 characters), `current_page?`, `message`, `context?` with `page_html?`,
`tables?`, `recent_changes?`. It rejects a bad slug with `400`, then asks the
LLM for a JSON change list. A change is applied only when its `file` is a safe
single file name; the local target is confined to
`{site}/{org}/{bot}/{app}/{file}` (`path_guard::confined_write_path`) and the
Drive key to `{bot}.gbapp/{app}/{file}` (checked with `is_confined_drive_key`).
The response is `DesignerModifyResponse`: `{success, message, changes[],
suggestions[], error?}` with each change
`{change_type, file_path, description, preview?}`. With the stub LLM the parse
fails and the handler answers the generic rephrase message with zero changes.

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
server-owned bucket. Drive calls are bridged to `app_state.drive`; without a
configured Drive the list is empty and writes are logged as failures.
`/suite/plugins` renders the page.

## The suite app's contract

`botui/ui/suite/designer.html` and its inline modules call:

| Call | Reality |
|---|---|
| `GET /api/ui/designer/files?format=json` | JSON template/dialog/script list |
| `GET /api/ui/designer/graph?id=\|path=\|template=` | JSON `LoadedGraph`; `POST` upserts by id |
| `POST /api/ui/designer/save?format=json` | JSON `SaveOutcome` with graph + history id |
| `POST /api/ui/designer/validate?format=json` | JSON `ValidationResult` |
| `POST /api/ui/designer/deploy` | JSON deploy outcome or `validation_failed` / `forbidden` / `drive_unavailable` |
| `GET /api/ui/designer/history` and `POST .../history/restore` | JSON history list and restored graph |
| `POST /api/ui/designer/fixture` | JSON seed report; `403 fixture_forbidden` outside the sample branch |
| `GET /api/ui/designer/dialogs*` | JSON dialog list/create/get |
| `/api/files/read`, `/api/files/write`, `/api/files/versions` | the file API, not Designer; only Drive-opened scripts use `/api/files/write` to save |
| legacy `hx-*` paths `/files`, `/load`, `/save`, `/validate` | still answer HTML fragments |

## Not present

The replaced page and some older descriptions invented a different API:

| Claim | Reality |
|---|---|
| `GET /files?bot=&path=` returning `{files, directories}` | `format=json` returns `{templates, dialogs, scripts}`; bot and bucket are server-owned and no `path`/`bot` filter exists |
| `GET /load?bot=&path=&version=` returning content JSON | `GET /load` is the legacy HTML canvas; graph JSON is on `GET /graph` |
| `POST /save` returning `{success, size, line_count, syntax_valid, saved_at}` | JSON `SaveOutcome` (`id, name, content, graph, validation, updated_at, history_id, created, ok`) |
| `POST /validate` known only as HTML or returning an unknown-keyword error | `format=json` returns `ValidationResult` from the line scanner plus the graph checks |
| `GET /export?format=ast\|json` downloading compiled bytecode | `GET /export` returns BASIC text; `POST /export` returns JSON with `filename, content, validation` |
| dialog CRUD returning `file_count`, `template`, `files` | JSON `{ok, dialogs}` / `{ok, id, name, updated_at}` / `LoadedGraph` |
| status codes 201/409 and conflict detection | success is `200`; errors use `400` (`invalid_*`, `validation_failed`, `missing_target`), `403`, `404`, `502`; no ETag or conflict check |
| a `bot` parameter selecting another bot | bot and bucket are server-owned; the only template selector is `template=<key>` |
| a wider template gallery or chat preview execution | only the two fixture templates; Validate checks structure and Export/BASIC only produces text |

## See Also

- [File Operations](files-api.md) — raw file management
- [Compilation](compilation.md) — BASIC compilation pipeline
- [Tool Definition](tool-definition.md) — how tools are registered
- [Storage API](files-api.md) — Drive (OtterIO) integration

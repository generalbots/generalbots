# Designer 🟡 PREVIEW — Visual Builder

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/designer-flow.svg" alt="Designer pipeline flow" width="960" height="416"></div></figure>

> **Node-graph editor for bot dialogs (`.bas`)**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/designer-screen.svg" alt="Designer Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Designer is the suite app with id `designer` (`botserver/src/apps/registry/entries.rs`,
"Low-code app and page designer", `/suite/designer.html`). It edits a bot dialog
as a graph of BASIC statements: each node is one statement, connections carry the
execution order, and the graph is exported to `.bas` source.

The page is titled **Dialog Designer** and its header comment names it a
`.bas Visual Editor` (`botui/ui/suite/designer.html:1-2`). There is no separate
flow language — the artifact is the BASIC script.

---

## The interface

| Region | Element id | What it holds |
|---|---|---|
| Toolbar | — | New, Open, Save, Undo, Redo, Validate, Export, Search, Deploy, Magic, History, Edit Text |
| Toolbox | `.toolbox-panel` | The 16 statement nodes, grouped in five sections |
| Canvas | `#canvas`, `#canvas-inner` | Node graph, the connection layer (`#connections-layer`) and the alignment guide layer (`#designer-guides`) |
| Properties | `#properties-panel` | Editable fields of the selected node, exact X/Y/W/H geometry (`#designer-geometry-group`) and the component hierarchy (`#designer-hierarchy`) |
| Magic | `#magic-panel` | AI suggestions for the current graph |
| Minimap | `#minimap` | Overview of the graph with a viewport rectangle |
| Status bar | `#node-count`, `#connection-count`, `#zoom-value`, `#save-status` | Node and connection counts, zoom, last save state |

Panning and zooming are direct manipulations of the canvas transform; zoom has
dedicated `#zoom-in` / `#zoom-out` controls. The context menu (`#context-menu`)
is the secondary action surface for a node or a connection.

### Nodes

The toolbox exposes exactly these node types, in five groups
(`botui/ui/suite/designer.html`, `nodeTemplates` in
`botui/ui/suite/designer/01_state.js:23-155`):

| Group | Nodes |
|---|---|
| Conversation | `TALK` (message), `HEAR` (variable + type: STRING, NUMBER, DATE, EMAIL, PHONE) |
| Logic | `WAIT` (seconds), `IF` (condition, true/false outputs), `SWITCH` (expression), `FOR EACH` (item variable + collection) |
| Data | `SET` (variable + expression), `GET` (URL + result variable), `SAVE` (filename + data) |
| Actions | `SEND MAIL` (to, subject, body), `CALL` (procedure + arguments), `POST` (URL, body, result variable) |
| Memory | `SET BOT MEMORY`, `GET BOT MEMORY`, `SET USER MEMORY`, `GET USER MEMORY` (key + value/variable) |

`IF` is the only node with two labelled outputs; `FOR EACH` adds a loop output.
Nodes are dragged from the toolbox onto the canvas and connected by dragging from
an output port to an input port.

### Guides, alignment and precise geometry

Dragging one node or a multi-selection shows smart guides against the canvas
edges/centre and the other nodes' edges/centres, plus a live width × height
readout (`botui/ui/suite/designer-inline-guides.js`, geometry in
`botui/ui/suite/designer-inline-geometry.js`). Holding Alt moves without
snapping; Escape restores the drag origin. A dragged group is clamped to the
canvas.

The align toolbar (`#designer-align-toolbar`, left/centre/right/top/middle/bottom)
is enabled when at least two nodes are selected; locked nodes keep their
position. Selection also works from the hierarchy list (`#designer-hierarchy`),
where Ctrl/Cmd/Shift adds or removes a node
(`botui/ui/suite/designer-inline-hierarchy.js`).

The properties panel renders an editable `#designer-geometry-group` with exact
X/Y/W/H values and a lock checkbox; changing X or Y moves the whole unlocked
selection by the same delta, and widths/heights survive re-render and undo
(`botui/ui/suite/designer-inline-properties.js`, `designer-inline-nodes.js`).
Arrow keys nudge by 1 px and Shift+Arrow by 10 px.

### Files, graph persistence, validation, export and deploy

Open lists templates, saved dialogs and `.bas` scripts in the bot's
`.gbdialog` folder (`GET /api/ui/designer/files?format=json`; the HTML fragment
is kept for the legacy htmx path). Saved dialogs load through
`GET /api/ui/designer/graph?id=`, drive scripts through
`GET /api/ui/designer/graph?path=` and templates through
`GET /api/ui/designer/graph?template=`. The graph (nodes with fields, geometry
and lock state plus connections) is persisted as JSON
(`gb-designer-graph-v1`) in the dialog's `description` column and the
generated BASIC in `content`; `POST /api/ui/designer/graph` and
`POST /api/ui/designer/save` upsert by `id` instead of creating a new uuid on
every save. Drive-opened scripts keep the local file/Drive save path.

Validate sends the current graph to `POST /api/ui/designer/validate?format=json`
and renders the JSON `ValidationResult` in `#designer-validation-panel`. The
server validates both the generated BASIC (`validators.rs`) and the graph
structure (`graph/validate.rs`): duplicate/missing node ids, unknown node
types, dangling/self connections, duplicate connections and unconnected `IF`
branches. The legacy HTML panel remains without `format=json`.

**Export** builds deterministic BASIC from the graph
(`graph/generator.rs`, mirrored in `designer-inline-graph.js`) with no
timestamp, so repeated exports match. The toolbar downloads the `.bas`; the
server exposes `GET /api/ui/designer/export?path=` as a `text/plain`
attachment and `POST /api/ui/designer/export` as JSON
`{filename, content, validation}`.

**Deploy** posts the graph to `POST /api/ui/designer/deploy`. The server
validates first (invalid graphs return `validation_failed` with the errors),
resolves the default bot's Drive location (`{branch}.gbai/{bot}.gbdialog/` in
the org `.gborg` bucket, or `{bot}.gbdialog/` in a standalone `{bot}.gbai`
bucket), confines the target to that `.gbdialog/<file>.bas` tree (or a confined
`.gbapp`/`.gbdialog` `.bas` key from the resolved tree) and writes it via the
Designer Drive closure; it then upserts the dialog and records the change
snapshot. Path denials answer `forbidden`, missing storage answers
`drive_unavailable`; the UI shows localized status text and never invents a
bucket prompt. **Edit Text** opens the same dialog in the suite text editor
(`botui/ui/suite/designer-file-context.js:37`). The list, new and edit pages are
served at `/suite/designer`, `/suite/designer/new` and
`/suite/designer/edit/{id}` and return JSON from `/api/ui/designer/dialogs*`.

### Keyboard

The handler implements Ctrl/Cmd + `S` (save), `O` (open), `Z` (undo, with Shift
for redo), `Y` (redo), `C` (copy node), `V` (paste node)
(`botui/ui/suite/designer/05_history_keyboard.js:48-80`). Undo and redo work on
an in-memory snapshot stack, so history does not survive a reload.

### Magic

The Magic panel sends the current node types, fields, connection count and file
name to `POST /api/ui/designer/magic` and renders the returned suggestions; when
the endpoint does not answer with `2xx` the panel falls back to local suggestions
(`botui/ui/suite/designer/designer-magic.js:11-45`).

### Version history

The History button opens a panel that lists persistent versions of the current
dialog from `GET /api/ui/designer/history?id=` (or `?path=` for a script).
Saves and deploys record a graph + BASIC snapshot envelope in the
`designer_changes` table scoped to the server-resolved bot and branch; the
panel labels each row as saved or deployed and shows the timestamp/preview.
Restoring a version calls `POST /api/ui/designer/history/restore` with
`{change_id, dialog_id}`, which restores the dialog row and records the restore
as a new change; a graph that has never been saved shows the localized empty
state instead of an error. The in-memory undo/redo stack is separate and still
does not survive a reload.

### Sample fixture and templates

`botserver/crates/botdesigner/fixtures/designer_mvp_4737.json` defines the
deterministic Designer fixture: two templates (a branching welcome dialog and a
support loop), each with graph JSON, BASIC source, expected validation, and two
`designer_changes` snapshot rows, plus an invalid sample used to pin validation
messages. Ids are derived from the branch id with
`Uuid::new_v5(NAMESPACE_OID, "gb-sample:{branch}:designer:{key}")`; seeding uses
`ON CONFLICT (id) DO NOTHING` for `designer_dialogs` and `designer_changes` and
skips `.bas` files already present in the resolved bot's `.gbdialog` folder. The dedicated sample
branch (`SAMPLE_BRANCH_ID`) auto-seeds when its dialogs, scripts, graph or
history are read, so a fresh demo login has usable data for all three flows.
**Load sample data** in the open dialog, or `POST /api/ui/designer/fixture`,
seeds the sample branch on demand and reports inserted/skipped counts; any
other workspace receives `fixture_forbidden` and is not modified. The fixture
contains no secrets, PII, outbound sends, payments, VM starts or model calls.

---

## Chat reachability and current parity

Designer-style editing is not a separate chat protocol. Editor operations are
reached through the same declarative command surface as every other suite app:
the model emits a `{"__api_call__": {...}}` block, discovers a command with
`api.find`, and executes it with `api.exec` or a curated verb name
(`botserver/src/core/bot/api_catalog/commands_list/mod.rs:53-62`). There is no
dedicated BASIC keyword for undo, redo, confirm or track-changes: editor verbs
live in the API command catalog, not in `botbasic_*`.

The curated catalog is a set of `AppCommand` entries
(`botserver/src/apps/commands/app_command.rs:3-24`). Each entry carries an app
id, name, label, summary, **named parameters with free-text descriptions**, a
deep link and a single `admin_only` boolean. Verb-to-route bindings live in
`botserver/src/apps/commands/verb_endpoints/table/office_endpoints.rs`; composite
Docs and Sheet dispatchers live in
`botserver/src/core/bot/api_catalog/docs_verbs.rs` and
`botserver/src/core/bot/api_catalog/sheet_verbs.rs`.

Chat-reachable editor verb families today, taken from those bindings and catalog
entries:

| App | Representative verbs |
|-----|----------------------|
| Docs | `docs.list`, `docs.create`, `docs.update`, `docs.get`, `docs.save`, `docs.delete`, `docs.search`, `docs.outline`, `docs.collaborators`, `docs.ai`, `docs.footnote.add`, `docs.comment.add`, `docs.track_changes.enable`, `docs.compare`, `docs.toc.generate` |
| Sheet | `sheet.create`, `sheet.cells.set`, `sheet.get`, `sheet.import`, `sheet.export`, `sheet.chart.create`, `sheet.conditional_format.apply`, `sheet.pivot.create`, `sheet.delete` |
| Slides | `slides.create`, `slides.get`, `slides.slide.add`, `slides.slide.delete`, `slides.slide.duplicate`, `slides.slide.notes`, `slides.element.add`, `slides.media.add`, `slides.element.delete`, `slides.theme.set`, `slides.export` |
| Canvas | `canvas.list`, `canvas.get`, `canvas.create` |

`sheet.cells.set` additionally accepts `styles`, `formats`, `conditional` and
`chart`/`charts` and applies them to the same sheet in one call
(`sheet_verbs.rs:103-115` and `:203-246`).

Full parity with typed operations, scopes, confirmation and undo is **not**
claimed. Issue #2448 tracks the gap and its acceptance criteria were still
unverified at the last triage. Concretely, the following are **not** implemented
in the catalog today:

| Requirement (#2448) | Current state in source |
|---------------------|-------------------------|
| Typed request/response JSON schema per verb | `AppCommand.params` is `&[(&str, &str)]` — names and free-text descriptions only (`app_command.rs:14-15`); there is no schema field. |
| Scopes read/write/share/admin, resolved from role and enforced per verb | Only `admin_only: bool` (`app_command.rs:22-23`). The consent classifier derives read/delete/update from the verb suffix, not a per-verb scope (`consent_class.rs:6-13`). |
| Preview-then-confirm with a diff summary for destructive verbs | The consent gate emits a permission card carrying `{command, params}` detail (`consent_gate.rs:134-154`); no diff summary is generated. |
| One command undoes the last agent batch | `/api/editor/undo` exists (`endpoint_inventory_editor_email.rs:10`, `crates/boteditor/src/routes.rs:15`) but its stack is recreated on every request (`editor_registry()` in `crates/boteditor/src/handlers/mod.rs:70-72`), so it is not a persistent cross-request or agent-batch undo. |
| Idempotency keys for batch plans | No idempotency field exists in the command catalog. |
| Parity CI test (toolbar action mapped to a catalog verb) | No `data-verb` mapping test was found in the source tree. |

A mutating command can still prompt for permission: the `__api_call__` handler
runs a consent gate that classifies the action by verb suffix and returns a
pending request or a denial (`api_call/handle.rs:130-184`). This is a permission
prompt, not the preview-with-diff flow the parity epic requires.

---

## Not in the product

| Capability sometimes attributed to Designer | Status |
|---|---|
| Component palette with Ask, Menu, Show, Branch, Loop, End, AI, KB-search, Classify or Extract nodes | Not implemented. The palette is the 16 BASIC statement nodes above. |
| Chat "Preview" window that runs the flow | Not implemented; Validate checks the graph and Export produces deterministic BASIC text. |
| Template gallery (FAQ bot, Support, Sales, Appointment, …) | Two fixture templates are exposed in the open dialog (Welcome Dialog, Support Queue); a wider gallery is not implemented. |
| Drag-and-drop flow that is stored as JSON instead of `.bas` | Implemented as graph JSON alongside generated BASIC in `designer_dialogs`; Deploy writes the `.bas` script to the bot bucket. |
| Keyboard shortcuts `T`, `H`, `A`, `B`, `E`, `G`, `F`, `Ctrl+P`, `Ctrl+Enter`, `Ctrl+D`, `Ctrl+E`, `Ctrl+I` | Not handled. Only the six combinations listed under Keyboard are. |
| `{variableName}` text interpolation inside node fields | Not implemented; values are placed into the generated BASIC verbatim. |

---

## See also

- [Sources App](./sources.md) — prompts and templates the bot reads
- [Chat App](./chat.md) — where the resulting dialog runs
- [How To: Write Your First Dialog](../how-to/write-first-dialog.md) — the `.bas`
  source form of the same artifact
- [App Generation](../../05-multi-agent/app-generation.md) — how apps are
  generated instead of drawn

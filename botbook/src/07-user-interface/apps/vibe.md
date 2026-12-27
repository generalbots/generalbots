# Vibe — AI Development Environment 🟡 PREVIEW

> **Chat-driven coding, deployment, and infrastructure management**

> **Stable.** Vibe is one of the three supported surfaces in the suite, alongside Chat and Explorer. The Vibe specialist apps (Knowledge Graph, Metrics, Deploy, Database, Compute Metering, Project Members) are preview.

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/vibe-screen.svg" alt="Vibe Interface Screen" width="960" height="600"></div></figure>

> [!NOTE]
> **Planned Features & Future Scope [SOON]**
> * **Hermes Agent Harness [SOON]**: An advanced cognitive loop system following formal harness engineering patterns for autonomous multi-step software construction.
> * **Advanced Vibe Knowledge Graphs [SOON]**: Formal deep semantic mapping of project use cases and code logic databases using advanced graph engines.

---

## Overview

Vibe is the integrated development environment inside General Bots Suite. Describe what you want to build in plain language and Mantis AI agents generate task nodes, write code, run commands, and deploy — all from a single interface.

### Project context, Review and Run

The run controls keep the active project, branch and editor file visible. A
quick project switcher next to Run mirrors the project navigator. **Run project**
opens the development runtime; **Deploy** stays a separate command and first
asks for an explicit confirmation inline — it never opens a blocking browser
dialog.

The Run Dock carries a **Review changes** split view built from
`GET /api/git/status` and `GET /api/git/diff/:file`. **Previous change** and
**Next change** move through the diff; collapsing the pane keeps its scroll
position and returns focus to the toggle. The **Output** pane is collapsible and
mirrors the current run card and last runner-log lines.

Switching projects during a slow run keeps that run's output with its own
project: the run archive snapshots the run card and events before the switch and
restores them when the project is selected again. A failed or cancelled run
shows an inline recovery bar offering **Retry** and **Open log**. **Retry**
calls `POST /api/vibe/run/:run_id/retry`: the earlier run and its results stay
intact, the child run keeps the configured tool-call limit and budget
unchanged, and it starts without automatically replaying side-effectful calls.

When a run stops because its configured tool-call limit leaves a requested call
unexecuted, it ends as `failed` with the limit and skipped tool names in the
error/terminal API, event stream and durable record; produced files remain in
the workspace and no completion event is emitted.

**Ask about this change** hands the selected changed line to Chat while
preserving the reviewed project, project ID, branch and file identity in both
the draft preview and the sent message; sending does not change the active
Vibe project selection. With code sharing off the draft carries metadata
only; opting in adds only the currently selected changed row inside the
bounded context. A project or branch change reloads the review and invalidates
the old draft: a stale or incomplete context is refused with an explicit
error and a **Retry** action, and attachment read failures surface a localized
retryable toast. A closing Chat window is not offered as a handoff target.

---

## Features

### Chat-Driven Development
Type a request in the chat panel. Mantis #1 classifies the intent via `POST /api/autotask/classify`, generates a plan, and creates task nodes on the canvas.

Choosing Chat for a selected Vibe project prefills an `@project` mention. That
turn passes the consent gate before `POST /api/vibe/run`; a pending request is
shown with the normal consent card and starts no run until the user approves it.
Approval resumes the reviewed project and intent through the same gate, and a
started run reports its run ID with a Run Logger link and live state.

### Canvas (Task Nodes)
Each task is represented as a node on the horizontal canvas showing:
- File count, estimated time, token usage
- Status (Planning → In Progress → Done)
- Sub-tasks (expandable file list)
- **Details** button — fetches full task info from `GET /api/autotask/tasks/:id`
- **Delete** button — removes node from canvas

Canvas state is **persisted in localStorage** (`vibe-canvas-nodes`) and restored on page load.

### Ribbon Toolbar
Commands are grouped by pipeline stage so each tab shows only the actions that
apply to that phase:

| Stage | Commands |
|-------|----------|
| **PLAN** | New Project · Designer · Knowledge Graph · Database |
| **BUILD** | Code Editor · Terminal · Browser · Source Control · Database |
| **REVIEW** | Approve & Resume · Deny & Cancel · Knowledge Graph · Review Changes |
| **DEPLOY** | Deploy · Push · Members |
| **MONITOR** | Metrics · Deployments · Logs |

Every command maps to a real handler (dialogs, run approve/deny, project create,
members typeahead, knowledge-graph panel, designer deep-link). `review` commands
only take effect while a run is actually waiting at an approval gate.

### Command Palette
Press `Cmd+K` (or `Ctrl+K`) to open the command palette:

| Command | Action |
|---------|--------|
| New file | Opens editor panel |
| Open terminal | Opens terminal panel |
| Git status | Opens git panel |
| Database schema | Opens database panel |
| Clear canvas | Removes all task nodes |
| Deploy | Triggers deployment |
| MCP Servers (`vibe.mcp`) | Opens the single Vibe MCP Servers panel |

Press `Escape` to close. The `vibe.mcp` row is offered through the shared
palette catalog while Vibe is an offered app and the MCP panel exists; another
app's filter hides it, and searching for **MCP** or `vibe.mcp` ranks it first.

### MCP Servers Panel and Vibe MCP Endpoint

The Vibe toolbar and palette include **MCP**, which mounts the existing MCP
Servers panel once inside a Vibe shell window. The panel resolves the selected
project's linked bot from the project record (`bot_id` or `payload.bot_id`) or
from the selected/latest run when the project record has none; a project with
no linked bot shows an unavailable state rather than asking the default bot's
configuration. Enable/disable requests carry that `bot_id`, verify the JSON
response body, revert the switch and offer Retry on failure, then read the
persisted configuration back. Enabling or disabling rewrites only the enabled
column with proper CSV quoting and pads short rows without changing the other
columns.

**Add server**, **Edit** and **Remove** are likewise scoped to the selected
project's resolved bot: every mutation carries the explicit `bot_id` query
parameter — `POST /api/sources/mcp?bot_id=...`, `PUT` and `DELETE`
`/api/sources/mcp/:name?bot_id=...` — never a default bot or project slug. The
form edits name, description, connection type (`stdio`, `http` or
`websocket`), command or URL, arguments, authentication (`none`, API key or
bearer token with header/environment variable), enabled state and
requires-approval flag. It validates the required name (at most 128 characters
without path separators), rejects a duplicate name on the selected bot,
validates the command/URL, argument quoting and authentication variable, and
verifies the persisted list after success: a save must read back the server
with the expected enabled state (and the old name gone on rename), and a
removal must read back absent. A failed save keeps the form open, shows the
error and refreshes the persisted state (a failed removal shows the error and
reads back as well); a project or bot change while the editor is open refuses
the mutation without touching the newly selected project, and an unmapped
project sends no mutation.

Configured servers are not treated as connected merely because a row exists.
`GET /api/sources/mcp?bot_id=...` reports `enabled` separately from verified
`health` (`unchecked`, `connected`, `unavailable`, `stale` or `disabled`) and
keeps the tool count unknown until discovery completes. `POST
/api/sources/mcp/:name/test?bot_id=...` performs a bounded real MCP exchange
(`initialize`, `notifications/initialized`, and paginated `tools/list`) and
reports actual elapsed time, last-checked time and discovered tools; disabled
servers are never probed. Previous results become visibly stale when the
configuration changes, and failures do not expose credentials or connection
details.

Vibe Code also exposes its initialized command registry over an authenticated
MCP Streamable HTTP endpoint at `POST /api/vibe/mcp` (`GET` returns the
discovery document). It supports MCP protocol versions `2025-06-18`,
`2025-03-26` and `2024-11-05` with `initialize`, `ping`, `tools/list` (paginated)
and `tools/call`, plus JSON-RPC error responses for malformed requests, unknown
methods and invalid calls. `notifications/initialized` and
`notifications/cancelled` are accepted without a JSON-RPC reply; cancellation
stops an in-flight handler without returning a false success. Tool names are
wire-safe (`__` for `/`), retain
their original name in discovery metadata, and dispatch through the existing
handlers with project and use-case checks. Handlers that report failure or no
recorded result return MCP tool errors (`isError: true`); direct-only VM tools
such as `shell/run` and `test/run` are not advertised. The existing generated
app resource endpoint `/api/mcp/apps` is unchanged.

### Code Editor
Local lightweight editor surface with:
- File tree sidebar → `GET /api/editor/files`
- Click to open files → `GET /api/editor/file/*path`
- `Ctrl+S` to save → `POST /api/editor/file/*path`
- Syntax highlighting for Rust, JS, HTML, CSS, TOML and other common extensions
- Native textarea fallback when the local editor engine cannot load

### Terminal
Embedded xterm.js terminal connected via WebSocket → `/api/terminal/ws`.

Create, list, and kill terminal sessions via `POST /api/terminal/create`, `GET /api/terminal/list`, `POST /api/terminal/kill`.

### Database Tool
- ER diagram of all tables
- Table viewer with pagination → `GET /api/database/table/:name/data`
- SQL query builder → `POST /api/database/query`
- Row insert/update/delete → `POST /api/database/table/:name/row`

### Git Integration
- Status and diff viewer → `GET /api/git/status`, `GET /api/git/diff/:file`
- Commit → `POST /api/git/commit`
- Push → `POST /api/git/push`
- Branch management → `GET /api/git/branches`, `POST /api/git/branch/:name`
- Log → `GET /api/git/log`

### VM Hosting (incus)
Projects can be hosted on a real container: the `vm/instances` API creates an
incus container per project (tier → CPU/RAM: `small` 1cpu/1GiB, `medium` 2/2,
`large` 4/4) with `VIBE_PROJECT=1` set. Workspace files are copied in and the
app runs on port 80 — `GET /api/vm/instances` reports real incus state
(`running`/`stopped`) read from `incus list --format json`. The dev user must
be in the `incus-admin` group to talk to the incus socket.

### Deployment
Click **Deploy** to package the project workspace and push it to the
self-hosted Forgejo (ALM) instance. The publish path (`/api/deployment/deploy`)
now sends the actual workspace files (skipping `.git`, `node_modules`, `target`,
etc.) so `ForgejoClient::push_app` commits real source — not an empty app —
before the CI/CD workflow runs.

Forgejo runs locally like the other stack components: `localhost:4747`, with
credentials self-provisioned into Vault `secret/gbo/alm` (url/username/password/
API token/runner token) during botserver bootstrap. Consumers resolve
`FORGEJO_URL → ALM_URL → http://localhost:4747` (no hardcoded remote URL).
Real-time progress streams via the task progress WebSocket, shown in the chat panel.

### Publish budgets

Two explicit budgets are enforced before payload bytes reach the proxy or
deployment API, and the same hard ceilings apply to staging checks:

| Publish kind | Total | Files | Per file |
|---|---|---|---|
| Static website | 256 MiB | 4,000 | 25 MiB |
| Source/app | 20 MiB | 2,000 | 20 MiB |

Static-site deploys archive the committed tree to a private temporary file,
check the metadata against the site budget before reading contents, and only
publish files under the project's **Publish directory** (`publish_root`).
Rejections report the actual file count and bytes plus the largest top-level
directories and files (up to five each). New Project (Website), Project Info,
the inline Deploy confirmation and the Deploy dialog render the applicable
budget from the same shared guidance module, including: trim the largest
files or directories, narrow **Publish directory** to the static root, or
offload large media to object storage/CDN and remove it from the published
directory; git-backed repositories can also mark large assets `export-ignore`
in `.gitattributes`.

### External checkouts, large repositories and retry

GitHub URL and Import projects clone the external repository into the
workspace. Clone and import-push deadlines default to 1,800 seconds and can be
overridden per project at creation with `clone_timeout_secs` and
`import_push_timeout_secs` (60–86,400 seconds). Shallow checkout is opt-in:
`shallow_clone: true` requests depth 1 (the **Shallow clone** checkbox in New
Project), and `clone_depth` accepts 1–1,000 with `--single-branch`.

A failed checkout keeps the project row and workspace instead of deleting
them. The project is marked `checkout_failed` with the status moving
`pending` → `active` on success (payload `checkout_state` `pending` →
`ready`) or to `checkout_failed` on failure; its payload carries
`checkout_state: "checkout_failed"` and a retryable `checkout_failure` with
the message and failure time. The create/retry response is HTTP 200 with
`success: false`, code `checkout_failed` and the retained project. The New
Project dialog reports that the project was kept, and the project list shows
a **Checkout failed** chip with the failure message on hover, a **Retry
checkout** button and Project Info's checkout error.

`POST /api/vibe/projects/:project_id/checkout/retry` (Developer role or
higher, `github`/`import` projects only) retries with the persisted policy. A
partial temporary clone with the matching origin is resumed with fetch and
checkout; an interrupted import whose checkout already landed resumes the
internal Git publish; otherwise the leftover is cleared and the repository is
cloned again. Timeout and exit errors include elapsed time, timeout and the
partial/checkout bytes and file count, and cloning is symlink-safe.

### Project Templates
Starter content for a new project is owned by the codebase itself
(`botvibe/src/templates.rs`): a calculator project is seeded with a working
arithmetic service (`calc.js`, `index.js`, `test.js`, `package.json`) and any
other project gets a minimal README starter. Seeding never clobbers existing
work: a non-empty workspace is left untouched, and each starter file is created
only while its path is still absent, so a file that appears during creation wins.

The starter is written only for a workspace Vibe owns (native and internal Git).
A **GitHub URL** project and an **Import** are the caller's repository: the
workspace is that checkout and Vibe writes no starter into it. For the same
reason, opening a project never creates `project.draw`; an existing drawing is
preserved and a missing one is created only through the explicit **Generate
Design** or **Generate (LLM)** action. A retried import resumes an interrupted
partial checkout or internal publish when possible; otherwise it clears the
non-Git leftover of the interrupted attempt and clones the remote again. A
failed checkout retains the project row and workspace with a **Retry
checkout** action.

Because the templates are compiled in, no sample project tree ships at the
repository root; the former `sample-node-app/` fixture was removed (#1326). To
try a hosted Node application, create a project in Vibe and publish it through
the publish path above.

---

## Vibe Agent Gateway (project registry + tool harness)

Vibe is backed by the `botvibe` crate, exposed through `botserver` under the `vibe` feature.

### Project Registry (DB-backed)

Projects live in the `vibe_projects` table (migration `6.5.49-vibe-projects`), replacing hardcoded workspace modeling. Scoped by `org_id`/`branch_id` like other SaaS tables (nil UUID = global default-bot scope):

| Method | Endpoint | Description |
|--------|----------|-------------|
| `POST` | `/api/vibe/projects` | Create project (name, kind: bot/website/custom, repo, framework, env) |
| `GET` | `/api/vibe/projects` | List projects (filter by `branch_id`, `project_type`, `status`; paginate) |
| `GET` | `/api/vibe/projects/:project_id` | Get one project |
| `PUT` | `/api/vibe/projects/:project_id` | Update name/type/repo/framework/env/status/payload |
| `DELETE` | `/api/vibe/projects/:project_id` | Delete a project |
| `POST` | `/api/vibe/projects/:project_id/checkout/retry` | Retry a failed github/import checkout with the persisted policy |

Payload is a free-form JSONB pragma used by agents (deploy hints, hooks, manifest).
Project creation also accepts `clone_url`, `shallow_clone`, `clone_depth`,
`clone_timeout_secs`, `import_push_timeout_secs`, `publish_root` and
`site_config` as described below.

Website projects may store a structured, allowlisted `site_config` object in the
project payload (accepted directly on create/update as `site_config`, merged
without replacing other payload fields). Supported fields are `redirects`
(`from`, `to`, optional `status` 301/302/303/307/308 and `preserve_suffix`),
`headers` (response header name → value), `cache` (path-scoped `Cache-Control`
rules), `error_page` (relative 404 document such as `404.html`) and
`spa_fallback` (`try_files` to `index.html`). Values are validated against
strict character/path allowlists and rendered inside the managed Caddy block for
both the public and test sites on publish, promote and rollback; unknown fields
and unsafe Caddy syntax are rejected before the proxy is touched. Release swaps
preserve the live `.well-known/` directory.

Discovery failures are explicit (#3457): a 401 shows a sign-in action, any other
403/503/malformed response shows Retry, and the last confirmed project selection
is kept. Only an HTTP 200 with `projects: []` shows the "create your first
project" prompt.

### Run API (agent runs)

| Method | Endpoint | Description |
|--------|----------|-------------|
| `POST` | `/api/vibe/run` | Create a run: `{"intent": "...", "use_case": "...", "auto_approve": bool}` |
| `GET` | `/api/vibe/run/:run_id` | Run state + executed tool calls |
| `POST` | `/api/vibe/run/:run_id/cancel` | Cancel a run |
| `POST` | `/api/vibe/run/:run_id/approve` | Approve pending tool calls |
| `GET` | `/api/vibe/runs` | List runs (filters: state, use_case, limit, offset) |
| `GET` | `/api/vibe/tools` · `/api/vibe/tools/:use_case` | Tool discovery |
| `GET` | `/api/vibe/events/:run_id` | Progress event stream (telemetry) |
| `GET` | `/api/vibe/metrics` / `/api/vibe/metrics/:run_id` | Run metrics |

### Real Tool Harness

The tool registry no longer returns stubs — the harness (`botvibe/src/harness/`) implements sandboxed tools operating on a per-project workspace under `VIBE_WORKSPACE_ROOT` (default `/opt/gbo/data/vibe-workspaces/{project}`).

LLM configuration resolves per-bot with the bot's **real branch** preferred
(fixing a bug where a stale `nil`-branch `bot_configuration` row shadowed the
active config and caused every run to fail with `401`). Streamed tool-call
arguments that arrive truncated (invalid JSON) are detected and the turn is
retried non-streaming, so `file/write` never silently emits an empty/corrupt
file. Runs remain queryable during execution (`state=running`) and project
creation is idempotent (re-`POST`ing the same name returns the existing project).

| Tool | Description | Approval |
|------|-------------|----------|
| `file/read` `file/write` `file/list` `file/delete` `file/exists` | Workspace-confined file operations (path traversal guarded) | write/delete require approval |
| `shell/run` | Run allowlisted commands (git, cat, ls, npm, cargo, python3, …) with arg validation, env wipe, timeout | requires approval |
| `git/status` `git/log` `git/diff` `git/commit` `git/init` | Local git operations in the project workspace | commit/init require approval |
| `logs/read` `logs/list` | Runtime log tailing | read-only |
| `test/run` `test/list` | Test suite execution + framework detection | run requires approval |

Any not-yet-wired plugin tool returns an honest error instead of fake success JSON.

### VIBE bridge keywords (chat)

The BASIC surface can drive the agent through the local Vibe API:

| Keyword | Purpose |
|---------|---------|
| `VIBE RUN "{intent}"` | Create an agent run (returns run_id + state) |
| `VIBE STATUS "{run_id}"` | Poll run state + executed tool count |
| `VIBE APPROVE "{run_id}"` | Approve pending tool calls |
| `VIBE CANCEL "{run_id}"` | Cancel a run |
| `VIBE TOOLS` | List available tools |
| `VIBE EVENTS "{run_id}"` | Stream latest progress events |

Example `start.bas`:

```basic
' start.bas — Vibe demo
ADD_SUGGESTION "VIBE RUN \"Criar website institucional\""
ADD_SUGGESTION "VIBE TOOLS"
SET CONTEXT "vibe" = "You are the General Bots assistant. Use VIBE RUN to create projects."
TALK "Olá! Posso criar projetos com o agente Vibe."
```

The demo bot and its `config.csv` are not seeded automatically: create the bot
in Drive and add these lines to its `start.bas`.

---

## Quality Gate (CI)

Every merge to Vibe's agent loop is gated by the `boteval` benchmark suite
(`vibe-200.json` — 210 deterministic contract checks, including 14 live
harness entries). CI runs `boteval-run --gate botserver/crates/boteval/ci/gate.toml`:
exit code 0 allows the merge, 1 blocks it.

There is exactly **one** gate configuration:
`botserver/crates/boteval/ci/gate.toml`. Both consumers read that copy —
the GitHub workflow (`boteval.yml`) and the compiled-in default in
`botserver/crates/boteval/src/ci_gate.rs`. The root
`botserver/crates/boteval/gate.toml` is only a pointer stub; editing it has
no effect.

| Setting | Value | Meaning |
|---------|-------|---------|
| `min_pass_rate` | 0.95 | Overall contract-check pass-rate floor |
| `max_failures` | 0 | Any failed entry blocks the merge |
| `required_tags` | software_development, customer_support, financial_analysis, general, harness | Tags that must be present and evaluated |
| `tag_pass_rates` | 0.90 per required tag | Per-tag floors |
| `max_cost_per_task` | 0.05 USD | Average LLM cost cap (0 disables) |
| `harness_min_tool_calls` | 2 | Minimum tool calls per harness entry |

A unit test (`gate_toml_is_valid_and_complete`) parses the shipped config on
every build so an invalid TOML edit can never silently disable the gate, and
a guard test (`only_one_gate_config_exists`) keeps the root file a
comment-only stub.

---

## Enabling Vibe

Vibe is always available in the suite — no feature gate required. Access it from the desktop icon or via `http://localhost:3000/suite/vibe`.

---

## See Also

- [Tasks](./tasks.md) — AutoTask system that powers Vibe
- [Designer](./designer.md) — Visual bot designer
- [Drive](./drive.md) — File storage backing the editor

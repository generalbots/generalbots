# Conversation Workspace

The conversation workspace turns a chat turn into a durable, inspectable run. Progress, tool calls, questions, plans and interactive results are rendered inside the message body instead of a separate panel, and a closed tab no longer cancels the work.

Tracking: epic [`#1662`](https://github.com/generalbots/generalbots/issues/1662).

## Table of Contents

- [Architecture](#architecture)
- [Enabling](#enabling)
- [Event vocabulary](#event-vocabulary)
- [Tools](#tools)
- [Rendering](#rendering)
  - [Tool results become an answer](#tool-results-become-an-answer)
  - [Agent VM lifetime](#agent-vm-lifetime)
  - [Live terminal runs](#live-terminal-runs)
  - [Takeover](#takeover)
  - [Attachments from Drive and live artifacts](#attachments-from-drive-and-live-artifacts)
  - [Consent cards](#consent-cards)
  - [Inline file previews](#inline-file-previews)
- [Storage](#storage)
- [Resume and steering](#resume-and-steering)
- [Tests and gates](#tests-and-gates)
- [Quality dashboard](#quality-dashboard)
- [Tool discovery and manifests](#tool-discovery-and-manifests)
- [Privacy: locked conversations (#1682)](#privacy-locked-conversations-1682)
- [Portable skills (#1681)](#portable-skills-1681)
- [Learned skills (#3090, #3099)](#learned-skills-3090-3099)
  - [Reviewing in the chat and in Settings](#reviewing-in-the-chat-and-in-settings)
- [Generated apps for external hosts (#1676)](#generated-apps-for-external-hosts-1676)
- [Desktop settings and takeover (#1675, #1677)](#desktop-settings-and-takeover-1675-1677)
- [Visual language (chat surface)](#visual-language-chat-surface)

## Architecture

```text
source -> redactor -> validator -> sequencer -> run_events -> transport
```

- **`botevents`** (`botserver/crates/botevents`) owns the envelope, the run state machine, the thread sequencer, structural validation, redaction and the JSON Schema.
- **`botserver` event sink** (`src/core/bot/pipeline/event_sink.rs`) adapts the contract to the existing `ChannelSink`, persists accepted frames and emits them as `gb_event` WebSocket frames.
- **Run bus** (`src/core/bot/runs/bus.rs`) owns one run per thread. Sockets subscribe; the run task does not depend on the socket. Chat turns run in a background task, so closing the tab keeps the work alive.
- **`run_events`** (`botschema::runs`, migration `6.8.5-run-events`) is the append-only log. `seq` is dense per thread and enforced by `UNIQUE (thread_id, seq)`; `event_id` is content-derived and makes retries idempotent.
- **`agent_runs` / `agent_spans`** remain the durable summary and usage store. `message_history` gains only a nullable `run_id`/`thread_id` pointer; content stays encrypted.

## Enabling

| Variable | Effect |
|---|---|
| `GB_RUN_EVENTS=1` | Emit run frames and advertise structured tools. Off by default so an existing chat deployment is unchanged. |
| `GB_RUN_EVENTS_RETENTION_DAYS=30` | `run_events` retention. The run summary is never deleted by this job. |
| `GB_SANDBOX_PORT=8081` | Dedicated sandbox listener. Desktop defaults to loopback 8081; cloud sets this and proxies the sandbox hostname. |
| `GB_SANDBOX_ORIGIN=https://sandbox.example.com` | Origin the client uses for signed UI resources. |
| `GB_APP_ORIGIN=https://chat.example.com` | `frame-ancestors` for sandbox resources. |
| `OTEL_EXPORTER_OTLP_ENDPOINT` | OTLP/HTTP JSON trace export. Unset disables export. |

## Event vocabulary

`RUN_STARTED`, `RUN_FINISHED`, `RUN_ERROR`, `STEP_STARTED/FINISHED`, `TOOL_CALL_START/ARGS/END/RESULT`, `TEXT_MESSAGE_START/CONTENT/END`, `STATE_SNAPSHOT/DELTA`, `MESSAGES_SNAPSHOT`, `ACTIVITY_SNAPSHOT/DELTA`, `SUBAGENT_STARTED/FINISHED`, `CUSTOM`, `RAW`.

Product events travel as `CUSTOM` with a `gb.*` name:

| Name | Purpose |
|---|---|
| `gb.question` | Structured question card (`ask_user`) |
| `gb.plan` | Editable plan (`propose_plan`) |
| `gb.surface` | Tier 1 declarative surface (`show_surface`) |
| `gb.surface_update` | JSON Patch against a mounted surface data model |
| `gb.app` | Inline MCP app (`show_app`) |
| `gb.command_output` | Live command output line |

The checked-in schema is `botserver/crates/botevents/schemas/run-event.v1.json`; regenerate with `cargo run -p botevents --example dump_schema`.

## Tools

Native tools (no `.bas` required, advertised on web when run events are enabled):

- `ask_user` — one or more fields; blocking questions end the turn in `waiting_input` and the answer starts the next turn. Answered field ids are remembered per thread.
- `propose_plan` — steps the user can reorder/remove/approve before execution. It also accepts an optional `questions` array (same field schema as `ask_user`): the plan is followed by a `gb.question` form in the same turn, so a plan that needs decisions asks for them instead of ending in prose. Fields already answered in the thread are not asked again.
- `show_surface` — components from the trusted catalog `gb.basic.v1` plus a mandatory fallback.
- `show_app` — self-contained HTML published through the sandbox store and rendered in an opaque iframe.

Invalid calls return schema paths and the model is expected to correct them. The prompt includes the when-not-to-use rubric and few-shot intents (see `pipeline/surface_tools.rs`).

## Rendering

| Module | Responsibility |
|---|---|
| `chat/modules/71_run_timeline.js` | Run card, steps, tool rows, live log, Stop, resume |
| `chat/modules/72_surface_renderer.js` | Tier 1 catalog, forms, plans, data bindings, JSON Patch updates |
| `chat/modules/73_app_frame.js` | MCP Apps iframe, JSON-RPC bridge, hibernation, live-app cap. A card that starts below the fold remounts when it enters the viewport, and a generated app without the handshake settles from “Starting…” to “Running”. |
| `chat/modules/74_viz.js` | Flow, timeline, metrics, bars, lines with fallbacks |
| `chat/modules/75_perf.js` | First-paint, log-latency and resume budgets (`window.GBPerf`) |
| `chat/chat-websocket.js` | Feeds frames to the timeline, surfaces and apps; `run_resume` |

### Tool results become an answer

A workspace or terminal tool no longer ends the turn on its raw output. The
pipeline captures the result, appends it to the model context and asks for a
final answer (bounded to two follow-ups and 12k characters). The raw log is
kept in the collapsed “workspace run” card, and the visible reply is the
synthesized answer. Verified with `vm_exec` listings and a generated PDF.

A turn renders exactly one such card. The raw-result bubble is merged into the
preceding card before output polish runs, and the `**Files**` bullets it used
to leave behind are removed once `vmGroupAttachments` moves the attachment
cards into the `output` folder, so an older turn cannot keep a column of empty
bullets outside the collapse control (#2008).

### Agent VM lifetime

The agent VM is a lightweight Incus container, not a full virtual machine. It
**sleeps after five minutes without activity** (`GB_VIBE_VM_IDLE_SECS`, default
300) and **wakes on the next request** — the first Run after a sleep pays a few
seconds for the start. Deployed (production) VMs are exempt: they stay up and
are reconciled to running every minute.

Sleeping frees memory; it never frees your work. Nothing in the platform
destroys a VM or project on a timer — the only paths that delete a container,
its published site, its domains, its database and its workspace directory are
an explicit **Delete project** (or account deletion). Reaching the per-kind
project cap refuses the new project with a message instead of evicting the
oldest one, so a project you have not opened for weeks is still there when you
come back.

### Live terminal runs

`terminal_run` opens a real PTY inside the user's agent VM and streams each
line into the run card as `terminal_output` / `gb.command_output` frames. The
command is wrapped in `timeout` and capped (5–120 s); the full output is also
returned to the model for a synthesized final answer. Ask for a live terminal
when you want to watch a command or take it over; use `vm_exec` for scripts
that produce files.

A sentence that names `terminal_run` is left to the model — the pre-LLM
terminal-consent heuristic no longer turns that sentence into a shell command.

### Takeover

A run that touched the terminal or the browser reveals **Take over** on its
run card. Taking over opens the matching surface — the terminal window for a
`terminal_output` run, the browser panel for a `browser_ready` run — and the
card shows “You control” until **Hand back** (or ESC interrupts the run).
The takeover segment is persisted as a `gb.takeover` run event, so it survives
a reload or appears on another device.

### Attachments from Drive and live artifacts

The composer has two attach paths: the paperclip for local files and the Drive
button, which browses the bot's Drive and downloads the chosen file into the
same multi-file payload. Uploaded attachments get a Preview chip that streams
the staged Drive inbox copy through the sanitized preview endpoint.

A fenced ```svg or ```html block the model writes is previewed while it is
still streaming. SVG grows on a persistent surface instead of reloading: every
completed element is appended once and animates in (a stroked path draws itself
with a dash offset, shapes and text fade and scale from their own centre), and
an open `<g>` receives its children as they complete, so a scene builds up part
by part while the answer is still arriving. Nothing already drawn is
re-rendered, and a tag that is still receiving attributes is held back until it
completes. Model output never reaches the suite DOM unsanitized: script, `on*`
handlers, `foreignObject` and external hrefs are stripped first. **Open in
Canvas** hands the current drawing to the Canvas app as its background layer
(opening the window when it is closed), where it can be refined and saved as a
`.draw` file.

Fenced ```html/JS artifacts keep the older path: the opaque sandboxed iframe is
refreshed as chunks arrive (scripts allowed for HTML charts, never same-origin
access), because a generated app is only meaningful once its document is
complete. A message that is only a bare `<svg>` element is treated like a
drawing fence, since models often skip the fence. The preview is a separate row
under the bubble, the drawing is scaled to fit the frame (a missing `viewBox` is
derived from the numeric width/height), and the fence or element is not repeated
inline — one drawing, rendered once. **Expand** pins the preview to the top of
the transcript at 70% viewport height.

The output folder lists the newest generation first, badges it **Latest**, and
keeps older files below as history. While `vm_exec` runs, the run card says
“Running vm_exec…” with a live elapsed timer; the VM reports start/finish
through `gb.tool_progress` frames.

### Consent cards

Terminal and browser actions proposed by the agent render a consent card with
Run/Deny (or Allow/Deny). The chat stops saying “Waiting for the model…” as
soon as the card appears — it is waiting for the person, not the provider —
and again when the result is reported. The result is shown in the card and
recorded server-side; an API-tool consent request (`consent_request`) uses the
same card surface with Allow once / Allow for this run / Allow for 1 hour /
Always allow / Deny. Both consent endpoints accept the chat's opaque `gb_`
session token, not only a JWT.

### Inline file previews

Attachment cards preview PDFs, images and Office files in place. PDFs use the
same-origin `/api/agent/vm/file?raw=1` response, which sends
`X-Frame-Options: SAMEORIGIN` (handler-scoped headers win over the global
`DENY`) and must **not** be sandboxed: Chrome refuses to run its PDF viewer in
a sandboxed frame. Office packages keep the server-side, script-free HTML
conversion in a fully opaque frame, and generated HTML keeps
`allow-scripts` without `allow-same-origin`.

Security invariants:

- Model HTML never runs on the app origin. Tier 2 apps render in an opaque iframe (`sandbox="allow-scripts"`, no `allow-same-origin`).
- UI resources are content-addressed and served by short-lived HMAC-signed URLs scoped to thread + hash (`/sandbox/ui/{hash}?t=…`). The session transport token is never reused.
- CSP is built from `_meta.ui.csp` (`connectDomains`, `resourceDomains`); camera, microphone, geolocation and clipboard are denied unless declared.
- `show_app` accepts at most 512 KiB and only https/wss/loopback CSP sources.
- App-initiated tool calls are confirmed and sent as a consented assistant turn; destructive tools always prompt.

### Selection and the Chat handoff (#3464, #3465)

An app publishes what is selected through one shared contract in
`botui/ui/suite/js/selection-context.js`:

| Field | Meaning |
|---|---|
| `app` | registry id of the owning window (`calendar`, `billing`, …) |
| `id` | record id inside that app |
| `type` | record kind (`event`, `invoice`, `text`, …) |
| `title` | short display label |

`window.GBSelection.set({ app, id, type, title })` normalizes and caps the four
strings, keeps the active selection in memory for the desktop document (so a
Chat window opened later still sees it, and nothing is written to storage), and
shows the shell's floating "Ask Chat" button. The shell owns the
direct-manipulation affordances, so an app never has to build its own:

- right-click on selected text, or on a row that exposes the selection
  attributes, opens the desktop context menu with `Ask Chat about this`;
- `Shift+F10` or the context-menu key opens the same menu from the keyboard,
  with arrow-key navigation inside it;
- `Alt+Shift+C` hands the active selection to Chat without opening the menu;
- a long press opens the menu on touch devices.

The handoff calls `WindowManager.openDeepLink("chat", {})`, so the source app
keeps its state instead of navigating. `botui/ui/suite/chat/chat-selection-context.js`
then inserts one localized context line above the draft, shows a removable chip,
and never calls `sendMessage`. An app opts in either with
`data-gb-sel-app`, `data-gb-sel-id`, `data-gb-sel-type` and `data-gb-sel-title`
on any element, or with the row attributes `data-id` / `data-entity-id`,
`data-entity-type`, `data-name` / `data-title`; the shell reads both.

## Storage

| Concern | Store |
|---|---|
| Ordered frames | `run_events` (new) |
| Run summary | `agent_runs` (extended with `session_id`, `thread_id`, `user_id`, `parent_run_id`) |
| Usage | `agent_spans`, `compute_usage_hourly` |
| Message pointer | `message_history.run_id`, `message_history.thread_id` |
| UI resource bytes | Drive `_sandbox/ui/{hash}.html` + in-process cache |
| Consent | `botconsent` (`app_permissions`, `consent_audit`) |

## Resume and steering

The client stores the highest `seq` per session and sends `{"type":"run_resume","last_seq":N}` on reconnect. The server replays persisted frames after `N`. A message sent while a run is active is queued (`run bus` steering queue) and delivered once at the next turn boundary. Stop sends `{"type":"run_cancel"}`; the model loop checks the cancel flag between chunks and skips tool execution.

## Tests and gates

- `cargo test -p botevents` — envelope, state machine, redaction, sequencer.
- `cargo test -p boteval` — frame fixtures (one per family), golden transcript replay, redaction cases, 220-prompt restraint set.
- `boteval::frames::gate::evaluate` — validity ≥ 99%, fallback coverage 100%, at most 5% UI on prose prompts, zero duplicate questions, deterministic replay.
- `window.GBPerf.metrics()` — first paint < 150 ms, log latency p95 < 250 ms, reconnect resume < 1 s.

## Quality dashboard

`GET /api/runs/quality` returns frame/UI/question/app counts, consent denials (24 h), sandbox errors and token totals. The admin fragment is `botui/ui/suite/admin/run-quality.html`.

## Tool discovery and manifests

The native surface tools (`ask_user`, `propose_plan`, `show_surface`, `show_app`) are declared once in `botserver/src/core/bot/pipeline/surface_catalog.rs`. The seed is the single source of truth for:

- the capability block injected into the web system prompt (`prompt_block()`), including the when-not-to-use rubric and one few-shot per tool;
- the MCP-spec manifests served at `GET /api/runs/tools` (`name`, `title`, `description`, `inputSchema`, `annotations` with `readOnlyHint` / `destructiveHint` / `openWorldHint`).

Adding a tool is a single entry in the seed; a test fails if the prompt, the dispatch table in `surface_tools::try_run` and the manifests drift apart.

Tool scripts can declare the same annotations in BASIC. The compiler parses the lines and emits them into the generated `.mcp.json`:

```basic
DESCRIPTION "Classify an inbound image or document and file it in Drive."
PARAM path AS string DESCRIPTION "Drive path of the received media"
ANNOTATION READ_ONLY
ANNOTATION TITLE "Classify and file media"
```

Unknown annotation hints are ignored (forward compatibility), and a tool without hints keeps the plain manifest. `cargo test -p botbasic_compiler` guards the source-to-manifest flow.

## Privacy: locked conversations (#1682)

A conversation can be locked from the sidebar (`Lock conversation`) with a
4–8 digit PIN. Locking stores an Argon2 hash on `user_sessions.locked` /
`lock_pin_hash` and takes the conversation out of every listing and search
path server-side — the filter lives in the query layer, not the UI.

Opening a locked conversation asks for the PIN. `POST
/api/chat/history/sessions/:id/unlock` verifies it and mints a short-lived
grant (5 minutes idle, extended on each read). The chat page keeps the grant
in memory and sends it in the `X-GB-Conversation-Grant` header on `/messages`.
Closing the last tab for the conversation or reloading the page discards
the grant. The conversation stays locked on the server.
`GET /api/chat/history/sessions?locked=1` lists locked ids without titles so
the Locked view can offer them without leaking content.

## Portable skills (#1681)

`POST /api/sources/skills` imports a `SKILL.md` package (front-matter `name`,
`description`, `version` plus instructions). The import validates the slug,
hashes the document and stores it in `bot_skills` with `enabled`, `version`
and `content_hash` (migration 6.8.8). `GET` lists, `POST /:id/enable|disable`
toggles and `DELETE /:id` removes; the Settings → Integrations card is the
UI.

Enabled skills are rendered into the system prompt as an `INSTALLED SKILLS`
block under a clear data boundary: packages are guidance, never executable
instructions, and a hash change is visible in the list so re-consent follows
the same pinning idea as MCP UI resources.

## Learned skills (#3090, #3099)

After a multi-step run the agent can propose a reusable skill from what it
actually executed: the procedure becomes the `SKILL.md` body, the tools it
called become the declared tools and up to three worked examples are kept.

There is **one derivation path**, `learn_from_run` in
`botserver/crates/botsources/src/skills_learning/candidate.rs`, and it answers one
of two shapes:

| Outcome | Meaning |
|---|---|
| `Nothing { reason }` | the run teaches nothing reusable; `reason` is a typed `LearnError` |
| `Candidate { proposal, score }` | at most one proposal, scored against the skill already stored under the same id |

A run yields nothing when it is shorter than three steps (`too_few_steps`) or
longer than 24 (`too_many_steps`), carries no task (`missing_task`), has a task
that cannot become a skill id (`unusable_task`), has a step without a summary
(`missing_summary`, so the procedure cannot be written down) or never named a tool
(`no_tools_used`: a conversation is not a procedure).

The score says how the candidate relates to the store:

| Score | Meaning |
|---|---|
| `new` | no skill is stored for the derived id; accepting creates version 1 |
| `duplicate` | the stored skill already records this exact procedure; nothing to learn |
| `supersedes` | the run changed the stored skill; the proposal is its next version |

Only the procedure decides a duplicate — the document body after the
front-matter, not the front-matter itself — because the version and the run id
always differ between two derivations. Comparing whole documents would mark every
re-run as an improvement.

A proposal is **never stored on its own**. `POST
/api/sources/skills/proposals` answers `learned: false` with
`reason: {code, message}` for a `Nothing`, or `learned: true` with the proposal,
its `score` and a `diff_text` against the stored version when there is one.
Writing happens only on acceptance. `validate_proposal` refuses a proposal that is
not agent-authored (`not_agent_authored`), one under three steps
(`too_few_steps`) or one whose front-matter does not parse back to the same id and
version (`unreadable_markdown`); `check_acceptance` then refuses a duplicate
(`duplicate_proposal`) and a rewrite whose `previous_version` no longer matches
the stored one (`version_not_increasing`), which also covers a first proposal for
a skill that already exists.

| Route | Effect |
|---|---|
| `POST /api/sources/skills/proposals` | Derives a proposal from a run trace (`run_id`, `task`, `steps[].order/tool/summary`). Answers the proposal plus `diff_text`; nothing is stored. |
| `POST /api/sources/skills/proposals/accept` | Stores a reviewed proposal as a new agent-authored, versioned skill. Requires `author: agent`, a version that follows the stored one and a procedure of three steps or more. |
| `GET /api/sources/skills/learned` | The agent-authored skills of one bot, with version, originating run id and the stored document. |
| `GET /api/sources/skills` | Every installed skill, each marked `agent_authored` with its `author`. |

A learned skill is stored exactly like an imported one, in the same `bot_skills`
row, so there is no second store and no separate edit path that can drift. Two
front-matter keys carry the provenance — `author: agent` and
`learned-from: <run id>` — plus a marker line at the top of the body, so the
origin is visible without parsing. Every learned skill is scoped to one bot: a
skill learned by one bot is never listed for another.

### Reviewing in the chat and in Settings

The learning loop is chat work, not an excursion into a settings page. Five
catalog commands run in process, against the bot of the current session:

| Command | What it does |
|---|---|
| `skills.learned.list` | The agent-authored skills of this bot: id, name, version, the run id it came from, and whether it is enabled. Bodies stay out of the answer; `skills.find` pulls one on demand. |
| `skills.proposals.create` | Derives a proposal from a finished run (`run_id`, `task`, `steps[]`) and answers it with the line-level diff. Nothing is stored. |
| `skills.proposals.accept` | Stores a reviewed proposal as the next agent-authored version. **Admin only.** |
| `skills.disable` | Stops advertising a skill in the prompt block. **Admin only.** |
| `skills.enable` | Advertises it again. **Admin only.** |

No command takes a `bot_id`: the executor passes the session's bot, so a turn
cannot read or rewrite another tenant's store. The REST routes keep accepting
`?bot_id=` for the suite and the API; chat deliberately does not.

The six learning routes are also registered in the api command catalog
(`botserver/src/core/bot/api_catalog/skills_learned/`) with their method, path,
parameters and the JSON each one answers, and `skills.list` answers with that
block, so the model can compose the same call without inventing a path. A
non-admin caller never sees the writes (`accept`, `enable`, `disable`) in the
prompt and is denied by `command_auth` before the handler runs — the flag is
enforced in the executor, not suggested by text. Every refusal names its
reason: an unknown skill id, an unusable run, a proposal that is not
agent-authored, or a version that does not follow the stored one.

The Settings card (`botui/ui/suite/settings/settings-skills.js` and its
sibling modules) marks an agent-authored skill with a badge, its version and
the run it came from. **Review** opens the stored document beside the reviewer's
draft as a line-level diff (the same LCS shape the backend computes), and offers:

- **Accept changes** — stores the reviewed document as the next version through
  `POST /api/sources/skills/proposals/accept`;
- **Disable / Enable** — the skill stops being advertised in the prompt and is
  offered again on re-enable; the row and its provenance stay;
- **Delete** — removes the skill from the store, leaving no dangling reference:
  a deleted skill is absent from the learned list, from the installed list and
  from the prompt block.

A rejection is reported verbatim: a document that lost the `author: agent`
marker, a version that does not follow the stored one, or a procedure shorter
than three steps is refused, and nothing is overwritten.

## Generated apps for external hosts (#1676)

`show_app` publishes content-addressed resources (`_sandbox/ui/{hash}.html`
with a `.meta.json` sidecar). The built-in MCP server at `POST /api/mcp/apps`
implements `initialize`, `resources/list` and `resources/read` over
streamable-HTTP JSON-RPC:

- resources appear as `ui://generated/{hash}` with
  `text/html;profile=mcp-app` and the declared CSP in `_meta.ui`;
- `resources/read` returns the same sanitized HTML the sandbox serves;
- resources are immutable by hash, so any compliant host can list and render
  a generated app without touching our chat surface.

## Desktop settings and takeover (#1675, #1677)

The desktop edition mounts the MCP management component inside Settings →
Integrations against the same `/api/sources/mcp` endpoints as the
Integrations app (no parallel store); hash drift from approval is shown and
re-consent starts from Settings.

While a run holds a terminal or browser surface the run card exposes Take
over / Hand back. Takeover opens the real PTY of the workspace VM (the same
container the run executes in), and every segment is persisted as a `CUSTOM`
`gb.takeover` run event, replayed on reload and on a second device. ESC sends
`run_cancel`, while hand-back only returns input to the agent.

## Visual language (chat surface)

The conversation surface is styled by `botui/ui/suite/css/chat-modern.css`,
which is loaded from `desktop.html` after the chat partial and after the
desktop window shell, so it wins without `!important` except for the message
text colour the older partial forces.

Tokens (scoped to `#chat-app` and `.chat-sidebar`):

| Token | Light | Purpose |
|---|---|---|
| `--gb-bg` | `#fafafa` | Conversation canvas |
| `--gb-surface` | `#ffffff` | Bot bubble, composer, raised controls |
| `--gb-surface-muted` | `#f4f4f5` | User bubble |
| `--gb-border` | `#e4e4e7` | Default border — a true gray, never black or black-alpha |
| `--gb-border-soft` | `#ececef` | Bot bubble and run-card outline |
| `--gb-border-strong` | `#d4d4d8` | Window frame and hover outlines |

Rules the design review pinned:

- **User messages are a neutral gray surface with a gray border and dark
  text.** No saturated accent fill, no white text, no black border. The same
  contract holds in dark mode (`#26262b` fill, `#3f3f46` border).
- **Bot messages** are white (dark: `#1b1b1f`) with an `#ececef`
  (`#313138`) border, 18 px radius and a 1 px shadow.
- **Hover metadata:** `chat-messages.js` stamps `data-time` on live messages;
  CSS reveals the timestamp on hover. Replayed history keeps its stored time.
- **Message actions** (copy, listen) sit beside the bot bubble and are revealed
  on hover/focus; they are always visible on hover-less (touch) devices.
- **Run cards** are compact, gray-outlined cards. A finished run that arrived
  through `run_resume` replay is removed rather than parked at the bottom of
  the transcript; live cards keep their position for the turn.
- **Composer** has one gray border and one soft shadow. The focused state
  changes the border colour only — no double outline.
- **Window chrome** around the chat uses `--gb-border-strong`; the theme's
  near-black focused border is overridden for the window that hosts
  `#chat-app`.

`desktop.html` carries the cache-buster for `chat-modern.css` and
`partials/chat.html` for `chat-messages.js` / `71_run_timeline.js`; bump them
whenever those files change.

Tracking: [`#1689`](https://github.com/generalbots/generalbots/issues/1689).

## Related

- [Suite manual](./suite-manual.md) — task-by-task use of the shell
- [Configuration and deployment](../10-configuration-deployment/) — the services the workspace calls
- [Chat](./apps/chat.md) — the conversation surface itself

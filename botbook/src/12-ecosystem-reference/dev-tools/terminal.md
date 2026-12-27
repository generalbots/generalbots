# Terminal

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/terminal-screen.svg" alt="Terminal Interface Screen" width="960" height="600"></div></figure>

The suite console: a browser terminal attached to a virtual machine, for the
work that is easier to type than to click — inspecting files, running a build,
checking a service. It is a developer tool (registry `category: "dev"`), not a
task a suite user performs, which is why the app page lives in this reference
chapter rather than in the user guide.

Authority: `botui/ui/suite/terminal/` (shell and modules),
`botserver/src/api/terminal/routes/` (create/list/kill/WebSocket), and
`botserver/src/apps/registry/entries_extra.rs:147-155`.

## What the window offers

| Control | Behaviour |
|---|---|
| **Tabs** | One terminal per tab; `+` opens another and each tab negotiates its own session |
| **VM picker** | *Workspace VM*, or a project VM the caller can access (`/api/terminal/status`, `/api/agent/vm/status`, `/api/vibe/projects/.../vms`) |
| **Reconnect** | Starts a new shell for the selected VM |
| **History** | Saved sessions and the persisted command audit; opens one entry to read its output excerpt |
| **Clear** | Empties the visible buffer |
| **Find** | Search inside the terminal (also `Ctrl+Shift+F`) |
| **Status** | Connection state and terminal size (`WS`, columns × rows) |

The window is opened from the launcher with `hxGet: /suite/terminal/terminal.html`
(`js/sidebar_a_core.js:28`); the registry also advertises
`/suite/partials/terminal.html`.

## Cookie sessions, CSRF and unavailable runtime

Both the direct fragment and the desktop shell load the standalone security
bootstrap and the terminal auth transport: cookie sessions echo the readable
`csrf_token` cookie as `X-CSRF-Token` (retrying once after `/api/auth` refreshes
it), while legacy Bearer callers keep using the same helper.

When the host has no Incus runtime, `/api/product` and `/api/terminal/status`
report `agent_runtime_state: "runtime_not_installed"` with the operator reason.
The terminal shows that reason as an unavailable runtime state, and
`POST /api/terminal/create` refuses with `agent_runtime_unavailable` before
spawning a PTY instead of claiming that a workspace VM needs to be started.

## It is a VM shell, never the server's shell

`POST /api/terminal/create` refuses to spawn a terminal without a container
(`handlers.rs:15-56`): a container-less session would be a PTY on the botserver
host itself. When the caller is allowed, the session runs:

- in the caller's own agent VM (the workspace where conversation files live),
  opened by sending a message in chat first; or
- in a `vm_instances` container of a project the caller can access as viewer or
  above — arbitrary names such as `tables`, `vault` or `system` are refused.

The shell defaults to `/bin/bash` and the starting directory is the newest
conversation folder of that workspace unless a directory is given.

## HTTP and WebSocket surface

| Method | Path | Purpose |
|---|---|---|
| POST | `/api/terminal/create` | create a session; answers the session id and a capability token |
| GET | `/api/terminal/status` | caller runtime/VM status (cookie or Bearer) |
| GET | `/api/terminal/list` | live sessions + persisted saved-session summaries of the caller |
| POST | `/api/terminal/kill` | close a session |
| GET | `/api/terminal/history` | persisted command audit entries and saved sessions |
| GET | `/api/terminal/audit?limit=&session_id=` | persisted `terminal_audit` rows of the caller |
| GET | `/api/terminal/audit/:id` | read one audit entry with its output excerpt |
| GET (upgrade) | `/api/terminal/ws?id=&capability=` | the interactive stream |

`/api/terminal/**` is catalogued for GET and POST with an empty role list in
`botsecurity-auth/src/rbac_middleware/routes_user/app_routes.rs:78-79` — any
authenticated caller — while the per-container authorization above decides what
the session may attach to. `/api/terminal/ws` is also a registered capability
route, so the upgrade may carry its token in the query string.

## Not implemented

| Claim that appears elsewhere | Reality |
|---|---|
| Split panes, rename tab, copy/paste-as-block actions | the shell has tabs, VM picker, Clear and Find only |
| A REST endpoint per terminal operation (`/sessions`, `/exec`, `/output`, …) | the route set above; interactive sessions use the WebSocket, not per-operation REST |
| Chat commands become terminal sessions | the assistant runs commands through its own API path, not through this window |
| Offline lookups start a VM | saved-session/audit lists read persisted rows only; they never start Incus |

## Related

- [Agent Mode & Snapshots](../../13-ai-os/agent-mode.md) — the VM the terminal attaches to
- [Editor](./editor.md) — the file/code editor for the same workspace
- [CLI Reference](../cli-reference.md) — the server-side command line
- [Vibe API](../../08-rest-api-tools/generated/api-vibe.md) — project and VM endpoints the picker calls

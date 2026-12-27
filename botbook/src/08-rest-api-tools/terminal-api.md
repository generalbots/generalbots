# Terminal API 🟡 BETA

> **Interactive VM shell sessions, runtime status, and persisted session
> history and command audit.** Mounted under `/api/terminal` by
> `botserver/src/api/terminal/routes/mod.rs`; `GET /api/terminal/audit` is
> mounted by `botserver/src/main_module/routes/computer_use_routes.rs`. The
> suite UI lives in `botui/ui/suite/terminal/`.

`/api/terminal/**` is registered in `botsecurity-auth` for GET and POST with
an empty role list — any authenticated caller — while each handler enforces
the caller's own session scope and, for project VMs, project membership.
Builds without the `terminal` feature answer every session route with `503`
`terminal_unavailable`.

---

## Authentication and CSRF

Every HTTP route uses the authenticated `gb-access-token` cookie or an
`Authorization: Bearer <token>` header. Cookie-session browser clients send
the CSRF double-submit token: the readable `csrf_token` cookie echoed as
`X-CSRF-Token` on requests. The terminal transport in
`botui/ui/suite/terminal/modules/00a_terminal_auth.js` sends
`credentials: "same-origin"`; if a state-changing request returns `403`
`csrf_validation_failed`, it refreshes via `GET /api/auth` and retries once.
Bearer callers use the same helper without a cookie.

The WebSocket upgrade at `/api/terminal/ws` is a capability route: it takes
the per-session `id` and `capability` query parameters returned by create (or
list to the owner). When the request also carries an authenticated principal,
the server enforces the exact user and tenant that created the session.

---

## Runtime availability

`GET /api/product` and `GET /api/terminal/status` report
`agent_runtime_state` and `agent_backend_unavailable` alongside
`terminal_available`. On a host without the Incus runtime the state is
`runtime_not_installed` with the operator reason; other stable states are
`unsupported`, `wsl_missing`, `distro_missing` and `ready`.

`POST /api/terminal/create` checks runtime availability before spawning a PTY
and refuses with `503` `agent_runtime_unavailable`, the `runtime_state`, and
the operator reason as `message`. The terminal UI renders that reason as an
unavailable state. It does not claim that a workspace VM only needs to be
started.

---

## Endpoints

| Method | Path | Purpose |
|---|---|---|
| POST | `/api/terminal/create` | Create a scoped PTY session inside a VM container |
| GET | `/api/terminal/list` | Caller's live sessions and persisted saved-session summaries |
| POST | `/api/terminal/kill` | Close one of the caller's sessions |
| GET | `/api/terminal/status` | Caller runtime, VM and active-session status |
| GET | `/api/terminal/history?limit=&session_id=` | Persisted audit entries and saved sessions |
| GET | `/api/terminal/audit?limit=&session_id=` | Persisted `terminal_audit` entries of the caller |
| GET | `/api/terminal/audit/:id` | Read one audit entry with its output excerpt |
| GET (upgrade) | `/api/terminal/ws?id=&capability=[&offset=]` | Interactive shell stream |

### Create session — `POST /api/terminal/create`

Body fields (`CreateTerminalRequest`):

| Field | Type | Required | Meaning |
|---|---|---|---|
| `shell` | string | No | Shell inside the VM; defaults to `/bin/bash` |
| `cwd` | string | No | Starting directory; for the caller's own agent VM defaults to the newest conversation folder, otherwise `/opt/vibe/app` |
| `container` | string | No | Project VM container to attach to; defaults to the caller's own agent VM |

A container-less session is refused because it would spawn a PTY on the
botserver host. Without an agent VM the route returns `404`
`no_workspace_vm` (or `agent_vm_unavailable` in a build without the agent VM).
A named container must be a `vm_instances` container of a project the caller
can access directly or through a group with at least the `viewer` role;
arbitrary container names are refused with `403`.

Success response (`200`):

```json
{
  "id": "<uuid>",
  "shell": "/bin/bash",
  "cwd": "/opt/vibe/app",
  "container": "calculator-prod",
  "transport": "incus",
  "created_at": "2026-12-26T23:00:00Z",
  "capability": "<64-hex-character token>",
  "ws_url": "/api/terminal/ws?id=<uuid>&capability=<token>"
}
```

`capability` is 256 bits of random data, hex encoded; it is a per-session
secret and is also returned to the owner by `GET /api/terminal/list`.
`transport` is `incus` (or `wsl-incus` on Windows) for container sessions.

Common refusal codes: `agent_runtime_unavailable` (`503`),
`no_workspace_vm` / `agent_vm_unavailable` (`404`),
`vm_not_found`, `vm_stopped`, `vm_failed`, `vm_not_running` (`409`),
`vm_unavailable`, `incus_unavailable` (`503`), `vm_busy` (`409`),
`terminal_forbidden` (`403`), and `terminal_unavailable` (`503`).

### List sessions — `GET /api/terminal/list`

Returns only the caller's own user-and-tenant scope:

```json
{
  "terminals": [
    {
      "id": "<uuid>",
      "shell": "/bin/bash",
      "cwd": "/opt/vibe/app",
      "container": "calculator-prod",
      "running": true,
      "created_at": "2026-12-26T23:00:00Z",
      "capability": "<token>"
    }
  ],
  "saved_sessions": [
    {
      "session_id": "session-1",
      "last_command": "npm test",
      "container": "calculator-prod",
      "commands": 3,
      "last_activity": "2026-12-26 22:55:00+00"
    }
  ],
  "persisted_available": true
}
```

`terminals` contains in-memory live sessions after dead rows are reaped.
`saved_sessions` groups the caller's `terminal_audit` rows by `session_id`
(newest 20). If that database lookup fails, the answer is still `200` with
the live sessions, `saved_sessions: []` and `persisted_available: false`.

### Status — `GET /api/terminal/status`

Cookie and Bearer callers reach the same handler. Response fields:

| Field | Meaning |
|---|---|
| `terminal_available` | Terminal and agent-VM features compiled in |
| `runtime_state` | `ready`, `runtime_not_installed`, `unsupported`, `wsl_missing` or `distro_missing` |
| `runtime_available` | No operator reason is set |
| `agent_backend_unavailable` | Operator reason, or `null` when available |
| `has_vm`, `vm_name` | Whether the caller's own workspace VM exists and its name |
| `status` | `unavailable`, `running` or `none` |
| `active_sessions` | Number of the caller's live sessions |

A build without the agent VM reports `runtime_state: "unsupported"` and
`terminal_available: false`.

### Kill session — `POST /api/terminal/kill`

Body: `{"id": "<session uuid>"}`. The handler kills the child PTY only when
the caller matches the session's exact user and tenant; success is
`{"ok": true}`. Unknown ids and another user's session both answer `403`
`{"error": "forbidden"}` so the route cannot probe other sessions. The exited
session broadcasts an exit outcome with code `137` and reason `terminated`,
then is removed from the registry.

### History — `GET /api/terminal/history`

Query parameters: `limit` (default `50`, clamped to `1..=200`) and optional
`session_id` (blank means all sessions). Response:

```json
{
  "entries": [
    {
      "id": "<audit uuid>",
      "session_id": "session-1",
      "container": "calculator-prod",
      "command": "npm test",
      "cwd": "/opt/vibe/app",
      "decision": "approved",
      "exit_code": 0,
      "output_excerpt": "3 passing",
      "created_at": "2026-12-26 22:55:00+00"
    }
  ],
  "sessions": [
    {
      "session_id": "session-1",
      "last_command": "npm test",
      "container": "calculator-prod",
      "commands": 3,
      "last_activity": "2026-12-26 22:55:00+00"
    }
  ]
}
```

`entries` are the caller's `terminal_audit` rows ordered newest first.
`sessions` are up to 20 saved-session summaries grouped by `session_id`. A
database failure answers `503` `terminal_history_unavailable` instead of an
empty list.

### Command audit — `GET /api/terminal/audit`

Query parameters `limit` (default `50`, clamped to `1..=200`) and optional
`session_id`. The route accepts a Bearer header or the session cookie and
returns `{"entries": [...]}` with the same field shape and caller scoping as
history. A database failure answers `503` (localized error body), not an
empty trail. Rows come from the durable `terminal_audit` ledger written for
terminal consent/execution outcomes (command, cwd, container, decision,
exit code and output excerpt); interactive PTY output is persisted separately
for WebSocket resume.

`GET /api/terminal/audit/:id` reads one entry of the caller. A malformed or
unknown UUID is `404` `terminal_audit_not_found`; a database failure is `503`.
`output_excerpt` is truncated to 2,000 characters on write and `command` to
16,000. Audit rows older than 90 days are purged by a background task whose
interval defaults to 3,600 seconds (`GB_TERMINAL_AUDIT_PURGE_SECS`, minimum
60 seconds).

---

## WebSocket — `GET /api/terminal/ws`

Upgrade URL:

```
ws://<host>/api/terminal/ws?id=<session-id>&capability=<capability>
```

Optional `offset=<bytes>` resumes persisted output chunks from that byte
offset. The session is addressed only by `id` and `capability` (plus the
optional `offset`), not by a `token` or `session_id` parameter. A missing or
wrong capability, or a principal outside the session's user/tenant scope, is
rejected with HTTP `403` before upgrade. With `offset`, persisted output
chunks from that byte offset are replayed; without `offset`, the in-memory
output ring is replayed (or the durable resume result when the ring is empty).

The stream is a raw terminal, not a JSON input protocol:

| Direction | Message | Meaning |
|---|---|---|
| Client → server | raw text / binary | Keystrokes written to the PTY |
| Client → server | `resize <cols> <rows>` | Resize the PTY (as sent by xterm.js) |
| Client → server | `ping` | Server replies with raw text `pong` |
| Server → client | `{"type":"output","data":"..."}` | PTY output chunk, also persisted for resume |
| Server → client | `{"type":"state","state":"ready","container":"..."}` | PTY attached |
| Server → client | `{"type":"state","state":"exited","exit_code":0,"ok":true,"reason":null}` | Shell exited |
| Server → client | `{"type":"state","state":"unavailable","code":"...","message":"..."}` | VM cannot attach on reconnect |

State frames carry `ok` and optional `reason` on exit.

---

## Terminal UI

The standalone terminal page and desktop partial load
`standalone-security-bootstrap.js` and `00a_terminal_auth.js`. Cookie sessions
get the CSRF retry above; authentication failures show a sign-in message.
The **History** button opens a dialog that calls
`GET /api/terminal/list` and `GET /api/terminal/audit?limit=50`, lists saved
sessions and the command-audit table (When, Command, Decision, Exit), and
loads one row's command plus `output_excerpt` through
`GET /api/terminal/audit/:id`. The dialog offers **Refresh** and **Close**,
and reports "Terminal history is temporarily unavailable." when both
requests fail.

---

## Error responses

| Status | Code / shape | Meaning |
|---|---|---|
| `401` | localized auth error | Missing or invalid session credential |
| `403` | `csrf_validation_failed` | Cookie POST lacks a valid `X-CSRF-Token` |
| `403` | `forbidden` / error string | Not the session owner, or container not authorized |
| `403` | plain text | WebSocket capability or scope rejected |
| `404` | `no_workspace_vm`, `agent_vm_unavailable` | No VM workspace to attach a shell to |
| `404` | `terminal_audit_not_found` | Audit id missing, malformed or belongs to another user |
| `409` | `vm_not_found`, `vm_stopped`, `vm_failed`, `vm_not_running`, `vm_busy` | VM lifecycle refused the attach |
| `503` | `agent_runtime_unavailable` | Agent runtime is not installed/available before PTY spawn |
| `503` | `terminal_history_unavailable` / localized DB error | History, audit-list or audit-entry database lookup failed |
| `503` | `terminal_unavailable` | Build lacks the terminal feature |

---

## See Also

- [Terminal](../12-ecosystem-reference/dev-tools/terminal.md) — the suite Terminal window and its controls
- [Input Guardrails](../09-security/input-guardrails.md) — command execution security and SafeCommand
- [System API](system-api.md) — System status and version checks

# System API 🟡 BETA

> **Version, update check, host usage and first-boot setup.**

Every route is mounted by `configure_system_routes()` in
`botserver/crates/botapi/src/system.rs`. `/api/system/*` is registered in the
route table with empty roles, so each handler repeats an admin gate
(`require_admin`): a non-admin gets `403`
`{"error":"access_denied","message":"Administrator access required","code":"RBAC_DENIED"}`.

## `GET /api/system/versions` — admin only

The answer is a flat object; there is no `success`/`versions` envelope:

| Key | Value |
|---|---|
| `botserver`, `botui` | the package versions compiled into the binaries |
| `rust` | the Rust version string compiled into the response |
| `postgresql`, `valkey`, `otterio`, `qdrant`, `vault`, `zitadel` | string fields returned by the handler |

All nine keys are strings. The endpoint returns the literals compiled into the
binary; the dependency pins this book treats as authoritative are in
`botserver/3rdparty.toml`, not in this response.

## `POST /api/system/check-updates` — admin only

Body: `{"component": "<name>"}` (required).

```json
{
  "component": "botserver",
  "current": "7.1.2",
  "latest": "7.1.2",
  "update_available": false
}
```

The handler does not contact ALM/Forgejo: `current` and `latest` are the running
package version, and `update_available` is `false`. Treat it as a shape probe,
not as an update service.

## `GET /api/system/usage` — admin only

Best-effort host usage for the desktop Resources widget:

| Field | Meaning |
|---|---|
| `cpu` | CPU percentage, 0–100 |
| `memory_percent` | used physical memory, 0–100 |
| `cores` | logical CPU count |
| `uptime_secs` | host uptime |

Unreadable `/proc` entries degrade to `0`; the route stays usable in containers,
Windows and sandboxes.

## `GET /api/setup/status` — deliberately ungated

The first-boot wizard polls this before an admin exists, so the route has no
admin gate. It answers exactly:

```json
{ "setup_complete": true }
```

For an unauthenticated or unknown caller it always answers `true`, so probing
cannot fingerprint a fresh install (#2767). Only an authenticated wizard can
observe `false`.

## `POST /api/setup/configure` — admin only

Body:

```json
{
  "step": 1,
  "data": {
    "llm_provider": "openai",
    "user_profile": "administrator",
    "bot_name": "assistant",
    "bot_purpose": "support",
    "bot_template": "core/default",
    "training_files": []
  }
}
```

`step` and `data` are required; every field inside `data` is optional. The
answer is `{"success": bool, "setup_complete": bool, "error": string|null}`.

## Errors

| Status | Meaning |
|---|---|
| `400` | malformed JSON or a missing required field |
| `401` | missing or invalid bearer token |
| `403` | authenticated but not Admin/SuperAdmin (`RBAC_DENIED`) |
| `500` | internal error |

## See Also

- [Git API](git-api.md) — version control and deployment
- [Monitoring API](monitoring-api.md) — system health and metrics
- [User Security API](user-security.md) — sign-in, sessions, roles and tokens

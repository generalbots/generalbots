# Tasks API 🟡 BETA

The tasks family holds the routes mounted for task creation, status and progress.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-tasks reference](./generated/api-tasks.md); the generated page is the full table.

| Method | Path |
|---|---|
| DELETE | `/api/tasks/:param` |
| GET | `/api/tasks/:param` |
| POST | `/api/tasks/:param` |
| PUT | `/api/tasks/:param` |
| DELETE | `/api/tasks/:param/assign` |
| GET | `/api/tasks/:param/assign` |
| POST | `/api/tasks/:param/assign` |
| PUT | `/api/tasks/:param/assign` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
DELETE /api/tasks/:param HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Tasks | `DELETE /api/tasks/:param` | `botserver/crates/botproject/src/lib.rs` |
| Tasks | `GET /api/tasks/:param` | `botserver/crates/botproject/src/lib.rs` |
| Tasks | `POST /api/tasks/:param` | `botserver/crates/botproject/src/lib.rs` |
| Tasks | `PUT /api/tasks/:param` | `botserver/crates/botproject/src/lib.rs` |
| Assign tasks | `DELETE /api/tasks/:param/assign` | `botserver/crates/botproject/src/lib.rs` |
| Assign tasks | `GET /api/tasks/:param/assign` | `botserver/crates/botproject/src/lib.rs` |
| Assign tasks | `POST /api/tasks/:param/assign` | `botserver/crates/botproject/src/lib.rs` |
| Assign tasks | `PUT /api/tasks/:param/assign` | `botserver/crates/botproject/src/lib.rs` |

## Limits

- The [Generated api-tasks reference](./generated/api-tasks.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-tasks reference](./generated/api-tasks.md) - Full verified route table.
- [Notifications API](./notifications-api.md)
- [Analytics API](./analytics-api.md)
- [User API](./user-security.md)

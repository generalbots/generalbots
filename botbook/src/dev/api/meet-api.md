# Meet API 🟡 BETA

The meet family holds the routes mounted for rooms, recording and transcription.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-meet reference](./generated/api-meet.md); the generated page is the full table.

| Method | Path |
|---|---|
| POST | `/api/meet/join` |
| GET | `/api/meet/minutes/:param` |
| PUT | `/api/meet/minutes/:param` |
| GET | `/api/meet/minutes/:param/export/pdf` |
| POST | `/api/meet/minutes/:param/finalize` |
| POST | `/api/meet/minutes/:param/sign` |
| GET | `/api/meet/minutes/:param/signatures` |
| GET | `/api/meet/minutes/bot/:param` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
POST /api/meet/join HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Join meet | `POST /api/meet/join` | `botserver/crates/botmeet/src/configure.rs` |
| Meet minutes | `GET /api/meet/minutes/:param` | `botserver/crates/botmeet/src/minutes/handlers/handlers_minutes.rs` |
| Meet minutes | `PUT /api/meet/minutes/:param` | `botserver/crates/botmeet/src/minutes/handlers/handlers_minutes.rs` |
| Export pdf | `GET /api/meet/minutes/:param/export/pdf` | `botserver/crates/botmeet/src/minutes/handlers/handlers_minutes.rs` |
| Minutes finalize | `POST /api/meet/minutes/:param/finalize` | `botserver/crates/botmeet/src/minutes/handlers/handlers_minutes.rs` |
| Minutes sign | `POST /api/meet/minutes/:param/sign` | `botserver/crates/botmeet/src/minutes/handlers/handlers_minutes.rs` |
| Minutes signatures | `GET /api/meet/minutes/:param/signatures` | `botserver/crates/botmeet/src/minutes/handlers/handlers_minutes.rs` |
| Minutes bot | `GET /api/meet/minutes/bot/:param` | `botserver/crates/botmeet/src/minutes/handlers/handlers_minutes.rs` |

## Limits

- The [Generated api-meet reference](./generated/api-meet.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-meet reference](./generated/api-meet.md) - Full verified route table.
- [Conversations API](./conversations-api.md)
- [Attendance API](./attendance-api.md)
- [Users API](./users-api.md)
- [WebSocket Format](./mcp-format.md)

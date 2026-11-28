# Attendance API 🟡 BETA

The attendance family holds the routes mounted for the attendant queue and session workflow.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-attendance reference](./generated/api-attendance.md); the generated page is the full table.

| Method | Path |
|---|---|
| POST | `/api/attendance/assign` |
| POST | `/api/attendance/assign-by-skill` |
| GET | `/api/attendance/attendants` |
| GET | `/api/attendance/insights/:param` |
| GET | `/api/attendance/kanban` |
| GET | `/api/attendance/llm-assist/config/:param` |
| POST | `/api/attendance/llm-assist/polish` |
| POST | `/api/attendance/llm-assist/replies` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
POST /api/attendance/assign HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Assign attendance | `POST /api/attendance/assign` | `botserver/crates/botattendance/src/routes.rs` |
| Attendance assign by skill | `POST /api/attendance/assign-by-skill` | `botserver/crates/botattendance/src/routes.rs` |
| Attendance attendants | `GET /api/attendance/attendants` | `botserver/crates/botattendance/src/routes.rs` |
| Attendance insights | `GET /api/attendance/insights/:param` | `botserver/crates/botattendance/src/routes.rs` |
| Attendance kanban | `GET /api/attendance/kanban` | `botserver/crates/botattendance/src/routes.rs` |
| Llm assist config | `GET /api/attendance/llm-assist/config/:param` | `botserver/crates/botattendance/src/routes.rs` |
| Llm assist polish | `POST /api/attendance/llm-assist/polish` | `botserver/crates/botattendance/src/routes.rs` |
| Llm assist replies | `POST /api/attendance/llm-assist/replies` | `botserver/crates/botattendance/src/routes.rs` |

## Limits

- The [Generated api-attendance reference](./generated/api-attendance.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-attendance reference](./generated/api-attendance.md) - Full verified route table.
- [Attendant API](./attendant-api.md)
- [Conversations API](./conversations-api.md)
- [Meet API](./meet-api.md)
- [Analytics API](./analytics-api.md)

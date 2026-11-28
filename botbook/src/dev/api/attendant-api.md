# Attendant Console API 🟡 BETA

The attendant family holds the routes mounted for the attendant console.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-attendant reference](./generated/api-attendant.md); the generated page is the full table.

| Method | Path |
|---|---|
| GET | `/api/attendant/agents` |
| PUT | `/api/attendant/agents/:param/status` |
| GET | `/api/attendant/canned` |
| GET | `/api/attendant/queues` |
| GET | `/api/attendant/queues/:param` |
| POST | `/api/attendant/queues/:param/agents` |
| DELETE | `/api/attendant/queues/:param/agents/:param` |
| GET | `/api/attendant/sessions` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
GET /api/attendant/agents HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Attendant agents | `GET /api/attendant/agents` | `botserver/crates/botattendant/src/routes.rs` |
| Agents status | `PUT /api/attendant/agents/:param/status` | `botserver/crates/botattendant/src/routes.rs` |
| Attendant canned | `GET /api/attendant/canned` | `botserver/crates/botattendant/src/routes.rs` |
| Attendant queues | `GET /api/attendant/queues` | `botserver/crates/botattendant/src/routes.rs` |
| Attendant queues | `GET /api/attendant/queues/:param` | `botserver/crates/botattendant/src/routes.rs` |
| Queues agents | `POST /api/attendant/queues/:param/agents` | `botserver/crates/botattendant/src/routes.rs` |
| Queues agents | `DELETE /api/attendant/queues/:param/agents/:param` | `botserver/crates/botattendant/src/routes.rs` |
| Attendant sessions | `GET /api/attendant/sessions` | `botserver/crates/botattendant/src/routes.rs` |

## Limits

- The [Generated api-attendant reference](./generated/api-attendant.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-attendant reference](./generated/api-attendant.md) - Full verified route table.
- [Attendance API](./attendance-api.md)
- [Conversations API](./conversations-api.md)
- [Analytics API](./analytics-api.md)
- [Users API](./users-api.md)

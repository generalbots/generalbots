# Tickets API 🟡 BETA

The tickets family holds the routes mounted for ticket queues and messages.

![Developer guide map](../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-tickets reference](./generated/api-tickets.md); the generated page is the full table.

| Method | Path |
|---|---|
| DELETE | `/api/tickets` |
| GET | `/api/tickets` |
| POST | `/api/tickets` |
| PUT | `/api/tickets` |
| DELETE | `/api/tickets/:param` |
| GET | `/api/tickets/:param` |
| PUT | `/api/tickets/:param` |
| GET | `/api/tickets/:param/activities` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
DELETE /api/tickets HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Tickets | `DELETE /api/tickets` | `botserver/crates/bottickets/src/list_categories.rs` |
| Tickets | `GET /api/tickets` | `botserver/crates/bottickets/src/list_categories.rs` |
| Tickets | `POST /api/tickets` | `botserver/crates/bottickets/src/list_categories.rs` |
| Tickets | `PUT /api/tickets` | `botserver/crates/bottickets/src/list_categories.rs` |
| Tickets | `DELETE /api/tickets/:param` | `botserver/crates/bottickets/src/list_categories.rs` |
| Tickets | `GET /api/tickets/:param` | `botserver/crates/bottickets/src/list_categories.rs` |
| Tickets | `PUT /api/tickets/:param` | `botserver/crates/bottickets/src/list_categories.rs` |
| Tickets activities | `GET /api/tickets/:param/activities` | `botserver/crates/bottickets/src/list_categories.rs` |

## Limits

- The [Generated api-tickets reference](./generated/api-tickets.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-tickets reference](./generated/api-tickets.md) - Full verified route table.
- [Tasks API](../08-rest-api-tools/tasks-api.md)
- [Notifications API](../08-rest-api-tools/notifications-api.md)
- [Analytics API](../08-rest-api-tools/analytics-api.md)

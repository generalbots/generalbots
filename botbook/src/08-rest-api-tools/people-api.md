# People API 🟡 BETA

The people family holds the routes mounted for contacts and people records.

![Developer guide map](../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-people reference](./generated/api-people.md); the generated page is the full table.

| Method | Path |
|---|---|
| DELETE | `/api/people` |
| GET | `/api/people` |
| POST | `/api/people` |
| PUT | `/api/people` |
| DELETE | `/api/people/:param` |
| GET | `/api/people/:param` |
| POST | `/api/people/:param` |
| PUT | `/api/people/:param` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
DELETE /api/people HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| People | `DELETE /api/people` | `botserver/crates/botpeople/src/list_time_off.rs` |
| People | `GET /api/people` | `botserver/crates/botpeople/src/list_time_off.rs` |
| People | `POST /api/people` | `botserver/crates/botpeople/src/list_time_off.rs` |
| People | `PUT /api/people` | `botserver/crates/botpeople/src/list_time_off.rs` |
| People | `DELETE /api/people/:param` | `botserver/crates/botpeople/src/list_time_off.rs` |
| People | `GET /api/people/:param` | `botserver/crates/botpeople/src/list_time_off.rs` |
| People | `POST /api/people/:param` | `botserver/crates/botpeople/src/list_time_off.rs` |
| People | `PUT /api/people/:param` | `botserver/crates/botpeople/src/list_time_off.rs` |

## Limits

- The [Generated api-people reference](./generated/api-people.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-people reference](./generated/api-people.md) - Full verified route table.
- [Users API](../08-rest-api-tools/users-api.md)
- [Groups API](../08-rest-api-tools/groups-api.md)
- [Calendar API](../08-rest-api-tools/calendar-api.md)
- [Tasks API](../08-rest-api-tools/tasks-api.md)

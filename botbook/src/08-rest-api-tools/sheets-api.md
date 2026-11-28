# Sheets API 🟡 BETA

The sheet family holds the routes mounted for spreadsheets, cells and ranges.

![Developer guide map](../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-sheet reference](./generated/api-sheet.md); the generated page is the full table.

| Method | Path |
|---|---|
| GET | `/api/sheet/:param` |
| POST | `/api/sheet/:param` |
| GET | `/api/sheet/:param/collaborators` |
| POST | `/api/sheet/:param/collaborators` |
| GET | `/api/sheet/:param/ops` |
| POST | `/api/sheet/:param/ops` |
| GET | `/api/sheet/:param/presence` |
| GET | `/api/sheet/:param/selections` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
GET /api/sheet/:param HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Sheet | `GET /api/sheet/:param` | `botserver/crates/botsheet/src/routes.rs` |
| Sheet | `POST /api/sheet/:param` | `botserver/crates/botsheet/src/routes.rs` |
| Sheet collaborators | `GET /api/sheet/:param/collaborators` | `botserver/crates/botsheet/src/routes.rs` |
| Sheet collaborators | `POST /api/sheet/:param/collaborators` | `botserver/crates/botsheet/src/routes.rs` |
| Sheet ops | `GET /api/sheet/:param/ops` | `botserver/crates/botsheet/src/routes.rs` |
| Sheet ops | `POST /api/sheet/:param/ops` | `botserver/crates/botsheet/src/routes.rs` |
| Sheet presence | `GET /api/sheet/:param/presence` | `botserver/crates/botsheet/src/routes.rs` |
| Sheet selections | `GET /api/sheet/:param/selections` | `botserver/crates/botsheet/src/routes.rs` |

## Limits

- The [Generated api-sheet reference](./generated/api-sheet.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-sheet reference](./generated/api-sheet.md) - Full verified route table.
- [Sheet Parity Plan](../07-user-interface/apps/sheet-parity-plan.md)
- [Sheet - Spreadsheets](../07-user-interface/apps/sheet.md)
- [Files API](files-api.md)
- [CRM API](crm-api.md)
- [Tasks API](tasks-api.md)
- [Storage API](storage-api.md)

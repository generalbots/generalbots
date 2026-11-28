# Terminal API 🟡 BETA

The terminal family holds the routes mounted for terminal sessions.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-terminal reference](./generated/api-terminal.md); the generated page is the full table.

| Method | Path |
|---|---|
| GET | `/api/terminal/audit` |
| GET | `/api/terminal/create` |
| POST | `/api/terminal/create` |
| GET | `/api/terminal/exec` |
| POST | `/api/terminal/exec` |
| GET | `/api/terminal/kill` |
| POST | `/api/terminal/kill` |
| GET | `/api/terminal/list` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
GET /api/terminal/audit HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Terminal audit | `GET /api/terminal/audit` | `botserver/src/main_module/routes/computer_use_routes.rs` |
| Create terminal | `GET /api/terminal/create` | `botserver/src/api/terminal/routes/mod.rs` |
| Create terminal | `POST /api/terminal/create` | `botserver/src/api/terminal/routes/mod.rs` |
| Terminal exec | `GET /api/terminal/exec` | `botserver/src/main_module/routes/computer_use_routes.rs` |
| Terminal exec | `POST /api/terminal/exec` | `botserver/src/main_module/routes/computer_use_routes.rs` |
| Terminal kill | `GET /api/terminal/kill` | `botserver/src/api/terminal/routes/mod.rs` |
| Terminal kill | `POST /api/terminal/kill` | `botserver/src/api/terminal/routes/mod.rs` |
| List terminal | `GET /api/terminal/list` | `botserver/src/api/terminal/routes/mod.rs` |

## Limits

- The [Generated api-terminal reference](./generated/api-terminal.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-terminal reference](./generated/api-terminal.md) - Full verified route table.
- [Security API](./security-api.md)
- [System API](./system-api.md)

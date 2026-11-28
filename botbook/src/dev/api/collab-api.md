# Collaboration API (comments, reactions, presence)

The collab family holds the routes mounted for threaded comments, reactions and links.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-collab reference](./generated/api-collab.md); the generated page is the full table.

| Method | Path |
|---|---|
| DELETE | `/api/collab/comments` |
| GET | `/api/collab/comments` |
| POST | `/api/collab/comments` |
| DELETE | `/api/collab/comments/:param` |
| GET | `/api/collab/comments/:param` |
| POST | `/api/collab/comments/:param` |
| DELETE | `/api/collab/comments/:param/reactions` |
| GET | `/api/collab/comments/:param/reactions` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
DELETE /api/collab/comments HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Collab comments | `DELETE /api/collab/comments` | `botserver/src/main_module/routes/collab_routes/mod.rs` |
| Collab comments | `GET /api/collab/comments` | `botserver/src/main_module/routes/collab_routes/mod.rs` |
| Collab comments | `POST /api/collab/comments` | `botserver/src/main_module/routes/collab_routes/mod.rs` |
| Collab comments | `DELETE /api/collab/comments/:param` | `botserver/src/main_module/routes/collab_routes/mod.rs` |
| Collab comments | `GET /api/collab/comments/:param` | `botserver/src/main_module/routes/collab_routes/mod.rs` |
| Collab comments | `POST /api/collab/comments/:param` | `botserver/src/main_module/routes/collab_routes/mod.rs` |
| Comments reactions | `DELETE /api/collab/comments/:param/reactions` | `botserver/src/main_module/routes/collab_routes/mod.rs` |
| Comments reactions | `GET /api/collab/comments/:param/reactions` | `botserver/src/main_module/routes/collab_routes/mod.rs` |

## Limits

- The [Generated api-collab reference](./generated/api-collab.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-collab reference](./generated/api-collab.md) - Full verified route table.
- [Chapter overview](./README.md)

# Slides API 🟡 BETA

The slides family holds the routes mounted for presentations and media.

![Developer guide map](../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-slides reference](./generated/api-slides.md); the generated page is the full table.

| Method | Path |
|---|---|
| GET | `/api/slides/:param` |
| POST | `/api/slides/:param` |
| GET | `/api/slides/:param/collaborators` |
| POST | `/api/slides/:param/collaborators` |
| GET | `/api/slides/:param/presence` |
| GET | `/api/slides/:param/presenter-control` |
| GET | `/api/slides/:param/questions` |
| GET | `/api/slides/:param/selections` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
GET /api/slides/:param HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Slides | `GET /api/slides/:param` | `botserver/crates/botslides/src/routes.rs` |
| Slides | `POST /api/slides/:param` | `botserver/crates/botslides/src/routes.rs` |
| Slides collaborators | `GET /api/slides/:param/collaborators` | `botserver/crates/botslides/src/routes.rs` |
| Slides collaborators | `POST /api/slides/:param/collaborators` | `botserver/crates/botslides/src/routes.rs` |
| Slides presence | `GET /api/slides/:param/presence` | `botserver/crates/botslides/src/routes.rs` |
| Slides presenter control | `GET /api/slides/:param/presenter-control` | `botserver/crates/botslides/src/routes.rs` |
| Slides questions | `GET /api/slides/:param/questions` | `botserver/crates/botslides/src/routes.rs` |
| Slides selections | `GET /api/slides/:param/selections` | `botserver/crates/botslides/src/routes.rs` |

## Limits

- The [Generated api-slides reference](./generated/api-slides.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-slides reference](./generated/api-slides.md) - Full verified route table.
- [Docs API](docs-api.md)
- [Paper API](paper-api.md)
- [Research API](research-api.md)

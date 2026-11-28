# Video API 🟡 BETA

The video family holds the routes mounted for video, audio and transcription.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-video reference](./generated/api-video.md); the generated page is the full table.

| Method | Path |
|---|---|
| GET | `/api/video/alerts` |
| GET | `/api/video/analytics` |
| POST | `/api/video/analytics/view` |
| DELETE | `/api/video/audio/:param` |
| GET | `/api/video/cameras` |
| PUT | `/api/video/clips/:param` |
| POST | `/api/video/clips/:param/split` |
| POST | `/api/video/clips/:param/transition/:param` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
GET /api/video/alerts HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Video alerts | `GET /api/video/alerts` | `botserver/crates/botvideo/src/routes.rs` |
| Video analytics | `GET /api/video/analytics` | `botserver/crates/botvideo/src/routes.rs` |
| Analytics view | `POST /api/video/analytics/view` | `botserver/crates/botvideo/src/routes.rs` |
| Video audio | `DELETE /api/video/audio/:param` | `botserver/crates/botvideo/src/routes.rs` |
| Video cameras | `GET /api/video/cameras` | `botserver/crates/botvideo/src/routes.rs` |
| Video clips | `PUT /api/video/clips/:param` | `botserver/crates/botvideo/src/routes.rs` |
| Clips split | `POST /api/video/clips/:param/split` | `botserver/crates/botvideo/src/routes.rs` |
| Clips transition | `POST /api/video/clips/:param/transition/:param` | `botserver/crates/botvideo/src/routes.rs` |

## Limits

- The [Generated api-video reference](./generated/api-video.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-video reference](./generated/api-video.md) - Full verified route table.
- [Slides API](./slides-api.md)
- [Docs API](./docs-api.md)
- [Research API](./research-api.md)

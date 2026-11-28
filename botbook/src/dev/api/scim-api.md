# SCIM API 🟡 BETA

The SCIM family holds the routes mounted for identity provisioning.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-scim reference](./generated/api-scim.md); the generated page is the full table.

| Method | Path |
|---|---|
| DELETE | `/scim/v2/Groups` |
| GET | `/scim/v2/Groups` |
| POST | `/scim/v2/Groups` |
| PUT | `/scim/v2/Groups` |
| DELETE | `/scim/v2/Groups/:param` |
| GET | `/scim/v2/Groups/:param` |
| POST | `/scim/v2/Groups/:param` |
| PUT | `/scim/v2/Groups/:param` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
DELETE /scim/v2/Groups HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| V2 groups | `DELETE /scim/v2/Groups` | `botserver/crates/botcoredirectory/src/scim/server/configure_scim_routes.rs` |
| V2 groups | `GET /scim/v2/Groups` | `botserver/crates/botcoredirectory/src/scim/server/configure_scim_routes.rs` |
| V2 groups | `POST /scim/v2/Groups` | `botserver/crates/botcoredirectory/src/scim/server/configure_scim_routes.rs` |
| V2 groups | `PUT /scim/v2/Groups` | `botserver/crates/botcoredirectory/src/scim/server/configure_scim_routes.rs` |
| V2 groups | `DELETE /scim/v2/Groups/:param` | `botserver/crates/botcoredirectory/src/scim/server/configure_scim_routes.rs` |
| V2 groups | `GET /scim/v2/Groups/:param` | `botserver/crates/botcoredirectory/src/scim/server/configure_scim_routes.rs` |
| V2 groups | `POST /scim/v2/Groups/:param` | `botserver/crates/botcoredirectory/src/scim/server/configure_scim_routes.rs` |
| V2 groups | `PUT /scim/v2/Groups/:param` | `botserver/crates/botcoredirectory/src/scim/server/configure_scim_routes.rs` |

## Limits

- The [Generated api-scim reference](./generated/api-scim.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-scim reference](./generated/api-scim.md) - Full verified route table.
- [Organizations API](./organizations-api.md)
- [Groups API](./groups-api.md)
- [User Security](./user-security.md)

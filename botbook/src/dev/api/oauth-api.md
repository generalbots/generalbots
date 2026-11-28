# OAuth API 🟡 BETA

The auth family holds the routes mounted for authentication and single sign-on hops.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-auth reference](./generated/api-auth.md); the generated page is the full table.

| Method | Path |
|---|---|
| POST | `/api/auth/cloud-sso` |
| GET | `/api/auth/suite-sso` |
| POST | `/api/auth/unified-login` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
POST /api/auth/cloud-sso HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Auth cloud sso | `POST /api/auth/cloud-sso` | `botserver/src/main_module/routes/api_setup.rs` |
| Auth suite sso | `GET /api/auth/suite-sso` | `botserver/src/main_module/routes/api_setup.rs` |
| Auth unified login | `POST /api/auth/unified-login` | `botserver/src/main_module/routes/api_setup.rs` |

## Limits

- The [Generated api-auth reference](./generated/api-auth.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-auth reference](./generated/api-auth.md) - Full verified route table.
- [Security API](./security-api.md)
- [User Security](./user-security.md)
- [Groups API](./groups-api.md)

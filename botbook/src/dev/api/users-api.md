# Users API 🟡 BETA

The users family holds the routes mounted for user accounts and activity.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-users reference](./generated/api-users.md); the generated page is the full table.

| Method | Path |
|---|---|
| POST | `/api/users/create` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
POST /api/users/create HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Create users | `POST /api/users/create` | `botserver/crates/botsettings/src/settings_api/saas_jwt_secret.rs` |

## Limits

- The [Generated api-users reference](./generated/api-users.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-users reference](./generated/api-users.md) - Full verified route table.
- [User Authentication](../../admin/security/user-auth.md)
- [Permissions Matrix](../../admin/security/permissions-matrix.md)
- [Groups API](./groups-api.md)
- [SET USER Keyword](../basic/keyword-set-user.md)

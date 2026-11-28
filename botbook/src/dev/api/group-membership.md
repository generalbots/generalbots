# Group Membership API 🟡 BETA

The groups family holds the routes mounted for groups and group membership.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-groups reference](./generated/api-groups.md); the generated page is the full table.

| Method | Path |
|---|---|
| POST | `/api/groups/create` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
POST /api/groups/create HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Create groups | `POST /api/groups/create` | `botserver/crates/botsettings/src/settings_api/saas_jwt_secret.rs` |

## Limits

- The [Generated api-groups reference](./generated/api-groups.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-groups reference](./generated/api-groups.md) - Full verified route table.
- [User Security API](./user-security.md)
- [Notifications API](./notifications-api.md)
- [Tasks API](./tasks-api.md)

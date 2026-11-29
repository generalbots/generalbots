# Admin API 🟡 BETA

The admin family holds the routes mounted under the admin API prefix and registered in source.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-admin reference](./generated/api-admin.md); the generated page is the full table.

| Method | Path |
|---|---|
| GET | `/api/admin/activity/recent` |
| GET | `/api/admin/audit` |
| PUT | `/api/admin/billing/alerts` |
| PUT | `/api/admin/billing/quotas` |
| GET | `/api/admin/bots` |
| GET | `/api/admin/config` |
| POST | `/api/admin/config` |
| GET | `/api/admin/dashboard/activity` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
GET /api/admin/activity/recent HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Recent activity | `GET /api/admin/activity/recent` | `botserver/crates/botsettings/src/admin_dashboard/mod.rs` |
| Admin audit | `GET /api/admin/audit` | `botserver/crates/botsettings/src/admin_dashboard/mod.rs` |
| Billing alerts | `PUT /api/admin/billing/alerts` | `botserver/crates/botbilling/src/billing_ui/html_escape.rs` |
| Billing quotas | `PUT /api/admin/billing/quotas` | `botserver/crates/botbilling/src/billing_ui/html_escape.rs` |
| Admin bots | `GET /api/admin/bots` | `botserver/crates/botsettings/src/admin_dashboard/mod.rs` |
| Admin config | `GET /api/admin/config` | `botserver/crates/botcore/src/shared/admin.rs` |
| Admin config | `POST /api/admin/config` | `botserver/crates/botcore/src/shared/admin.rs` |
| Dashboard activity | `GET /api/admin/dashboard/activity` | `botserver/crates/botsettings/src/admin_dashboard/mod.rs` |

## Limits

- The [Generated api-admin reference](./generated/api-admin.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- `/api/admin/**` is admin-only under the RBAC route permissions in `botsecurity-auth/src/rbac_middleware/routes_admin.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.
- This is the canonical page: the former "Admin API (Full)" page was merged here and its URLs redirect to this one.

## Related

- [Generated api-admin reference](./generated/api-admin.md) - Full verified route table.
- [User Security](./user-security.md)
- [Compliance API](./compliance-api.md)
- [Monitoring API](./monitoring-api.md)
- [Billing API](./billing-api.md)
- [API Endpoints](../../admin/security/api-endpoints.md) — operator-facing endpoint policy (Admin guide).
- [Bot Authentication](../../admin/security/bot-auth.md) — how requests are identified (Admin guide).
- [Settings and integrations](../../desktop/07-settings-and-integrations.md) — the user-facing surface (Standard guide).
- [REST API & Tools](./README.md) — chapter overview.

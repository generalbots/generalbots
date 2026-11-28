# DNS API 🟡 BETA

The DNS family holds the routes mounted for domain and certificate lookups.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-dns reference](./generated/api-dns.md); the generated page is the full table.

| Method | Path |
|---|---|
| GET | `/api/dns/:param/edit` |
| PUT | `/api/dns/:param/edit` |
| GET | `/api/dns/list` |
| POST | `/api/dns/list` |
| PUT | `/api/dns/list` |
| GET | `/api/dns/register` |
| POST | `/api/dns/register` |
| PUT | `/api/dns/register` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
GET /api/dns/:param/edit HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Dns edit | `GET /api/dns/:param/edit` | `botserver/src/main_module/routes/misc_handlers/handle_dns_remove.rs` |
| Dns edit | `PUT /api/dns/:param/edit` | `botserver/src/main_module/routes/misc_handlers/handle_dns_remove.rs` |
| List dns | `GET /api/dns/list` | `botserver/src/main_module/routes/misc_handlers/handle_dns_remove.rs` |
| List dns | `POST /api/dns/list` | `botserver/src/main_module/routes/misc_handlers/handle_dns_remove.rs` |
| List dns | `PUT /api/dns/list` | `botserver/src/main_module/routes/misc_handlers/handle_dns_remove.rs` |
| Dns register | `GET /api/dns/register` | `botserver/src/main_module/routes/misc_handlers/handle_dns_remove.rs` |
| Dns register | `POST /api/dns/register` | `botserver/src/main_module/routes/misc_handlers/handle_dns_remove.rs` |
| Dns register | `PUT /api/dns/register` | `botserver/src/main_module/routes/misc_handlers/handle_dns_remove.rs` |

## Limits

- The [Generated api-dns reference](./generated/api-dns.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-dns reference](./generated/api-dns.md) - Full verified route table.
- [Admin API](./admin-api.md)
- [Monitoring API](./monitoring-api.md)
- [Storage API](./storage-api.md)

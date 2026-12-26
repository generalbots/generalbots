# DNS API 🟡 BETA

> **CRUD for the `dns_records` table, scoped to the zones the caller controls.**

---

## Base URL

```
/api/dns
```

## Authentication

Every endpoint requires an authenticated principal: the bearer session token
installed by the auth middleware, or the admin/service principals used by the
suite. The route prefix `/api/dns/**` is allowed for any authenticated user
(`botsecurity-auth/src/rbac_middleware/routes_user/ui.rs`); each individual
record is then filtered by the zone that owns its hostname.

---

## Overview

`dns_records` (migration `6.5.35-dns-records`) stores the records an operator
manages through the suite:

| Column | Meaning |
|--------|---------|
| `id` | Record identifier (UUID) |
| `hostname` | Fully qualified name, stored lower-case |
| `record_type` | `A`, `AAAA`, `CNAME`, `MX`, `NS`, `PTR` or `TXT` |
| `target` | Address for `A`/`AAAA`, name for host-style types, text for `TXT` |
| `ttl` | Seconds, `1`–`604800` (default `300`) |
| `status` | `active` for records created through the API |

The table has no tenant column. Ownership is expressed by the zone a hostname
lives in: the handlers resolve the caller's zones from `bot_domains` rows whose
organization, branch or bot the caller is entitled to, and from then on admit
only hostnames that are the zone apex or a sub-domain of it
(`misc_handlers/dns_scope.rs`). Admin and service principals are unrestricted.

**Responses are HTML fragments, not JSON.** These routes exist for the suite's
HTMX views; they are not part of the public JSON API. The response codes are
still meaningful to a script.

The zone that CoreDNS actually serves is rendered from `InfraDefaults`
(see [Generated DNS configuration](../02-architecture-packages/containers.md#generated-dns-configuration)).
Rows in `dns_records` are the management surface for records an operator enters;
they are not read by the zone generator.

---

## Endpoints

| Method | Path | Returns |
|--------|------|---------|
| GET | `/api/dns/list` | Table rows (HTML) for every record the caller may see, at most 200 |
| GET | `/api/dns/search?q=` | The same rows filtered by `hostname LIKE %q%` (case-insensitive) |
| GET | `/api/dns/:id/edit` | Edit form fragment (HTML); `404` for an unknown or foreign id |
| POST | `/api/dns/register` | Success or error fragment (HTML) |
| POST | `/api/dns/remove` | Success or error fragment (HTML) |

### List

**`GET /api/dns/list`**

Renders the `<tr>` rows of the records table. The scope comes only from the
signed branch claim and the authenticated principal, never from query
parameters; foreign rows are filtered out before the 200-row page limit is
applied. An empty result renders a single "No DNS records yet" cell.

### Search

**`GET /api/dns/search?q=`**

Same output as `/list`, restricted to hostnames containing `q`. An empty `q`
returns the unfiltered list.

### Edit form

**`GET /api/dns/:id/edit`**

Returns the edit form for one record. A record outside the caller's zones and a
record that does not exist are indistinguishable: both return `404`. All values
are escaped before they are placed in the form.

### Register

**`POST /api/dns/register`**

Form fields (all optional at the type level; validation supplies the defaults):

| Field | Required | Description |
|-------|----------|-------------|
| `hostname` | Yes | Fully qualified name, e.g. `www.example.com` |
| `record_type` | No | One of `A`, `AAAA`, `CNAME`, `MX`, `NS`, `PTR`, `TXT` (default `A`) |
| `target` | Yes | Address or name appropriate to the type |
| `ttl` | No | Seconds, `1`–`604800` (default `300`) |

The record is inserted with `status = 'active'`. A duplicate conflicting row is
ignored (`ON CONFLICT DO NOTHING`). The request is rejected with `403` when the
caller does not control a zone covering `hostname`.

### Remove

**`POST /api/dns/remove`**

| Field | Required | Description |
|-------|----------|-------------|
| `id` | Yes | UUID of the record |

The record's hostname is resolved first and checked against the caller's zones;
a foreign record is rejected with `403`. An unknown id renders a "Record not
found" fragment.

---

## Validation Rules

Every form field passes `validate_dns_record` before it can reach SQL
(`misc_handlers/dns_validation.rs`).

| Field | Rule |
|-------|------|
| Hostname | 1–253 characters, at least two labels, each 1–63 characters, RFC 1123 characters only (alphanumeric and interior hyphens), no wildcard, no trailing dot, stored lower-case |
| Record type | Allow-list `A`, `AAAA`, `CNAME`, `MX`, `NS`, `PTR`, `TXT`; anything else is refused |
| `A` target | Public IPv4; loopback, private, link-local, CGNAT and reserved ranges are refused |
| `AAAA` target | Public IPv6; loopback, unspecified, multicast, unique-local, link-local and IPv4-mapped addresses are refused |
| `CNAME`/`MX`/`NS`/`PTR` target | A DNS name with the same rules as the hostname |
| `TXT` target | At most 255 characters, no control characters |
| TTL | Integer `1`–`604800`; absent or empty means `300` |

---

## Response Codes

| Code | Meaning |
|------|---------|
| 200 | Fragment rendered (success or a validation error inside `.dns-error`) |
| 400 | A form field failed validation |
| 403 | The caller does not control the zone that would own the record |
| 404 | The requested record does not exist or is outside the caller's zones |
| 500 | Database or zone-lookup failure |

---

## See Also

- [Generated routes reference](./generated/api-dns.md) — the mounted paths and their source files
- [Hosting, DNS and MDA integration](../10-configuration-deployment/domains-and-subdomains.md) — registrar APIs and the email records a tenant needs
- [Generated DNS configuration](../02-architecture-packages/containers.md#generated-dns-configuration) — how the CoreDNS zone is rendered

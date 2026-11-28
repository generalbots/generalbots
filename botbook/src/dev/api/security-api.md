# Security API 🟡 BETA

The security family holds the routes mounted for security inspection and configuration.

![Developer guide map](../../assets/guides/dev-map.svg)

## Endpoints

Exact lines from the [Generated api-security reference](./generated/api-security.md); the generated page is the full table.

| Method | Path |
|---|---|
| POST | `/api/security/biometric/verify` |
| GET | `/api/security/fix` |
| POST | `/api/security/fix` |
| GET | `/api/security/fix/status` |
| POST | `/api/security/fix/status` |
| GET | `/api/security/kyc/profiles` |
| POST | `/api/security/kyc/profiles` |
| GET | `/api/security/kyc/profiles/:param` |

## Example

Minimal HTTP exchange for the first verified route (schemas are not modeled in the generated reference).

```http
POST /api/security/biometric/verify HTTP/1.1
Host: localhost:8080
Authorization: Bearer <token>
```

```http
HTTP/1.1 200 OK
```

## What it does

| Capability | Verified endpoint | Registered in |
|---|---|---|
| Biometric verify | `POST /api/security/biometric/verify` | `botserver/crates/botsecurity/src/routes_security.rs` |
| Security fix | `GET /api/security/fix` | `botserver/crates/botsecurity-protection/src/protection/api/configure_protection_routes.rs` |
| Security fix | `POST /api/security/fix` | `botserver/crates/botsecurity-protection/src/protection/api/configure_protection_routes.rs` |
| Fix status | `GET /api/security/fix/status` | `botserver/crates/botsecurity-protection/src/protection/api/configure_protection_routes.rs` |
| Fix status | `POST /api/security/fix/status` | `botserver/crates/botsecurity-protection/src/protection/api/configure_protection_routes.rs` |
| Kyc profiles | `GET /api/security/kyc/profiles` | `botserver/crates/botsecurity/src/routes_security.rs` |
| Kyc profiles | `POST /api/security/kyc/profiles` | `botserver/crates/botsecurity/src/routes_security.rs` |
| Kyc profiles | `GET /api/security/kyc/profiles/:param` | `botserver/crates/botsecurity/src/routes_security.rs` |

## Limits

- The [Generated api-security reference](./generated/api-security.md) is authoritative: no endpoint outside its table is inferred here.
- Routes require an authenticated session unless listed in the anonymous allowlist in `botsecurity-auth/src/auth_api/public_routes.rs`.
- The generated table does not model request or response fields; consult the mounted handler for them.

## Related

- [Generated api-security reference](./generated/api-security.md) - Full verified route table.
- [Chapter overview](./README.md)

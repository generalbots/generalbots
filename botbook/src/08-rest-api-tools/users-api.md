# Users API 🟡 BETA

> **Profile, password, 2FA, API keys and admin user creation.**

This page documents the user-management HTTP surface that is actually mounted.
User records live in two places: the platform `users` table (profile, API keys,
sessions) and the Directory service (Zitadel), which authenticates credentials.
There is **no generic JSON CRUD router under `/api/users`**: `/api/users` and
`/api/users/{id}` appear in the RBAC route table but no handler is mounted for
them (see [Route status](#route-status)).

The generated [API / users](./generated/api-users.md) page lists every handler
the scraper found, including routers that have no caller; treat this page, not
that list, as the description of what works.

## Authentication

Every route below requires a verified session: `Authorization: Bearer <token>`,
the session cookie, or `?token=` for callers that cannot set headers. Identity
comes from the token, never from a `user_id` in the body. `GET /api/auth/me`
returns the resolved session identity and is the cheap way to check whether a
token is still valid (`botsecurity-auth/src/auth_api/public_routes.rs:95`).

## Profile

| Route | Body | Response |
|---|---|---|
| `GET /api/user/profile` | — | HTML fragment with the caller's username and email |
| `PUT /api/user/profile` | form fields (`email`, …) | HTML fragment |
| `POST /api/user/password` | form (`current_password`, `new_password`, `confirm_password`) | HTML text + `X-Mailboxes-Updated` header |

The profile routes are form-encoded and return HTML, because the Settings app
consumes them with HTMX. A duplicate email address is skipped with a log line
instead of raising `users_email_key` (#1943)
(`botsettings/src/settings_profile.rs:24-200`). `POST /api/user/password` now
changes the directory password and every local mailbox through the shared
service (`botcoredirectory/src/auth_routes/credentials.rs`).

Password change for a signed-in person is also served by
`POST /api/auth/password`, which uses the same service and returns JSON
(`botcoredirectory/src/auth_routes/change_password.rs`).

## Two-factor authentication

| Route | Method | Purpose |
|---|---|---|
| `/api/auth/2fa/verify` | POST | verify a submitted TOTP code |
| `/api/auth/2fa/resend` | POST | resend a code |
| `/api/ui/user/security/2fa/status` | GET | 2FA state as an HTML fragment |
| `/api/ui/user/security/2fa/enable` | POST | enable 2FA |
| `/api/ui/user/security/2fa/disable` | POST | disable 2FA |

The `/api/ui/...` routes are the ones the Settings app calls
(`botsettings/src/lib.rs:55-66`); the `/api/auth/...` routes belong to the login
flow (`botcoredirectory/src/auth_routes/configure.rs:11-12`). The TOTP wire
format is documented in [User Authentication](../09-security/user-auth.md).

## API keys

| Route | Method | Purpose |
|---|---|---|
| `/api/user/api-keys` | GET, POST | list / create a key |
| `/api/user/api-keys/{key_id}` | DELETE | revoke a key |
| `/api/user/api-keys/{key_id}/rotate` | POST | rotate a key |

Keys belong to the authenticated user and are resolved by the same middleware as
a bearer token (`botsettings/src/settings_api/saas_jwt_secret.rs:156-166`).

## Admin: create a user

`POST /api/users/create` is form-encoded:

```
username=<name>&email=<address>&password=<at-least-8-characters>
```

It requires an admin group membership and answers `403 Admin role required`
otherwise; a missing field or a short password is `400`
(`botsettings/src/settings_api/users_create.rs:3-60`). This is the only route
under `/api/users` that is mounted.

## SCIM v2 (provisioning)

The Directory crate mounts a SCIM 2.0 server for external provisioning:

| Route | Methods |
|---|---|
| `/scim/v2/Users` | GET, POST |
| `/scim/v2/Users/{user_id}` | GET, PUT, DELETE |
| `/scim/v2/Users/{user_id}/replace` | POST |
| `/scim/v2/Groups` | GET, POST |
| `/scim/v2/Groups/{group_id}` | GET, PUT, DELETE |
| `/scim/v2/Me` | GET |
| `/scim/v2/ServiceProviderConfig`, `/ResourceTypes`, `/Schemas` | GET |

Registered in `botcoredirectory/src/scim/server/configure_scim_routes.rs:7-16`
and merged only when the `directory` feature is on. SCIM clients authenticate
with the SCIM token configured for the installation.

## Permission names

The RBAC seed defines these `users` permissions (`6.0.4-01-core/up.sql:150-158`):

| Name | Meaning |
|---|---|
| `users.read` | view profiles and the directory |
| `users.create` | create accounts |
| `users.write` | edit profiles and settings |
| `users.delete` | delete accounts |
| `users.password_reset` | reset passwords |
| `users.mfa_manage` | enable/disable MFA |
| `users.impersonate` | sign in as another user (troubleshooting) |
| `users.export` / `users.import` | export / bulk import |

Spellings such as `admin:users` and `files:read` match nothing in the catalog.
Note that the catalog is data, not the gate: the HTTP route table decides by
role and by the `rbac_api_permissions` deny list, and does not read these names
per request. The full mechanism is in
[Complete Permissions Reference](../09-security/permissions-reference.md).

## Route status

| Path family | Status |
|---|---|
| `/api/user/*` (singular) | mounted by the Settings router |
| `/api/users/create` | mounted, admin-only |
| `/api/auth/me`, `/api/auth/password`, `/api/auth/2fa/*` | mounted |
| `/api/users`, `/api/users/{id}` | declared in `routes_admin.rs:17-25`, no handler mounted |
| `/api/users/{id}/suspend`, `/activate` | no handler anywhere |
| `/api/users/{id}/sessions`, `/api/users/me/*` | no handler anywhere; sessions are not exposed over HTTP |

The `/api/users` rows in the RBAC table are therefore a permission declaration
for a route that does not exist yet, not a working endpoint.

## Related

- [API / users](./generated/api-users.md) — generated handler inventory
- [User Authentication](../09-security/user-auth.md) — login, tokens, TOTP
- [Complete Permissions Reference](../09-security/permissions-reference.md) — roles, groups and the catalog
- [Settings App](../07-user-interface/apps/settings.md) — the UI over `/api/user/*`

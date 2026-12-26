# User Security API 🟡 PREVIEW

This page owns the **user-facing** security surface: sign-in and sessions, the
caller's own account and personal access tokens, and role-based access control.
The machine-facing scanner/KYC family that also lives under `/api/security/*`
is summarised here and enumerated by the generated reference.

The earlier version of this page described a single `/api/security` resource
tree with users, roles, groups, 2FA enrolment, audit export and API keys. None
of that router exists. The real surface is split across four crates and routes,
and several of the obvious-looking endpoints are stubs that answer **501**, as
recorded below.

## Table of Contents

- [Where the surface lives](#where-the-surface-lives)
  - [Read the generated reference with one caveat](#read-the-generated-reference-with-one-caveat)
- [Authentication](#authentication)
  - [Error bodies](#error-bodies)
- [Password changes](#password-changes)
- [Two-factor authentication](#two-factor-authentication)
- [Personal access tokens](#personal-access-tokens)
- [Sessions](#sessions)
- [Roles and permissions](#roles-and-permissions)
- [`/api/settings/security/*` — admin dashboard, mostly sample data](#apisettingssecurity--admin-dashboard-mostly-sample-data)
- [`/api/security/*` — machine security family](#apisecurity--machine-security-family)
- [Not present](#not-present)
- [Defects worth knowing](#defects-worth-knowing)
- [See also](#see-also)

## Where the surface lives

| Prefix | Crate | Purpose |
|---|---|---|
| `/api/auth/*` | `botcoredirectory` | sign-in, session, password change, directory bridge |
| `/api/user/*` | `botsettings` | the caller's profile, password form, personal access tokens, webhooks, billing |
| `/api/ui/user/security/*` | `botsettings` | HTML fragments for Settings › Security |
| `/api/rbac/*` | `botsettings` | roles, groups, permissions, role assignment |
| `/api/settings/security/*` | `botsettings` | admin security dashboard (partly sample data) |
| `/api/security/*` | `botsecurity`, `botsecurity-protection` | KYC, biometric check, digital signatures, endpoint protection |

Prod mounts the `/api/auth` sub-router under `api_router.nest`
(`botserver/src/main_module/routes/api_setup.rs:367-372`); everything else is
merged by the settings and security routers.

### Read the generated reference with one caveat

| Family | Generated page | Routes |
|---|---|---|
| auth | `generated/api-auth.md` | 16 |
| user | `generated/api-user.md` | 59 |
| rbac | `generated/api-rbac.md` | 50 |
| security (`/api/security/*`) | `generated/api-security.md` | 41 |

The generator only matches literal `.route("...")` paths
(`scripts/gen_api_reference.py:99`). `/api/auth/login`, `/logout`, `/password`,
`/me`, `/refresh`, `/2fa/verify`, `/2fa/resend`, `/bootstrap` and
`/directory-config` are **relative** paths inside a router nested at
`/api/auth` (`botcoredirectory/src/auth_routes/configure.rs:4-16`), so the auth
page shows only the SSO routes and omits the ones that matter. The `/api/user`
page, by the same merge, lists `DELETE`, `GET` and `POST` on
`/api/user/api-keys` (`generated/api-user.md:12-14`) although only `GET` and
`POST` are registered (`settings_api/saas_jwt_secret.rs:155-158`).

## Authentication

The server does not verify passwords itself; the directory (Zitadel) does. Two
local fallbacks exist for installs that cannot reach it.

| Route | Method | Body | Answer |
|---|---|---|---|
| `/api/auth/login` | POST | `{email, password, remember?}` | `LoginResponse` |
| `/api/auth/logout` | POST | none; `Authorization: Bearer` | `{success, message}` |
| `/api/auth/me` | GET | `Authorization: Bearer` | `CurrentUserResponse` |
| `/api/auth/refresh` | POST | `{refresh_token}` | `LoginResponse` |
| `/api/auth/password` | POST | `{current_password, new_password}` | `{success, code?, error?, …}` |
| `/api/auth/bootstrap` | POST | `{bootstrap_secret, email, username, password, first_name, last_name, organization_name?}` | bootstrap result |
| `/api/auth/directory-config` | GET | — | `{issuer_url, provider:"zitadel"}` |
| `/api/auth/suite-sso` | GET | query | HTML handoff |
| `/api/auth/cloud-sso` | POST | SSO payload | `SsoResponse` |
| `/api/auth/unified-login` | POST | `{cloud_token}` | minted suite token |

`LoginResponse` (`botcoredirectory/src/auth_routes/mod.rs:68-80`):

| Field | Type | Notes |
|---|---|---|
| `success` | bool | |
| `user_id` | string? | directory user id, or the local admin id |
| `session_id` | string? | null for a local-admin login |
| `access_token` | string? | suite session token (`gb_<uuid>_<ts>` on the local path) |
| `refresh_token` | string? | **always null** in both success paths (`login/mod.rs:301,357`) |
| `expires_in` | integer? | session TTL in seconds |
| `requires_2fa` | bool | always `false` on the success paths |
| `session_token` | string? | directory session token, when the directory answered |
| `redirect` | string? | `"/"` |
| `message` | string? | user-facing text |

Login order (`login/mod.rs:8-370`):

1. **Desktop edition:** the wizard's `conf/directory/admin-credentials.json`
   record is checked first (salted SHA-256; legacy plaintext is upgraded on
   first use). A match mints a suite session and reconciles the `users` row.
2. **Directory:** an admin token is obtained, then `POST /v2/sessions` against
   Zitadel with the full email and, failing that, the username prefix. A
   successful session is cached in process and persisted to `login_sessions`.
3. **No directory answer:** the same local admin record is tried again.
4. Otherwise **401** with `{error, details}`.

Session lifetime is `GB_SESSION_TTL_SECS` when set (minimum 300), otherwise
**7 days** (`auth_routes/mod.rs:37-43`). Sessions survive a restart because they
are written to `login_sessions` and rehydrated on a cache miss
(`auth_routes/mod.rs:45-49`, `logout.rs:163-164`).

`GET /api/auth/me` never fails: without a resolvable token it answers the same
shape with every field null and `is_anonymous: true`
(`logout.rs:75-115`).

`POST /api/auth/refresh` is a directory pass-through: it exchanges the supplied
refresh token at `{issuer}/oauth/v2/token`. Because `/api/auth/login` never
returns a refresh token, the suite token cannot be refreshed through this route
in practice; a 401 `"Token refresh failed"` is the normal outcome.

`POST /api/auth/bootstrap` is disabled unless `GB_BOOTSTRAP_SECRET` is set; a
wrong or empty secret answers 403/401 (`resend_2fa.rs:22-45`).

### Error bodies

| Status | Body | Source |
|---|---|---|
| 401 (no session) | `{"error":"unauthorized","message":"Authentication required"}` | `rbac_middleware/middleware.rs:78-87` |
| 403 (role too low) | `{"error":"forbidden","message":"<decision reason>"}` | `:90-104` |
| 429 | `{"error":"rate_limit_exceeded","message":"Too many requests. Please slow down.","retry_after_secs":N}` + `Retry-After` | `rate_limiter.rs:348-363` |
| auth handlers | `{"error":"…","details":"…"}` | `auth_routes/mod.rs:98-101` |

Rate limits are per-process governor quotas, not per-route budgets:

| Scope | Quota | Source |
|---|---|---|
| all HTTP | 100 req/s, burst 200 | `rate_limiter.rs:34-46` |
| `/api/auth/*`, `/api/cloud/auth/*` | 10 req/s, burst 10 **per client address** | `:48-56`, `:209-249` |
| `/api/cloud/auth/signup` | 2 req/s, burst 5 per client; 429 carries `Retry-After: 60` | `:101-108`, `:250-256` |

## Password changes

There are two password routes with different contracts:

| Route | Encoding | Body | Validation | Answer |
|---|---|---|---|---|
| `/api/auth/password` | JSON | `{current_password, new_password}` | 8–128 chars, lower + upper + digit + symbol, must differ from current | `{success, code?, error?, sessions_revoked?, mailboxes_updated?, …}` |
| `/api/user/password` | form | `current_password`, `new_password`, `confirm_password` | at least 8 chars, an uppercase letter, both entries equal | HTML text: “Password updated for login and N mailbox(es).” |

Both routes call the same service
(`botcoredirectory/src/auth_routes/credentials.rs`), so one request changes
**both** credentials a person owns:

1. the current password is checked against the directory
   (`POST /v2/sessions` with the configured `Host`) — a wrong password changes
   nothing;
2. every local mailbox (`auth_mode = 'password'`, no OAuth provider, not a
   Gmail/Outlook host) gets the new secret from Stalwart
   (`PATCH /api/principal/<url-encoded-email>` after the fallback administrator
   exchanges its credentials for a webadmin token), once per mailbox address;
3. the directory receives the new password
   (`POST /v2/users/{id}/password`);
4. `users.password_hash` is rewritten with argon2 when the deployment keeps one.

Every duplicate `user_email_accounts` row for the same mailbox is re-sealed with
`botemail::secret_box`; no row is created. External/OAuth mailboxes are counted
as skipped, never touched. If the directory refuses the new password after the
mailboxes were updated, the mailboxes are restored to the current password — a
failed change leaves the two halves agreeing.

`/api/auth/password` still revokes the caller's other sessions. The Settings
form reads `X-Mailboxes-Updated` from `/api/user/password` to report how many
mailboxes changed, and shows the server's error text when the change fails.

The stricter desktop policy lives in
`botcoredirectory/src/auth_routes/password_policy.rs:51-75`; the shared service
enforces the directory minimum (8 characters) plus an uppercase letter.

There is **no password-reset endpoint** on the HTTP API. The only recovery path
is the desktop edition's second listener, bound to `127.0.0.1` on an OS-assigned
port, serving `POST /local-recovery/reset` and requiring a one-use secret from
`conf/directory/local-recovery.json` (`botserver/src/main_module/local_recovery/mod.rs:1-40`).
A web page cannot reach it; the Tauri shell calls it.

## Two-factor authentication

| Route | Behaviour |
|---|---|
| `POST /api/auth/2fa/verify` | **501** — `{"error":"2FA verification not yet implemented"}` (`logout.rs:355-371`) |
| `POST /api/auth/2fa/resend` | **501** — `{"error":"2FA resend not yet implemented"}` (`resend_2fa.rs:4-15`) |
| `POST /api/ui/user/security/2fa/enable` | writes a per-user preference `mfa_enabled = true` and returns a status fragment (`settings_ui/save_search_settings.rs:54-97`) |
| `POST /api/ui/user/security/2fa/disable` | writes `mfa_enabled = false` (`:98-107`) |

The enable/disable pair is a **preference flag, not enrolment**: no secret is
generated, no QR code or backup codes exist, and no sign-in challenge reads the
flag. TOTP is owned by the directory; see
[User Authentication](../09-security/user-auth.md).

## Personal access tokens

Routes (`botsettings/src/settings_api/saas_jwt_secret.rs:155-166`):

| Route | Encoding | Effect |
|---|---|---|
| `GET /api/user/api-keys` | — | HTML list of the caller's tokens |
| `POST /api/user/api-keys` | form `name`, `scopes?`, `expires_in_days?` | creates a token |
| `POST /api/user/api-keys/:key_id/rotate` | — | replaces the secret in place |
| `DELETE /api/user/api-keys/:key_id` | — | soft revokes |

A token is `gb_` followed by 48 random characters; only its SHA-256 hash and a
12-character display prefix are stored in `api_keys`
(`settings_credentials.rs:17-43,185-200`). The create answer is an HTML block
that shows the secret **once** (`:216-234`); there is no JSON variant. Rotation
issues a new secret and returns it the same way; revoke sets
`is_active = false` and `revoked_at = NOW()`, scoped to `user_id` so one user
cannot revoke another's key (`:306-345`). All three actions write an audit event.

`GET /api/settings/security/api-keys` is a different, **admin-only** route and
does not share this table — see the next section.

## Sessions

| Route | Answer | Source |
|---|---|---|
| `GET /api/ui/user/security/sessions` | HTML list from `login_sessions`, newest first, limit 20 | `settings_ui/save_search_settings.rs:108-188` |
| `POST /api/ui/user/security/sessions/revoke-all` | deletes the caller's persisted sessions; HTML confirmation | `:190-254` |
| `GET /api/ui/user/security/devices` | one “Current Device” card and the note “Trusted-device tracking is not enabled” | `:256-272` |

There is no per-session revoke route on the user surface; the only
`DELETE /api/settings/security/sessions/:session_id` handler is the admin stub
described below. Signing out one device is done by logging out on that device.

## Roles and permissions

Route families (`botsettings/src/rbac/mod.rs:17-76`): `/api/rbac/roles`,
`/roles/:role_id`, `/roles/:role_id/permissions`, `/permissions`, `/groups`,
`/groups/:group_id`, `/groups/:group_id/roles`, `/users`, `/users/:user_id/roles`,
`/users/:user_id/groups`, `/users/:user_id/permissions`, plus `/check`,
`/my-permissions` and three `/search` routes. The generated page lists all 50
verb/path pairs.

Roles are an enum with fixed permission sets, not free-form rows:
`Anonymous`, `User`, `Moderator`, `Admin`, `SuperAdmin`, `Service`, `Bot`,
`BotOwner`, `BotOperator`, `BotViewer`
(`botsecurity-auth/src/auth_api/auth_types_users.rs:22-75`). Database grants are
stored in `rbac_roles`, `rbac_user_roles`, `rbac_groups`, `rbac_user_groups`,
`rbac_group_roles`, `rbac_permissions` and `rbac_role_permissions`; group
membership is expanded recursively before permissions are collected
(`rbac/handlers/users/permissions.rs:235-305`).

`POST /api/rbac/check` takes `{permission}` and answers
`{granted, permission, source}` where `source` is `admin_bypass`,
`db_role_permission` or `denied` (`permissions.rs:179-227`). Admins and super
admins are granted everything. `GET /api/rbac/my-permissions` answers
`{user_id, direct_roles, group_roles, groups, permissions}` (`:229-315`).

Route enforcement is separate from these endpoints: the RBAC middleware checks
a static route table first and **defaults to deny** when no entry matches
(`rbac_middleware/manager.rs:46-152`). `/api/user/*` is explicitly allowed for
any authenticated caller because every handler resolves the user from the token
instead of accepting a target id (`:114-121`).

## `/api/settings/security/*` — admin dashboard, mostly sample data

All routes in this family require **Admin or SuperAdmin**; the rule must precede
the broad `/api/settings/**` entry or any authenticated user would reach the
stubs (`rbac_middleware/routes_user/rest_routes.rs:13-31`, regression test in
`admin_shaped_routes_tests.rs:12-43`).

| Route | Real? | Behaviour |
|---|---|---|
| `GET /overview` | no | fixed counters: score 85, 5 keys, 12 sessions, 8 MFA users, 25 users, 1 high / 3 medium / 7 low findings (`security_admin.rs:153-176`) |
| `GET/PUT /tls` | no | fixed TLS 1.2 + three cipher names; PUT returns a different fixed two-cipher list |
| `GET/PUT /rate-limit` | no | fixed 60 req/min, burst 100; PUT echoes the body |
| `GET/PUT /cors` | no | fixed `*` origin; PUT echoes the body |
| `GET/PUT /mfa` | no | fixed `{require_mfa:false, allowed_methods:["totp","webauthn"], grace_period_days:7}`; PUT echoes |
| `GET/PUT /password-policy` | no | fixed 12-char policy with 90-day expiry and reuse count 5; PUT echoes |
| `POST /scan` | no | returns the same fixed overview |
| `GET /audit` | **yes** | up to 100 real events from the audit log |
| `GET /api-keys` | no | empty array, always |
| `POST /api-keys` | no | generates a `gb_<uuid>` string and **does not store it** |
| `DELETE /api-keys/:key_id` | no | always 204 |
| `GET /sessions` | no | empty array, always |
| `DELETE /sessions/:session_id` | no | always 204 |
| `DELETE /users/:user_id/sessions` | no | always 204 |

Treat this family as a read-only preview. A `PUT` reports success but persists
nothing; a created key is not usable and a revoked key is not looked up. The
real personal access tokens are the `/api/user/api-keys` family above.

## `/api/security/*` — machine security family

Registered in `botsecurity/src/routes_security.rs:21-36` and
`botsecurity-protection/src/protection/api/configure_protection_routes.rs`:

| Family | Purpose |
|---|---|
| `/api/security/kyc/profiles` | create/list KYC profiles, run checks |
| `/api/security/biometric/verify` | biometric verification |
| `/api/security/signatures/requests` | create signature requests, complete, validate |
| `/api/security/protection/*`, `/api/security/fix*` | endpoint-protection install/status/quarantine |

Every route answers `schema not modeled` in the generated table because the
handlers return JSON values without typed schemas. Enumerating them is the job
of [the generated security reference](generated/api-security.md); this page does
not repeat the list. These operations are not part of sign-in or account
management, and the suite exposes no UI for them.

## Not present

| Documented before | Reality |
|---|---|
| `POST /api/security/users`, `GET/PATCH/DELETE /api/security/users/{id}` | no such routes; user administration lives in the directory and `/api/users` |
| `POST /api/security/auth/login|logout|refresh` | sign-in is `/api/auth/*` |
| `POST /api/security/auth/mfa/setup|verify` | 2FA routes are 501 stubs |
| `POST /api/security/keys/*` | personal tokens are `/api/user/api-keys` |
| `GET/POST/PUT/DELETE /api/security/roles`, `/permissions` | `/api/rbac/*` |
| `GET /api/security/audit`, `/audit/{id}`, `/audit/export`, `/audit/summary` | only `GET /api/settings/security/audit` (admin, last 100, no export) |
| `GET/DELETE /api/security/sessions*`, `/sessions/user/{id}` | HTML session list and revoke-all only |
| `GET /api/security/threats`, `/vulnerabilities`, `POST /scan`, `/scan/{id}` | none; the scan stub returns the fixed overview |
| 2FA enable returning `secret`, `qr_code`, `backup_codes` | nothing generates a TOTP secret |
| `PATCH /settings/security` policy editing | GET/PUT previews that discard the body |
| Password reset by email (`/auth/password/reset-request`, `/auth/password/reset`) | no route; desktop-only loopback recovery |
| Login rate limit of 5/minute | 10 req/s burst 10 per client |

## Defects worth knowing

| Defect | Evidence |
|---|---|
| `POST /api/auth/2fa/verify` and `/2fa/resend` are 501 | `logout.rs:355-371`, `resend_2fa.rs:4-15` |
| Login never returns a refresh token, so `/api/auth/refresh` cannot renew a suite session | `login/mod.rs:301,357` |
| Settings › Security edits (TLS, CORS, rate limit, MFA, password policy) are discarded | `security_admin.rs:178-397` |
| Admin API-key create returns an unpersisted secret; list always empty | `security_admin.rs:301-331` |
| Two password routes with different rules (8 chars + classes vs 8 chars only) | `password_policy.rs:51-75`, `settings_profile.rs:234-245` |
| `mfa_enabled` preference is written for the *first* user in the database, not the caller | `settings_ui/save_search_settings.rs:54-68` |

## See also

- [User Authentication](../09-security/user-auth.md) — the directory flow and token validation
- [Password Security](../09-security/password-security.md) — policy and hashing
- [Security policy for administrators](../09-security/security-policy-admin.md) — controls and operator responsibilities
- [Generated auth reference](generated/api-auth.md) · [user](generated/api-user.md) · [rbac](generated/api-rbac.md) · [security](generated/api-security.md)
- [Monitoring API](monitoring-api.md) — audit and health feeds

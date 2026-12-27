# OAuth API 🟡 BETA

> **Social login via OAuth 2.0 providers (Google, GitHub, Microsoft, etc.).**

---

## Base URL

```
/auth/oauth
```

## Authentication

The providers listing endpoint is public. The `/:provider` and `/:provider/callback` endpoints handle the OAuth flow and do not require prior authentication — authentication is established upon successful callback.

---

## Overview

The OAuth API enables users to authenticate using external identity providers. The flow works as follows:

1. Frontend calls `GET /auth/oauth/providers` to discover enabled providers
2. User clicks a provider button, which navigates to `GET /auth/oauth/:provider`
3. BotServer redirects the user to the provider's authorization page
4. After approval, the provider redirects back to `GET /auth/oauth/:provider/callback`
5. BotServer exchanges the code for a token, creates/retrieves the user, and establishes a session

---

## Cloud login provider configuration (#4591)

The Cloud API exposes a super-admin-only configuration surface separate from the
bot integration `/auth/oauth/*` routes. The login app discovers enabled social
providers from the unauthenticated endpoint `GET /api/cloud/auth/providers`,
which returns only `{id, name, start_url}` entries for providers that are both
enabled and fully configured (including a client secret present in Vault).

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/api/cloud/auth/providers` | Public discovery; enabled + usable Google/Microsoft only |
| `GET` | `/api/cloud/admin/auth-providers` | List Google/Microsoft metadata and configured/version state |
| `GET` | `/api/cloud/admin/auth-providers/{provider}` | Read one provider (`google` or `microsoft`) |
| `PUT`, `POST` | `/api/cloud/admin/auth-providers/{provider}` | Versioned upsert (`expected_version` required on update) |
| `POST` | `/api/cloud/admin/auth-providers/{provider}/enable` | Enable a provider (optional `expected_version`) |
| `POST` | `/api/cloud/admin/auth-providers/{provider}/disable` | Disable a provider (optional `expected_version`) |
| `POST`, `PUT` | `/api/cloud/admin/auth-providers/{provider}/secret` | Save/rotate the client secret in Vault (optional `expected_version`; `POST .../secret/rotate` is an alias) |
| `POST` | `/api/cloud/admin/auth-providers/{provider}/test` | Bounded discovery test with typed success/failure |

Every `/api/cloud/admin/auth-providers/**` handler runs the canonical
platform-admin check (`is_platform_admin` / root-org membership) before reading
metadata; anonymous and tenant-only admins are denied. Metadata lives in the
additive `cloud_auth_providers` table (provider, enabled, client_id, Microsoft
tenant, allowed e-mail domains, redirect URI, version, secret_version,
updated_by, updated_at). The client secret is write-only: it is stored only in
Vault at `secret/gbo/cloud/auth-providers/{provider}` under `client_secret`,
never stored in PostgreSQL, returned by the API, or written to audit logs.
Responses expose `configured`, `secret_version`, the copyable `login_url`
(`/api/cloud/auth/oauth/{provider}/start`) and `callback_path`
(`/api/cloud/auth/oauth/{provider}/callback`) only. The Cloud portal screen at
`/admin/authentication` (`botui/ui/cloud/admin.html`, Authentication →
Identity providers) consumes this API for super-admin configuration; its
provider list only renders normalized non-secret fields and the client secret
input is write-only and cleared after save.

Validation rejects blank client IDs/redirect URIs, non-http(s) or credential- or
wildcard-bearing redirect URIs, `http` redirects outside loopback, invalid
Microsoft tenants (only `common` or a tenant UUID), malformed e-mail domains,
blank/control-character secrets, and stale versions (`409 stale_version`).
`cloud_audit_log` records actor, timestamp, provider, new version and changed
field names for upserts, enable/disable, secret rotation and tests.

## Cloud OIDC login (#4593)

The login app (port 5000) signs in with Google or Microsoft through the Cloud
provider configuration from #4591. Only providers that are enabled, have
valid metadata and a Vault-stored client secret are usable; the login shell
renders buttons from `GET /api/cloud/auth/providers` and never renders a
disabled or misconfigured provider.

| Method | Path | Purpose |
|---|---|---|
| `GET` | `/api/cloud/auth/oauth/{provider}/start` | Create signed single-use state, browser-binding nonce cookie and PKCE S256 challenge; redirect to the provider authorization endpoint |
| `GET` | `/api/cloud/auth/oauth/{provider}/callback` | Verify state/nonce/PKCE, exchange the authorization code with bounded timeouts, validate the ID token and issue the Cloud session |

Both routes are public GET navigations in `botsecurity-auth` and draw from the
strict cloud-auth rate-limit bucket. `start` returns `404 provider_unavailable`
without redirecting when the provider is unknown, disabled, missing a secret or
invalid. `state` is HMAC-signed with a domain-separated key derived from the
JWT secret and expires after ten minutes; the nonce is bound to the initiating
browser with the `HttpOnly`, `Secure`, `SameSite=Lax` `gb_oidc_nonce` cookie
(path `/api/cloud/auth/oauth`) and consumed once in-process. The configured
`redirect_uri` is sent verbatim to the provider and used unchanged in the token
request.

The callback validates the authorization code response and ID token with
`botsecurity-auth/src/oidc_login/` (fixed Google/Microsoft endpoints and
cached JWKS). Only RS256 tokens signed by a published RSA key are accepted;
issuer, audience (`client_id`), expiry, nonce and subject are checked. Microsoft
tokens must match the configured tenant (`common` or a tenant UUID) in both
`tid` and issuer; Google issuers are `https://accounts.google.com` /
`accounts.google.com`. E-mail is normalized to lowercase strict ASCII and must
be provider-verified (`email_verified`, or Microsoft
`verified_primary_email` matching the e-mail) and inside any configured
`allowed_email_domains`. Authorization codes, tokens and client secrets are
kept out of URLs, logs and responses.

Account linking uses the durable `(provider, provider_user_id)` rows in
`oauth_account_links`. A bound subject logs into its existing active `users`
row across logins; an unbound subject may link only to an existing active
account with a matching verified e-mail and no conflicting provider slot.
Unverified, duplicate, inactive or conflicting identities are denied. OIDC
login never creates users or changes roles, organizations or memberships, so
existing org/workspace bindings and super-admin rules stay intact; an e-mail
with no active account returns `account_not_linked` instead of provisioning
one. Outcomes are recorded in `cloud_audit_log` as `oidc.login.success`,
`oidc.login.linked`, `oidc.login.denied` or `oidc.login.failed` with a fixed
reason code and no secret material.

Successful callbacks mint the same Cloud JWT claims (`sub`, `email`, `exp`,
`jti`, optional `org_id`, `branch_id`, `bucket`), session cache row, persisted
`login_sessions` row and `gb-access-token` cookie as password login
(`login_cookie.rs`). On a host covered by the shared SSO cookie domain the
response redirects to the clean workspace destination with the preserved public
query (`offer`, `plan`, `template`, `redirect`, etc.) and no token in the URL;
hosts outside that domain use the same-origin `/api/auth/suite-sso` hop. Failed
or cancelled flows set no session and redirect to `/login?oauth_error=<code>`
(`access_denied`, `provider_denied`, `email_unverified`, `account_not_linked`,
`account_disabled`, `account_conflict`, `tenant_not_allowed`, `invalid_state`,
`provider_unavailable`, `invalid_token`, `signin_failed`), with localized copy
in all ten locale catalogs (`login-oauth-*` keys in `login.ftl`).

---

## Endpoints

### List Enabled Providers

**`GET /auth/oauth/providers`**

List all configured and enabled OAuth providers. The handler reads the active bot's Vault secret (`read_bot_config_from_vault`, `secret/gbo/{org}/{branch}/{bot}`); if Vault is unavailable it logs a warning and returns an empty list, so every provider stays disabled.

**Response:**
```json
{
  "providers": [
    {
      "id": "google",
      "name": "Google",
      "icon": "google",
      "login_url": "/auth/oauth/google"
    },
    {
      "id": "github",
      "name": "GitHub",
      "icon": "github",
      "login_url": "/auth/oauth/github"
    }
  ]
}
```

---

### Start OAuth Flow

**`GET /auth/oauth/:provider`**

Initiate the OAuth authentication flow. Redirects the user to the provider's authorization URL.

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| provider | string | Yes | OAuth provider name (e.g., `google`, `github`, `microsoft`) |
| redirect | string | No | URL to redirect to after successful login (default: `/`) |

**Query Parameters:**

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| redirect | string | No | Post-login redirect URL |

**Response:**
- **302 Redirect** — To the provider's authorization page
- **400 Bad Request** — If the provider name is invalid
- **503 Service Unavailable** — If the provider is not configured

**Error Page (400):**
```html
<h1>Invalid OAuth Provider</h1>
<p>Provider 'invalid' is not supported.</p>
<a href="/auth/login">Back to Login</a>
```

---

### OAuth Callback

**`GET /auth/oauth/:provider/callback`**

Handle the callback from the OAuth provider. This endpoint is called by the provider after the user authorizes or denies access.

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| provider | string | Yes | OAuth provider name |

**Query Parameters (from provider):**

| Parameter | Type | Required | Description |
|-----------|------|----------|-------------|
| code | string | Conditional | Authorization code (present on success) |
| state | string | Yes | Encoded state parameter for CSRF protection |
| error | string | Conditional | Error code (present on failure) |
| error_description | string | No | Human-readable error description |

**Success Response:**
- **303 See Other** — Redirects to the post-login URL
- Sets `session` cookie with the session token

**Error Responses:**
- **400 Bad Request** — Missing code, invalid state, or state expired
- **401 Unauthorized** — Provider returned an error
- **500 Internal Server Error** — Failed to exchange code or create user

---

## Examples

### Discover Available Providers

```bash
curl -X GET http://localhost:8080/auth/oauth/providers
```

### Start Google Login

```bash
curl -X GET "http://localhost:8080/auth/oauth/google?redirect=/dashboard" \
  -v
# Follow redirect to Google authorization page
```

### Direct Browser Login

```html
<a href="/auth/oauth/google?redirect=/dashboard">
  Sign in with Google
</a>
```

---

## OAuth Providers

### Supported Providers

| Provider | Config Key | Description |
|----------|------------|-------------|
| Google | `google` | Google OAuth 2.0 |
| GitHub | `github` | GitHub OAuth |
| Microsoft | `microsoft` | Microsoft/Azure AD |

### Configuration in config.csv

Each provider requires the following keys in the bot's `config.csv`:

| Key | Description |
|-----|-------------|
| `oauth-{provider}-client-id` | Client ID from the provider |
| `oauth-{provider}-client-secret` | Client secret from the provider |
| `oauth-{provider}-enabled` | Set to `true` to enable |

**Example:**
```
oauth-google-client-id,123456789.apps.googleusercontent.com
oauth-google-client-secret,GOCSPX-xxxxxxxxxxx
oauth-google-enabled,true
```

---

## Response Codes

| Code | Description |
|------|-------------|
| 200 | Success (providers list) |
| 302 | Redirect (start OAuth flow) |
| 303 | See Other (callback success) |
| 400 | Bad Request (invalid provider or missing params) |
| 401 | Unauthorized (provider denied access) |
| 500 | Internal Server Error |
| 503 | Service Unavailable (provider not configured) |

---

## Security Notes

- The `state` parameter is encoded with a timestamp and HMAC signature to prevent CSRF attacks
- State tokens expire after 10 minutes
- The provider name in the URL must match the provider in the state parameter
- Session cookies are `HttpOnly` and `SameSite=Lax`

---

## See Also

- [User Security API](./user-security.md) — sign-in, sessions and access control
- [User Security](./user-security.md) — User management and permissions
- [Groups API](./groups-api.md) — Group management

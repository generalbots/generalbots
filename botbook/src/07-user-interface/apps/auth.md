# Auth 🟡 PREVIEW - Login

> **Secure authentication**

> **Not a launcher app.** login and authentication surface, served by the login UI on port 5000. This page is kept here because it documents part of the suite, but it does not appear in the app menu and has no [stability](./) classification.
<!-- botbook:not-an-app reason="login and authentication surface, served by the login UI on port 5000" -->

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/auth-screen.svg" alt="Auth Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Auth provides secure authentication for General Bots Suite. Manage user login, registration, password recovery, and account bootstrap. Auth supports multiple authentication methods including email/password, SSO, and multi-factor authentication.

---

## Features

### Login

| Method | Description |
|--------|-------------|
| **Email/Password** | Standard credential authentication |
| **SSO** | Single Sign-On via SAML/OAuth |
| **MFA** | Multi-factor authentication |
| **Remember Me** | Persistent session option |
| **Social Login** | Google or Microsoft through Cloud OIDC when enabled by the super admin; verified e-mail links an existing active account and the password form stays available |
| **Device pairing** | QR code or short code generated from an already signed-in page (`Settings → Security`), redeemed on the login page; sets the HttpOnly `gb-access-token` cookie without typing a password |
| **Free AI browser pairing** | QR code or pairing code generated from `Settings → AI accounts` and entered in the General Bots browser extension (`Free AI Router`) |

### Device pairing (#4638)

A signed-in page creates a ten-minute, single-use code bound to its account and
purpose (`login` or `free-ai`). The signed-in page receives the formatted code,
the verification URL and a local SVG QR code; no external QR service is used.
Redeeming a login code on another device consumes it and sets the HttpOnly
session cookie. The login page reads `?pair=<code>` (auto-claiming login
pairing) or `?pair=<code>&purpose=free-ai` (showing the code to enter in the
browser extension). Creating a new code invalidates the caller's previous code
for the same purpose.

### Cloud identity-provider administration (#4594)

A platform super admin configures Google and Microsoft sign-in in the Cloud
portal under **Authentication → Identity providers** (`/admin/authentication`,
`botui/ui/cloud/admin.html`). The screen lists each provider's state (enabled,
disabled, needs attention, not configured), last audit update, client ID,
write-only client secret state and copyable login/callback URIs, and lets the
admin save metadata, store or rotate the Vault-backed secret, run the bounded
discovery test and enable or disable the provider. Non-admin users do not see
the navigation entry and receive `403` from the `/api/cloud/admin/auth-providers`
endpoints. The API never returns an existing secret; saving a new secret
replaces the Vault entry immediately.

The screen uses the shared identity tokens and light/dark/system appearance
(`gb-theme` + the `gb-theme-pref` cookie) so Cloud, the Assistant shell and the
login app stay visually aligned. Provider changes are picked up by the login
page's public discovery endpoint the next time it loads. Provider buttons,
OIDC error copy and device-pairing status messages are localized in all ten
catalogues and refresh when the user changes language without reloading.

### Register

| Field | Description |
|-------|-------------|
| **Email** | User email address |
| **Password** | Secure password requirements |
| **Name** | Full name |
| **Organization** | Optional org invitation |
| **Terms** | Accept terms of service |

The signup form offers Free (1 bot, 1 user, 20 MB storage) and Private Server
(quote request). A new signup creates only a resumable attempt and address
reservation until the email address is verified; the Free plan is the default and
fallback for organizations without an active or trialing contract.

Standard trials are not self-service. Standard and trial aliases are rejected
with `402 trial_requires_checkout`; a trial starts from a single-use voucher or a
paid checkout, and the signup review marks any Standard trial offer as requiring
a voucher or checkout instead of presenting a "Start trial" action
(`botui/ui/login/js/signup-review.js`).

### Forgot Password

| Step | Description |
|------|-------------|
| **Enter Email** | Provide registered email |
| **Receive Link** | Get password reset email |
| **Click Link** | Follow secure reset link |
| **New Password** | Set new password |
| **Confirm** | Verify and save |

### Reset Password

| Field | Description |
|-------|-------------|
| **Current Password** | Verify current password |
| **New Password** | Enter new password |
| **Confirm Password** | Re-enter for verification |
| **Strength Indicator** | Password strength feedback |

### Bootstrap

| Feature | Description |
|---------|-------------|
| **Initial Setup** | First-time system configuration |
| **Admin User** | Create initial admin account |
| **Organization** | Set up organization details |
| **License** | Enter license key |
| **Configuration** | Basic system settings |

---

## Bootstrap via Chat

### Initial Setup

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>System bootstrap</p>
      <div class="wa-time">08:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>🔧 System Bootstrap</p>
      <p>📋 Initial setup required</p>
      <p>👤 Create admin user</p>
      <p>🏢 Configure organization</p>
      <p>📝 Enter license key</p>
      <p>⚙️ Set basic preferences</p>
      <div class="wa-time">08:00</div>
    </div>
  </div>
</div>

---

## API Reference

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/auth/login` | POST | User login |
| `/api/auth/pair/start` | POST | Generate a login pairing code/QR for the signed-in caller |
| `/api/auth/pair/status` | GET | Read the caller's active login pairing code |
| `/api/auth/pair/claim` | POST | Redeem a login pairing code and set the HttpOnly session cookie |
| `/api/auth/logout` | POST | User logout |
| `/api/auth/register` | POST | Create account |
| `/api/auth/forgot-password` | POST | Request password reset |
| `/api/auth/reset-password` | POST | Reset password |
| `/api/auth/refresh` | POST | Refresh access token |
| `/api/auth/verify` | GET | Verify authentication |
| `/api/auth/bootstrap` | POST | Initial system setup |
| `/api/cloud/auth/providers` | GET | Public Google/Microsoft provider discovery for the login shell |
| `/api/cloud/admin/auth-providers` | GET | List Google/Microsoft provider metadata and configured/version state (super admin) |
| `/api/cloud/admin/auth-providers/{provider}` | GET, PUT, POST | Read or versioned upsert one login provider (super admin) |
| `/api/cloud/admin/auth-providers/{provider}/secret` | POST, PUT | Store or rotate the write-only client secret in Vault (super admin) |
| `/api/cloud/admin/auth-providers/{provider}/enable` | POST | Enable a configured login provider (super admin) |
| `/api/cloud/admin/auth-providers/{provider}/disable` | POST | Disable a login provider (super admin) |
| `/api/cloud/admin/auth-providers/{provider}/test` | POST | Run the bounded provider discovery test (super admin) |
| `/api/cloud/auth/oauth/{provider}/start` | GET | Start Cloud OIDC login (Google/Microsoft) |
| `/api/cloud/auth/oauth/{provider}/callback` | GET | Verify the provider callback and issue the Cloud session |

Cloud OIDC login accepts only enabled, configured providers, requires a
provider-verified email, links existing active accounts only, and hands off to
the workspace through the shared Cloud session cookie. See
[OAuth API](../../08-rest-api-tools/oauth-api.md) for the
validation and error-code contract.

---

## Related Pages

- [Admin](admin.md) — User administration
- [RBAC Overview](../../09-security/rbac-overview.md) — Role-based access control
- [Complete Permissions Reference](../../09-security/permissions-reference.md) — Detailed permissions
- [Suite](suite.md) — Suite navigation
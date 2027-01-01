# Authentication

## Signup progress and recovery (#4230)

Reopen `/signup` in the same browser to check an unfinished signup. The
login service uses a browser cookie to find the attempt. You do not need to
submit your registration again.

* **Check status** refreshes the current step. If verification is pending,
  check your inbox. **Resend verification email** appears when the service
  allows another message.
* **Retry setup** continues a verified attempt. If the selected template is
  unavailable, choose **Use the default template** to accept a replacement.
* **Start over** asks for confirmation before cancelling an eligible attempt.
* Once the workspace is ready, use **Sign in** to continue. A Private Cloud
  quote has its own receipt. Keep the support reference for follow-up.

## Device pairing (#4638)

Settings → Security can start a short-lived device-pairing request for signing
in another browser or for the Free AI browser extension. The QR payload
contains only an opaque, single-use handle; the database stores SHA-256 hashes
of the handle and of issued session tokens, so requests survive restarts and
work across replicas without keeping plaintext credentials at rest.

The suite starts a request with `POST /api/auth/pair/start`. Opening a QR link
prefills the confirmation form but never signs in by itself: the person must
submit `POST /api/auth/pair/claim`, and `POST /api/auth/pair/deny` cancels the
request from that screen. `GET /api/auth/pair/status` returns only request
metadata, never the raw code. Expiry, denial, cancellation, wrong-purpose use
and replay are rejected, and each user has at most one pending request per
purpose. The existing text pairing code remains available for older browser
extensions.

If Settings reports that a code is no longer active, check the other device to
confirm whether sign-in finished. Leaving Security clears the displayed code.
The Security card also lists active paired devices from
`GET /api/auth/pair/devices` and can revoke one with
`POST /api/auth/pair/devices/:id/revoke`. Revoking a Free AI grant also sends
the extension an unlink control frame, and `/ws/free-router` refuses a revoked
or expired paired-device token on connect and on subsequent frames. A login
from another device sets only the HttpOnly session cookie; no token is written
to Settings storage or the URL.

### Free AI browser pairing

Pairing is scoped to the Free AI relay and is retained by the server for the
short device-request lifetime. The settings page displays the QR and short
code, status announcements, and the current device result without exposing a
session token. The one-time handle and the issued grant token are stored only
as hashes in PostgreSQL, and the paired device appears in the Security device
list until disconnected or revoked.

## Sign in with Google or Microsoft

When a platform superadmin enables Google or Microsoft in Cloud **Authentication → Identity providers**, the login app shows the matching **Continue with Google** or **Continue with Microsoft** button above the password form. Disabled, incomplete or secret-less providers are omitted from the login page and their start URL returns a provider-unavailable error without redirecting.

The browser is sent through the provider with a signed, single-use state, nonce and PKCE challenge. The callback verifies the browser-binding cookie, issuer, audience, nonce, signature through cached provider keys, verified email and any allowed domain and Microsoft tenant rules. Only a verified provider email that matches one existing active General Bots account can sign in or link that account; unverified, mismatched, disabled or conflicting identities are denied with a clear message and never receive a session.

Provider identities persist across logins, existing organization, branch and role rules are resolved from the linked account, and the resulting session uses the same Cloud cookie and Cloud↔Suite handoff as password sign-in. Sign-in cancellation, expiry or any failed validation returns to the login page with an error and no session. Client secrets stay in Vault and are never returned to the browser.

## Cloud sign-in with a verified email

Use your verified email address and Directory password to sign in to Cloud,
even when your Directory username differs from your email address. When
Directory returns one exact verified match, Cloud checks the password against
that account. A rejected password ends the attempt. If the address does not
identify a unique verified account, Cloud keeps the existing login-name check.

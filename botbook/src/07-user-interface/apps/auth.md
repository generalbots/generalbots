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
in another browser or for the Free AI browser extension. Device pairing is
durable and server-backed: requests, paired devices and scoped tokens live in
PostgreSQL, and pairing codes and bearer tokens are stored only as SHA-256
digests. Requests expire after ten minutes and each code is single-use with
explicit `pending`, `approved`, `denied`, `cancelled`, `claimed` and `expired`
states. Requests survive restarts and work across replicas without keeping
plaintext credentials at rest.

The suite starts an owner-approved request with `POST /api/auth/pair/start`
(or `POST /api/ai-accounts/free/connect` for Free AI). The response contains
the one-time code and QR payload only once; later `GET /api/auth/pair/status`
polls return request metadata and status without persisting or re-displaying
the plaintext code. Device metadata (name, platform, user agent and address) is
recorded with the request and paired-device grant.

Opening a QR link prefills the confirmation form but never signs in by itself:
the person must submit `POST /api/auth/pair/claim`, which validates the typed
12-character code, consumes the approved request once, creates a paired-device
grant and sets an HttpOnly, device-scoped login cookie. Denied, cancelled,
unapproved, expired, wrong-purpose and replayed claims are rejected. The
existing text pairing code remains available for older browser extensions.
`POST /api/auth/pair/deny` cancels the request from that confirmation screen.

An authenticated owner can explicitly transition a request with
`POST /api/auth/pair/approve`, `POST /api/auth/pair/deny` or
`POST /api/auth/pair/cancel`; these actions require the normal session
authentication and CSRF protection plus a same-origin Origin/Referer check.
`GET /api/auth/devices` (also reachable as `GET /api/auth/pair/devices`) lists
paired devices, including revoked state, and
`POST /api/auth/devices/:device_id/revoke` revokes one device and every token it
owns. Login device tokens are revocable through that grant and are checked on
every auth resolution path, so a cached session cannot outlive revocation.
Revocation is also enforced by `/ws/free-router`, including periodic
revalidation of an open socket.

If Settings reports that a code is no longer active, check the other device to
confirm whether sign-in finished. Leaving Security clears the displayed code;
the Settings page can also cancel its pending request explicitly. Revoking a
Free AI grant also sends the extension an unlink control frame. A login from
another device sets only the HttpOnly session cookie; no token is written to
Settings storage or the URL.

### Free AI browser pairing

The browser extension posts its one-time code to
`POST /api/ai-accounts/free/pair` and receives a Free AI **relay-scoped**
access token, a rotating single-use refresh token and a paired-device grant; it
does not receive a full suite session token. `POST /api/ai-accounts/free/pair/refresh`
rotates the refresh token into a new access/refresh pair. The extension
refreshes expiring tokens before connecting and clears its linked state when
the server reports that the device was revoked. `/ws/free-router` accepts only
active, unrevoked Free AI device grants and closes the socket when the device
or token is revoked or expired. Expired requests and tokens are marked during
opportunistic cleanup and by a periodic server task. The settings page displays
the QR and short code, status announcements, and the current device result
without exposing a session token; the paired device appears in the Security
device list until disconnected or revoked.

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

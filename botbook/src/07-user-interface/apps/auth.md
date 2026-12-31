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

The signed-in General Bots suite can start a short-lived device-pairing
request for the Free AI browser connection. The QR payload contains only an
opaque, single-use handle. The login app shows the requesting device and
purpose, requires explicit approval, and supports manual code entry as a
fallback. Tokens are never written to the settings page or encoded in the QR.

The suite starts a request with `POST /api/auth/pair/start`. A signed-in login
page approves it with `POST /api/auth/pair/claim`; expiry, cancellation and
replay are rejected. The existing text pairing code remains available for
older browser extensions.

If Settings reports that a code is no longer active, check the other device to confirm whether sign-in finished. Leaving Security clears the displayed code.

### Free AI browser pairing

Pairing is scoped to the Free AI relay and is retained by the server for the
short device-request lifetime. The settings page displays the QR and short
code, status announcements, and the current device result without exposing a
session token.

## Cloud sign-in with a verified email

Use your verified email address and Directory password to sign in to Cloud,
even when your Directory username differs from your email address. When
Directory returns one exact verified match, Cloud checks the password against
that account. A rejected password ends the attempt. If the address does not
identify a unique verified account, Cloud keeps the existing login-name check.

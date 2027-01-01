# Cloud and Login components

The [first-bot guide](../07-user-interface/apps/cloud.md) describes the
account and workspace steps.

Cloud serves the Store and Dashboard pages. Login serves sign-in and signup.
The UI routers serve the bundled HTMX runtime, identity styles and local
fonts. They forward approved Cloud fragment paths to the application server,
which checks the session and permissions. A protected fragment can return a
sign-in requirement even when its surrounding page loads successfully.

Public offer and template fragments are read-only and anonymous. Signup
status is bound to the browser's signup resume cookie, and protected Home
fragments require an authenticated session. The UI routers allow only the
registered fragment paths and reject other `/cloud/partials/*` paths. The
shared text-size asset, identity stylesheets, fonts and Assistant host CSS
come from the same local asset registry; a missing asset path means the UI and
gateway versions differ.

## Route matrix

The UI routers and the application server share one contract. Logged-in pages
and fragments are personalized, so replies carry `Cache-Control: no-store`;
anonymous assets and public fragments never return a full HTML document.
Embedded and filesystem builds resolve the same allowlisted asset paths from
the same local UI tree.

| Route | Cloud origin | Login origin | Suite origin | Owner |
|---|---|---|---|---|
| `GET /suite/js/vendor/htmx.min.js` | 200 `text/javascript` | 200 `text/javascript; charset=utf-8` | 200 `text/javascript; charset=utf-8` | botui asset allowlist |
| `GET /suite/identity/fonts.css` | 200 `text/css` | 200 `text/css; charset=utf-8` | 200 `text/css; charset=utf-8` | botui asset allowlist |
| `GET /suite/identity/fonts/geist-latin-wght-normal.woff2` | 200 `font/woff2` | 200 `font/woff2` | 200 `font/woff2` | botui asset allowlist |
| `GET /suite/assistant/assistant-shell.css` | 200 `text/css` | 200 `text/css; charset=utf-8` | 200 `text/css; charset=utf-8` | botui asset allowlist |
| `GET /cloud/partials/offers` | 200 `text/html; charset=utf-8`, `no-store` | 200 `text/html; charset=utf-8`, `no-store` | 200 `text/html; charset=utf-8`, `no-store` | botcloud public fragment |
| `GET /cloud/partials/signup/status` | 401/200 `text/html; charset=utf-8`, `no-store` | 401/200 `text/html; charset=utf-8`, `no-store` | 401/200 `text/html; charset=utf-8`, `no-store` | botcloud resume-cookie fragment |
| `GET /cloud/partials/home/bots` (anonymous) | 401 `application/json` | 401 `application/json` | 401 `application/json` | botcloud protected fragment |
| `GET /cloud/partials/home/bots` (signed in) | 200 `text/html; charset=utf-8`, `no-store`, `Vary: Cookie` | same | same | botcloud protected fragment |
| `GET /cloud/partials/admin/eligible-organizations` (non-superadmin) | 403 `text/html; charset=utf-8`, `no-store` | 403 `text/html; charset=utf-8`, `no-store` | 403 `text/html; charset=utf-8`, `no-store` | botcloud superadmin fragment |
| `GET /cloud/partials/admin/eligible-organizations` (superadmin) | 200 `text/html; charset=utf-8`, `no-store`, `Vary: Cookie` | same | same | botcloud superadmin fragment |
| `POST /cloud/partials/bots/create` (anonymous) | 401 `application/json` | 401 `application/json` | 401 `application/json` | botcloud protected write |
| `GET /cloud/partials/uat-unknown` | 404 without `Content-Type` | 404 without `Content-Type` | 404 without `Content-Type` | botui fragment policy |

The Cloud, Login and Suite routers proxy only allowlisted fragment paths and
verbs: `GET`/`HEAD`, plus `POST` solely for `/cloud/partials/bots/create`. Any
other write answers 405 before reaching the application server. Login and Cloud
legacy redirects (`/cloud/signup`, `/signup`, `/login`) keep only validated
public `provider`, `offer`, `plan`, `template`, `locale`, continuation and
relative-return parameters; credentials and private fields are dropped.

The Directory checks account credentials. The application database records
organization membership, branch scope and bot identity. Drive owns the bot’s
workspace files. A rendered page alone does not confirm membership or file
provisioning.

When diagnosing an unavailable dashboard, check the page response first,
then the fragment request and its content type. A connection reset occurs
before an HTTP response. An authentication response calls for sign-in, and a
missing fragment path calls for checking the UI and gateway route versions.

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

The Directory checks account credentials. The application database records
organization membership, branch scope and bot identity. Drive owns the bot’s
workspace files. A rendered page alone does not confirm membership or file
provisioning.

When diagnosing an unavailable dashboard, check the page response first,
then the fragment request and its content type. A connection reset occurs
before an HTTP response. An authentication response calls for sign-in, and a
missing fragment path calls for checking the UI and gateway route versions.

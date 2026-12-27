# Plugins 🟡 PREVIEW

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/plugins-screen.svg" alt="Plugins Interface Screen" width="960" height="600"></div></figure>

> **Preview application.** Usable today, not yet part of the supported surface.

Plugins installs a signed manifest that adds tools and channels to a bot. The
screen is a manager, not an editor: upload a manifest, see what is installed,
enable or disable it, and remove it.

## What it does

| Capability | Detail |
|---|---|
| **List installed manifests** | Cards with name, version, description, auth type and exposed functions, read from the server's plugin prefix in Drive |
| **Upload** | Uploads a JSON manifest to `/api/ui/plugins/upload` (with the same-origin CSRF header) after a preview of the requested changes |
| **Capability drawer** | Details opens a panel with detected runtime support, installation (signature verified), installed version, activation status, permissions and exposed functions |
| **Enable / disable** | Toggles the manifest and saves it back through the server-owned plugin path |
| **Remove** | Deletes the manifest from the plugin prefix |
| **Empty state** | Explains that a plugin adds tools and channels, with an upload action |

## Installation is not activation

The upload button opens a preview, not an install: the manifest is validated
locally, then the panel shows the manifest version, the currently installed
version (or "Not installed"), permissions and exposed functions. Installation
runs only from the preview's **Install plugin** button, and the browser reports
success only when the server response marks the upload as installed and the
plugin card is present. A rejected manifest, an unreadable response or a
signing failure is reported as a failure; nothing is labelled installed.

Activation is a separate state. The card and the capability drawer report the
installed version, that the signature was verified, and whether the plugin is
enabled; runtime registration is reported separately because a manifest can be
installed and signed without being reachable by `PLUGIN_CALL` in this process.

When `GB_PLUGIN_SIGNING_KEY` is not configured, the list carries the signing
banner, the upload control is disabled, reload is refused with an explicit
signing error, and the module refuses a file even if the picker is triggered.
No manifest is accepted and no install is claimed in that state.

The standalone page sends the CSRF header (`X-CSRF-Token` from the signed
cookie or `GBSecurity`) on HTMX reload/toggle/remove requests and on the upload
fetch, so write actions reach the administrator-only handlers instead of
failing with 403 before routing.

Load and write failures are honest and localized: 401/403 render an
administrator-permission state, 429 renders a rate-limit state, 404/501 render
the unsupported state, other failures render a load-failed state, and rejected
uploads keep the installed capabilities visible while showing the server's
localized error summary plus technical detail. Remove asks for confirmation in
the current locale.

## Verification happens before the list

A manifest carries a signature, and the loader verifies it against the
configured plugin key before the entry is returned; a manifest whose signature
does not cover the canonical content (including `enabled`) is not loaded. The
manifest name is also reduced to a strict slug before the server builds a Drive
object key, so a name such as `../start` cannot write or delete outside the
plugin prefix.

## Sample fixture and seeding

The app ships deterministic fixtures under
`botserver/crates/botdesigner/fixtures/plugins/`:

- `sample_enabled_4766.json` — signed `sample-crm` manifest, enabled, with one
  read-only lookup function.
- `sample_disabled_4766.json` — signed `sample-notes` manifest, disabled, for
  the enable/disable flow.
- `invalid_signature_4766.json` — deliberately invalid signature; the loader
  must reject it and it must never appear as installed.
- `seed_plugins_4766.json` — fixture metadata, test key and allowlist host.

The committed fixtures use a deterministic **test-only** signing key
(`GB_PLUGIN_SIGNING_KEY=746573742d7369676e696e672d6b6579`, the hex of
`test-signing-key`) and allowlist host `api.example.com`
(`GB_PLUGIN_ALLOWED_HOSTS=api.example.com`). Never use that test key in
production; a production server needs its own key and allowlist.

Seeding is idempotent and scoped to the server-owned Drive bucket supplied by
the caller: an administrator can call `POST /api/ui/plugins/sample` (CSRF
protected) or code can call
`botdesigner::plugin_manifest::seed::seed_sample_plugins`. It writes only
objects missing from the `plugins/` prefix, so a rerun does not duplicate rows
or reset an operator's enable/disable/removal decision, and different buckets
(sample tenant/branch scopes) stay independent. Valid fixtures are re-signed
when the caller uses another signing key; the invalid-signature fixture always
stays invalid. The handler fails closed with 403 when no signing key is set.

## Routes

`GET /api/ui/plugins` renders the list, `POST /api/ui/plugins/:id/toggle`
changes state, `DELETE /api/ui/plugins/:id` removes one,
`POST /api/ui/plugins/upload` accepts a manifest file,
`POST /api/ui/plugins/reload` re-discovers signed manifests, and
`POST /api/ui/plugins/sample` seeds the deterministic sample fixtures.
Every route is administrator-only; write requests need the CSRF header. The
generated family table is
[API / ui](../../08-rest-api-tools/generated/api-ui.md).

## Opening it

Plugins is a **preview** application. Turn on the **Preview** switch in the left
sidebar, then open **Plugins** from the app menu.

## Limits

- A manifest only takes effect when the signed plugin feature is present in the
  build and its tools are enabled.
- The manager does not author manifests: upload a JSON file in the documented
  format. The server signs every accepted upload with `GB_PLUGIN_SIGNING_KEY`
  and refuses the upload and reload when that key is unset.
- The sample fixtures are demo/test data only; production needs its own signing
  key and host allowlist (`GB_PLUGIN_SIGNING_KEY`, `GB_PLUGIN_ALLOWED_HOSTS`).
- Only manifests under the server's plugin prefix in the server-owned bucket
  are listed.

## See Also

- [Dynamic plugin manifest](../../02-architecture-packages/dynamic-plugin-manifest.md) - The manifest format
- [Integrations](./integrations.md) - Connector catalog
- [Apps overview](./) - Stability classification for the whole suite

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
| **Upload** | Uploads a JSON manifest to `/api/ui/plugins/upload` after a preview of the requested changes |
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
After a file read or manifest validation failure, the picker resets so the same
file can be selected again after correction.
The preview rejects function entries without a name, HTTP method, path and
parameter list, and permission entries that are not non-empty names.

Activation is a separate state. The card and the capability drawer report the
installed version, that the signature was verified, and whether the plugin is
enabled; runtime registration is reported separately because a manifest can be
installed and signed without being reachable by `PLUGIN_CALL` in this process.

When `GB_PLUGIN_SIGNING_KEY` is not configured, the list carries the signing
banner, the upload control is disabled, and the module refuses a file even if
the picker is triggered. No manifest is accepted and no install is claimed in
that state.

## Verification happens before the list

A manifest carries a signature, and the loader verifies it against the
configured plugin key before the entry is returned; a manifest whose signature
does not cover the canonical content (including `enabled`) is not loaded. The
manifest name is also reduced to a strict slug before the server builds a Drive
object key, so a name such as `../start` cannot write or delete outside the
plugin prefix.

## Routes

`GET /api/ui/plugins` renders the list, `POST /api/ui/plugins/:id/toggle`
changes state, `DELETE /api/ui/plugins/:id` removes one, and
`POST /api/ui/plugins/upload` accepts a manifest file. The generated family
table is [API / ui](../../08-rest-api-tools/generated/api-ui.md).

## Opening it

Plugins is a **preview** application. Turn on the **Preview** switch in the left
sidebar, then open **Plugins** from the app menu.

## Limits

- A manifest only takes effect when the signed plugin feature is present in the
  build and its tools are enabled.
- The manager does not author manifests: upload a JSON file in the documented
  format. The server signs every accepted upload with `GB_PLUGIN_SIGNING_KEY`
  and refuses the upload when that key is unset.
- Only manifests under the server's plugin prefix are listed.

## See Also

- [Dynamic plugin manifest](../../02-architecture-packages/dynamic-plugin-manifest.md) - The manifest format
- [Integrations](./integrations.md) - Connector catalog
- [Apps overview](./) - Stability classification for the whole suite

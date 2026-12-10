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
| **Upload** | Uploads a JSON manifest to `/api/ui/plugins/upload` |
| **Enable / disable** | Toggles the manifest and saves it back through the server-owned plugin path |
| **Remove** | Deletes the manifest from the plugin prefix |
| **Empty state** | Explains that a plugin adds tools and channels, with an upload action |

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
- The manager does not author or sign manifests; produce them with the
  documented manifest format.
- Only manifests under the server's plugin prefix are listed.

## See Also

- [Dynamic plugin manifest](../../02-architecture-packages/dynamic-plugin-manifest.md) - The manifest format
- [Integrations](./integrations.md) - Connector catalog
- [Apps overview](./) - Stability classification for the whole suite

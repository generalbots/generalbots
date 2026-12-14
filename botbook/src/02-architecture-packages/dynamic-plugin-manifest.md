# Dynamic Plugin Manifest Engine 🟡 BETA

> **Runtime-discoverable integration plugins**

## Overview

The Dynamic Plugin Manifest Engine enables bots to dynamically load and execute manifests of native, custom, and partner integration plugins. Plugins are defined as JSON/YAML manifest files stored in OtterIO Drive buckets (`{bot}.gbai/{bot}.gbplugins/`) and are hot-reloaded by DriveMonitor on change.

## Architecture

```
OtterIO Drive
  └── {bot}.gbai/
      └── {bot}.gbplugins/
          └── plugin-name/
              ├── manifest.json    # PluginManifest definition
              ├── functions/       # Exposed functions (Rhai scripts)
              └── assets/          # Static assets
```

## Plugin Manifest Schema

| Field | Type | Description |
|-------|------|-------------|
| `id` | UUID | Unique identifier |
| `name` | String | Display name |
| `version` | String | SemVer version |
| `base_url` | String | Base URL for API calls |
| `permissions` | Vec\<String\> | Required permission scopes |
| `authentication` | AuthType | API key, OAuth2, or none |
| `functions` | Vec\<ExposedFunction\> | Callable BASIC functions |

## CRUD REST API

| Method | Endpoint | Description |
|--------|----------|-------------|
| POST | `/api/plugins` | Create plugin manifest |
| GET | `/api/plugins` | List all plugins |
| GET | `/api/plugins/{id}` | Get plugin details |
| PUT | `/api/plugins/{id}` | Update plugin manifest |
| DELETE | `/api/plugins/{id}` | Delete plugin |
| PATCH | `/api/plugins/{id}/permissions` | Grant/revoke permissions |

## Rhai BASIC Integration

Once a signed plugin manifest is registered, its functions become callable from BASIC scripts. The runtime:

1. Resolves the function name against the installed plugin registry
2. Resolves auth fields from Vault at `auth_vault_path` via `botcoresecrets`
3. Injects authorization headers
4. Executes the HTTPS request via `reqwest` with redirects disabled
5. Returns the response to the BASIC script

## Security

The registry is initialized empty at boot. A manifest must pass every gate before `PLUGIN_CALL` can reach it.

- Manifests require an HMAC-SHA256 signature over their canonical JSON. The key is a server-side secret configured through `GB_PLUGIN_SIGNING_KEY`; an unset key rejects every manifest.
- `base_url` must use HTTPS and its host must appear in `GB_PLUGIN_ALLOWED_HOSTS`.
- Credentials are resolved at call time from Vault at `auth_vault_path` (fields `key`, `token`, `username`, `password`); no manifest field holds a secret value.
- `PLUGIN_CALL` additionally requires the `plugin:call` permission, a `bot_id` matching the calling session, and a manifest path contained in the work directory (`GB_WORK_PATH` / `WORK_PATH`).
- Network errors return `PluginError`, never panic.

## Configuration

Enabled automatically when the `designer` feature flag is active. No additional configuration required.

### Local/dev signing key

The Plugin Manager (`/suite/plugins`, `GET /api/ui/plugins`) signs every
manifest it uploads with `GB_PLUGIN_SIGNING_KEY`; the same key must be present
when `botserver` starts, or the registry rejects every manifest. Generate a key
locally instead of inventing one by hand:

```bash
./scripts/gen-plugin-signing-key.sh
export GB_PLUGIN_SIGNING_KEY=$(cat /tmp/gb-plugin-signing-key)
```

The script writes the hex key to `/tmp/gb-plugin-signing-key` with mode 600 and
prints the export line. Pass `--stdout` to print without writing a file. The key
is a server secret: never commit it, never place it in the repository, and keep
it in the environment or a secrets manager in every deployed environment.

When the key is unset, the manager shows a "Plugin signing is not configured"
banner with the two commands above, disables enable/disable, and refuses uploads
with the same explanation. This is deliberate: an unsigned manifest is never
loaded.

### Runtime usage and audit

Installing a manifest does not prove it is used. `PLUGIN_CALL` records every
attempt in the in-process `PluginUsage` registry: which bot, which exposed
function, when, and the last error. Each Plugin Manager card shows:

- **used** — calls since this server started, with the bots and functions that
  reached the plugin and the last error, if any;
- **unused** — registered and signed, but no call since the process started;
- **unknown** — not registered in this process, so no usage claim is possible.

The manager also records install, enable, disable, remove and denied operations
in a bounded in-process audit list ("Recent operations"). Both the usage
counters and the audit list reset when `botserver` restarts.

Uninstall deletes the manifest object from the bot bucket (`plugins/<name>.json`)
through the Drive repository, so the next list no longer shows the plugin.
Enable/disable re-signs the manifest after flipping `enabled`, because that flag
is covered by the signature.

At boot, `botcorepkg::plugin::discover_from_drive` scans the same `plugins/`
prefix for manifests in the **runtime** schema (`authentication` and
`functions[].method/path`) and registers each one that passes the signature,
host, bot-scope and work-dir gates. Manifests written by this manager use the
designer schema (`auth_type`, `functions[].params`), which the runtime cannot
execute directly. Install and reload adapt that schema in memory
(`botdesigner::plugin_manifest::adapter`): the bot scope comes from the
server-owned default bot, the source path is the `plugins/<name>.json` key,
`auth_type` maps to `authentication`, and each function gets an explicit
`method`/`path` or the validated defaults `POST /functions/<name>`. The derived
runtime manifest is re-signed with `GB_PLUGIN_SIGNING_KEY`, so a designer
upload becomes callable without a second file and without bypassing any gate.
Authenticated designer manifests still require `auth_vault_path`.

The **Reload** action (`POST /api/ui/plugins/reload`) re-runs the same scan
through `discover_from_loader` with the adapter, so a designer manifest that
arrived out of band becomes reachable too. Without a signing key or a
resolvable bot scope the adapter cannot re-sign or scope anything, so reload
falls back to the runtime-only scan (zero designer registrations). The listing
itself is always read fresh from Drive. Removing a plugin deletes
`plugins/<name>.json` and calls `PluginRegistry::unregister`, so `PLUGIN_CALL`
stops resolving it in the same process instead of keeping the manifest until
the next boot.

A refused operation answers with an HTTP error, not a `200`: an upload without
a signing key is `403`, a malformed or unsafe upload is `400`, an unsafe
toggle/remove is `400`, a Drive read/write failure is `502`, and a reload on a
build without a plugin registry is `501`. The response body is still the same
`#plugin-list` fragment, so the HTMX contract is unchanged and the workflow
module applies the fragment while it shows the server's notice.


# Dynamic Plugin Manifest Engine 🟡 BETA

The designer crate loads signed plugin manifests from Drive and exposes their functions to BASIC through `PLUGIN_CALL` and `PLUGIN_LIST`.

## Source map

| Concern | File |
|---|---|
| Manifest schema | `botserver/crates/botdesigner/src/plugin_manifest/mod.rs` |
| HTTP fragments | `botserver/crates/botdesigner/src/plugin_manifest/handlers.rs` |
| BASIC keywords | `botserver/crates/botbasic_system/src/keywords/plugin_call.rs` |
| Global registry | `botserver/crates/botcorepkg/src/plugin.rs` |

## Manifest fields

`PluginManifest` carries `id` (UUID), `name`, `version`, `description`, `base_url`, `permissions`, `auth_type`, `auth_vault_path`, `functions`, `enabled` and `signature`. `AuthType` is one of `none`, `api_key`, `bearer` or `basic`. Each `ExposedFunction` declares a name, description, parameters and a return type.

## Call flow

```
manifest in Drive → signature + host + bot-scope + work-dir + permission gates → Vault credential → HTTPS call → BASIC value
```

The registry starts empty at boot. An installed manifest must have a valid HMAC-SHA256 signature over its canonical JSON; an `enabled` change without re-signing cannot activate a plugin. The request timeout is 15 seconds and failures return `PluginError` text rather than panicking.

## Routes

Registered in `configure_plugin_routes()`:

| Method | Path | Purpose |
|---|---|---|
| GET | `/api/ui/plugins` | Plugin list fragment. |
| POST | `/api/ui/plugins/upload` | Upload a manifest. |
| POST | `/api/ui/plugins/:id/toggle` | Toggle `enabled`. |
| DELETE | `/api/ui/plugins/:id` | Remove a plugin. |
| GET | `/suite/plugins` | Designer page. |

## Limits

| Claim | Status |
|---|---|
| `/api/plugins` CRUD | Not registered; the routes above are the ones in code. |
| Secrets in a manifest | Never; credentials are resolved from Vault at call time. |
| Redirects | The keyword delegates strict URL validation before calling; do not claim HTTP redirect behaviour from prose. |
| Availability | Requires the `designer` feature; do not document it as always on. |

## Related

- [Module Structure](./crates.md) — where `botdesigner` and `botcorepkg` sit.
- [Creating Custom Keywords](./custom-keywords.md) — how `PLUGIN_CALL` is registered.
- [Service Layer](./services.md) — how a feature crate is mounted.

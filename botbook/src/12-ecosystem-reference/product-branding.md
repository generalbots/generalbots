# Product branding and app visibility

The server reads the product profile from `.product`. `GET /api/product` returns the effective product settings for the running build.

## Branding

| Key | Controls |
|---|---|
| `name` | Product name |
| `theme` | Default theme |
| `logo`, `favicon` | Logo and browser icon |
| `primary_color` | Primary interface color |
| `docs_url` | Documentation link |
| `copyright` | Copyright text |

## App visibility

| Field | Meaning |
|---|---|
| `compiled_features` | Features present in the binary. See [Cargo feature profiles](../02-architecture-packages/cargo-features.md). |
| `apps` | Effective set of enabled apps |
| `hidden_apps` | Apps hidden from the launcher |
| `suite_default_app` | Initial suite app |

### preview_apps

The profile lists preview apps separately from enabled apps. Adding an app to `preview_apps` alone does not enable it. Check [support by build](../07-user-interface/app-support-matrix.md) before changing the profile.

## Example profile

```ini
name=My Custom Bot
apps=chat,drive,tasks
theme=dark
```

The parser and profile tests are in `botserver/crates/botcore/src/product/mod.rs`. The response fields are assembled in `get_product_name.rs` in the same directory.

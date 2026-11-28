# Cargo Feature Map 🟡 BETA

This page lists the feature keys that actually appear in `botserver/Cargo.toml`; a feature with no manifest entry does not exist.

![Developer guide map](../assets/guides/dev-map.svg)

## Overview

The default build enables `all-apps`. Lean builds opt in explicitly with `--no-default-features --features <keys>`.

| Category | Keys |
|---|---|
| Profiles | `default`, `all-apps`, `minimal`, `lightweight`, `full`, `chat-drive` |
| Security | `no-security`, `directory`, `rbac`, `consent`, `security` (product flag) |
| Core infrastructure | `scripting`, `automation`, `drive`, `cache`, `crawler`, `external_sync` |
| Communication | `chat`, `people`, `mail`, `digest`, `meet`, `social`, `marketing`, `whatsapp`, `telegram`, `instagram`, `msteams` |
| Productivity | `calendar`, `tasks`, `project`, `plan`, `goals`, `workspaces`, `tickets`, `billing` |
| Documents | `kb-extraction`, `docs`, `sheet`, `slides`, `paper` |
| Media | `video`, `player`, `canvas` |
| Learning & research | `learn`, `research`, `web-search`, `sources` |
| AI OS | `agent-vm`, `automations`, `marketplace`, `connectors`, `browser-policy`, `memory-os`, `channel-bindings` |
| Analytics | `analytics`, `dashboards`, `monitoring` |
| Development | `designer`, `editor`, `database`, `git` |

## Build Profiles

| Command | Result |
|---|---|
| `cargo build -p botserver` | Default: every application compiled. |
| `cargo build -p botserver --no-default-features --features chat-drive` | Chat, Drive, office workbench and integrations. |
| `cargo build -p botserver --no-default-features --features minimal` | Chat only. |

## Runtime Configuration

Compiled features are a ceiling. The `.product` file decides which of them appear in the launcher, and `/api/product` is the endpoint the UI reads.

## Checking Compiled Features

Inspect the build command and the `/api/product` response. Do not infer availability from an app's presence in `botui/ui/suite/`.

## Limits

- Keys without a manifest entry are not features; no tuner or gate exists unless code reads it.
- The product profile cannot expose an app that was not compiled.
- This map is derived from the manifest; a stale key here is a documentation defect.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## See Also

- [Building from Source](../02-architecture-packages/building.md)
- [Cargo Tools Reference](../02-architecture-packages/cargo-tools.md)
- [Feature Editions](./editions.md)

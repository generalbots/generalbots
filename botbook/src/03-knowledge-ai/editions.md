# Feature Editions 🟡 BETA

Compilation profiles are Cargo feature sets in `botserver/Cargo.toml`; UI visibility is a separate decision made by the product profile.

![Developer guide map](../assets/guides/dev-map.svg)

## Bundles that exist

| Profile | Features (from `botserver/Cargo.toml`) |
|---|---|
| `default` | `all-apps` plus `botcore/default` |
| `minimal` | `chat` |
| `lightweight` | `chat`, `tasks`, `people` |
| `full` | `chat`, `people`, `mail`, `tasks`, `calendar`, `drive`, `docs`, `llm`, `cache`, `compliance`, `tax` |
| `chat-drive` | chat, drive, agent VM, LLM, vector DB, database, office workbench, integrations, automation and cache |

## Bundles that do not exist

There is no separate "enterprise edition" Cargo feature and no "community edition" feature. Names such as `communications`, `productivity` or `analytics_suite` are not feature keys in the current manifest.

## Individual features

| Group | Example keys |
|---|---|
| Core infrastructure | `scripting`, `automation`, `drive`, `cache`, `directory`, `rbac`, `crawler` |
| Apps | `chat`, `mail`, `sheet`, `docs`, `slides`, `project`, `designer`, `meet`, `social` |
| AI OS | `agent-vm`, `automations`, `consent`, `memory-os`, `connectors` |
| Channels | `whatsapp`, `telegram`, `instagram`, `msteams` |

## Composing a custom build

Build with explicit features, for example `cargo build -p botserver --no-default-features --features chat-drive`. The `.product` file then decides which compiled apps appear in the launcher.

## Verifying a profile

Inspect the compiled feature set and the `/api/product` response: the latter reports the apps the UI will show, which can be a subset of what was compiled.

## Limits

- Feature flags control compilation, not runtime visibility.
- A hidden app may still be compiled; a compiled app may still be hidden by the product profile.
- App availability must be checked against the registry, not inferred from a bundle name.

## Related

- [Module Structure](../02-architecture-packages/crates.md) - The workspace crates
- [Building from Source](../02-architecture-packages/building.md) - Build commands
- [Cargo Feature Map](./feature-map.md) - Full key list

# Core Features 🟡 BETA

This page maps the platform's shipped capabilities to the crate or configuration key that implements each one; for the full feature matrix, see [Feature Reference](./README.md).

![Developer guide map](../assets/guides/dev-map.svg)

## Capability map

| Capability | Owner |
|---|---|
| Channels | `botchannels` and per-channel crates |
| Scripting | `botbasic_*` and local keywords |
| Retrieval | `botserver/src/core/bot/kb_context/` |
| Vectors | `botqdrant` |
| Tasks | `botautomation`, `botautotask` |
| Integrations | `botintegrations` |

## Multi-Channel Communication

`botchannels`, `botwhatsapp`, `bottelegram`, `botinstagram` and `botmsteams` provide channel adapters. See [Multi-Channel Support](./channels.md) and the [channels chapter](../06-channels/README.md).

## Authentication & Sessions

`botsecurity`, `botsecurity-auth` and `botcore` own identity, roles and sessions. A WebSocket handshake resolves the user before any per-user lookup runs.

## BASIC Scripting

`botbasic_core`, `botbasic_compiler`, `botbasic_ai`, `botbasic_data` and `botbasic_comms` implement the language; local keywords live in `botserver/src/basic/keywords/`. See the [BASIC Reference](../04-basic-scripting/README.md).

## LLM Integration

`botllm` and the provider factory build a model from bot configuration; retrieval is in `botserver/src/core/bot/kb_context/`. See [AI and LLM](./ai-llm.md).

## Knowledge Base

`.gbkb` folders are indexed into tenant-scoped Qdrant collections by `botqdrant`; retrieval is mode-driven. See [Knowledge Base](./knowledge-base.md).

## Storage

### Object Storage (S3-Compatible)

Drive uses OtterIO buckets: `{org}.gborg` contains workspaces, and bot prefixes live inside a workspace.

### File Monitoring

`botserver/src/main_module/drive_monitors/` scans buckets, materialises bots and recompiles changed scripts. See [Drive Monitor](./drive-monitor.md).

## Database

Diesel and `botschema` own the schema; migrations are the only way to change it.

## Automation

`botautomation` and `botautotask` implement scheduled and AI-generated work. See [Automation](./automation.md).

## Security

`botsecurity-protection` and `botsecurity-crypto` provide guards, redaction and encryption; credentials are loaded from Vault.

## Optional Components

Feature gates in `botserver/Cargo.toml` decide which crates compile. See [Feature Editions](./editions.md).

## Extensibility

`botintegrations` registers provider adapters; only actions backed by an adapter can execute.

## Limits

- A capability without a compiled crate or a registered adapter is not shipped, even if a page mentions it.
- Feature flags decide compilation; the product profile decides UI visibility.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## See Also

- [Feature Reference](./README.md) - Complete feature matrix
- [AI and LLM](./ai-llm.md) - AI integration details
- [Automation](./automation.md) - Scheduling and triggers

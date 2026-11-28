# Platform Capabilities 🟡 BETA

This page describes what the shipped platform does, so comparisons start from verified mechanisms rather than marketing labels.

![Developer guide map](../assets/guides/dev-map.svg)

## Core Differentiators

### Self-Hosted & Open Source

The server is `botserver` in Rust, built with Axum and Diesel. Deployment uses Incus containers; the component versions live in `botserver/3rdparty.toml`.

### Customization & Extensibility

`botbasic_*` crates implement the BASIC dialect, and `botintegrations` registers provider adapters. Only actions with a registered adapter can execute.

### Knowledge Base & RAG

Documents are indexed as whole-file records into tenant-scoped Qdrant collections. Six `rag-mode` strategies are implemented; see [Retrieval and RAG](./hybrid-search.md).

### Multi-Channel Deployment

Channel crates normalise web, WhatsApp, Telegram, Instagram and Teams traffic into one session pipeline. See [Multi-Channel Support](./channels.md).

### Database & Integration

`botschema` owns the Diesel schema; migrations are the only way to change it. Integrations store credentials in Vault and redact outcomes.

### AI Capabilities

`botllm` builds a provider from bot configuration; retrieval context is injected into the system message before the model call.

## Automation Power

Scheduled jobs (`SET SCHEDULE`), event handlers (`ON` keywords) and AI-generated tasks (`botautotask`) share the same executed-script model.

## When General Bots Excels

| Need | Mechanism |
|---|---|
| Data stays in the organisation | Self-hosted services and Vault credentials |
| Scriptable behaviour | BASIC keywords and tool scripts |
| Grounded answers | Tenant-scoped retrieval with payload and ACL checks |
| Multiple chat transports | Channel adapters over one session model |

## Deployment Options

| Option | Reference |
|---|---|
| Local development build | [Building from Source](../02-architecture-packages/building.md) |
| Container deployment | [Configuration](../10-configuration-deployment/README.md) |

## Summary

The platform is a self-hosted bot server with a scriptable runtime, scoped retrieval and pluggable channel/integration adapters. Claims outside those mechanisms should be checked against the source.

## Limits

- No performance multiplier, price comparison or model benchmark is asserted here.
- App availability depends on compiled features and the product profile.
- Roadmap items remain in issues; see [What shipped](../what-shipped.md).

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## See Also

- [Getting started](../01-getting-started/README.md) - First steps
- [BASIC Reference](../04-basic-scripting/README.md) - Scripting
- [REST API](../08-rest-api-tools/README.md) - API documentation
- [Projects](./projects.md) - Team collaboration features

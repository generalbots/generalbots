# Platform Comparison Matrix 🟡 BETA

This matrix compares the capabilities of General Bots Desktop with the platforms named in this chapter, using only behaviour visible in the repository.

![The desktop guide map: Chat and Drive, the four engines, settings and help](../../assets/guides/desktop-map.svg)

## Executive Summary

| Capability | What ships |
|---|---|
| Surfaces | Chat and Drive only in the government edition (`apps=chat,drive`) |
| Engines | On this computer, own server or key, free model, subscription agent |
| Data | Local engine keeps text on the machine; other engines are chosen explicitly |
| Install | Offline installer with SHA-256 checked assets in `botserver-installers/` |
| Version | 7.1.2 from the root `Cargo.toml` |

## Complete Platform Comparison

| Area | General Bots Desktop | What this book can verify about the other platforms |
|---|---|---|
| Deployment | Offline installer; Windows target, Linux artifacts, unsigned macOS arm64 | No local claim about vendor hosting |
| Conversation | Chat with streaming answers and a local or external engine | No intent-training comparison is asserted |
| Files | Drive in the desktop shell | No vendor file-format parity is asserted |
| Automation | BASIC scripts and tools in the bot repository | No operation-limit comparison is asserted |
| Data control | Local engine keeps text on the machine | No vendor data-policy claim is made |

## Deployment & Licensing

The project is MIT and the copyright holder is General Bots. Third-party notices are recorded in `LICENSES-desktop.md`. No vendor price is published here.

## Productivity Suite

The government edition hides every app except Chat and Drive (`apps=chat,drive` in `.product.gblite`). The full product has more apps, registered in `botserver/src/apps/registry/`.

## AI & Intelligence

Four engines are offered; the privacy line in Settings says where text goes. No model name is fixed for every deployment (DESIGN-SYSTEM.md §0, `lite/04-settings.md`).

## Automation & Integration

Chat reaches capabilities through BASIC keywords, tools and app commands; raw REST is not reachable from chat (root `AGENTS.md`).

## Multi-Channel Communication

The full platform includes channel crates; the desktop edition is a single-user Chat and Drive product.

## Developer Experience

Sources live in the bot repository; generated reference pages come from `gen_*.py` scripts and are never edited by hand.

## Security & Compliance

CSP, HSTS, CSRF and rate limits are enforced in code and gated by CI. No compliance certification is claimed in this chapter.

## Agent Platforms (2026)

A subscription engine runs an agent in an isolated container; the bridge and version pins live in `botagent`. No claim about another vendor agent is made here.

## Cost Analysis (100 Users, Annual)

No price table is published: costs depend on the deployment and on any external provider the user chooses. Use the repository manifests and the provider directly.

## Feature Availability by Use Case

| Use case | Desktop edition |
|---|---|
| Private question answering | Chat with a local knowledge base |
| File handling | Drive upload, list and use in chat |
| Office document editing | Not part of `apps=chat,drive` |
| Team collaboration | Not part of the desktop edition |
| Scheduled automation | Available through the full platform's job keywords |

## Customer Service Bot

Possible with a scripted flow and knowledge base; no hosted messenger is included in the desktop edition.

## Internal Automation

Use BASIC scripts and tools where the full platform is deployed; the desktop edition is deliberately reduced.

## Team Collaboration

Not in scope for the government desktop edition; see the full platform app registry.

## Migration Complexity

Complexity is driven by how much source logic is tied to a visual builder or a proprietary connector. Export first, then map.

## Decision Matrix

| Choose General Bots when | Prefer the source platform when |
|---|---|
| Data must stay on the machine | Vendor-hosted data already satisfies policy |
| Scripts and prompts must be versioned in git | Visual authoring is a hard requirement |
| An offline installer is required | The vendor connector is indispensable |

## Choose General Bots when you need:

Local data control, an offline desktop installer and a scriptable assistant with a private knowledge base.

## Consider alternatives when:

A required feature exists only in the source platform and has no equivalent in the Chat and Drive edition.

## Summary

The matrix compares mechanisms that exist in source; it does not repeat vendor marketing claims.

## See Also

Authority: `botserver/.product.gblite`, `DESIGN-SYSTEM.md`, root `AGENTS.md`, `botserver/3rdparty.toml` and `LICENSES-desktop.md`.

## Limits

- No competitor price, release date or version is published here.
- No feature is attributed to another platform unless the source page cites it.
- The desktop edition is Chat and Drive only; other apps belong to the full product.
- A comparison is not a compatibility promise.

## Related

- [Migration Overview](./overview.md)
- [Microsoft 365 Migration Guide](./microsoft-365.md)
- [OpenAI Frontier and General Bots](./openai-frontier.md)
- [OpenClaw and General Bots](./openclaw.md)
- [Migration Resources](./resources.md)

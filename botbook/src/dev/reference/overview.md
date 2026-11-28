# Migration Overview 🟡 BETA

This chapter collects the platform comparisons and migration guides for people moving to General Bots Desktop.

![The desktop guide map: Chat and Drive, the four engines, settings and help](../../assets/guides/desktop-map.svg)

## What this chapter covers

| Capability | What ships |
|---|---|
| Surfaces | Chat and Drive only in the government edition (`apps=chat,drive`) |
| Engines | On this computer, own server or key, free model, subscription agent |
| Data | Local engine keeps text on the machine; other engines are chosen explicitly |
| Install | Offline installer with SHA-256 checked assets in `botserver-installers/` |
| Version | 7.1.2 from the root `Cargo.toml` |

## Migration paths

| Source | Guide |
|---|---|
| Platforms and enterprise suites | [Microsoft 365](./microsoft-365.md), [Google Workspace](./google-workspace.md) |
| Chatbot builders | [Botpress](./botpress.md), [Dialogflow](./dialogflow.md), [Intercom](./intercom.md) |
| Automation tools | [n8n](./n8n.md), [Zapier and Make](./zapier-make.md) |
| Content and knowledge | [Notion](./notion.md), [Perplexity](./perplexity.md), [Knowledge Base Migration](./kb-migration.md) |
| Cross-cutting concepts | [Common Migration Concepts](./common-concepts.md), [Validation](./validation.md) |
| Deployment | [Incus migration](./incus-migration.md) |

## How to use the guides

1. Read [Common Migration Concepts](./common-concepts.md) for the mapping of objects.
2. Open the guide for the source platform.
3. Export data into `/tmp` and classify it as script, document, file or setting.
4. Verify with a fixed question set before retiring the source.

## Decision support

Use the [Platform Comparison Matrix](./comparison-matrix.md) to decide whether the reduced Chat and Drive edition is enough or whether the full platform is needed.

## Limits

- No migration tool, price or timeline is promised in this chapter.
- This overview replaces the former consolidated page; the linked guides are the current content.
- No claim about a source platform is made without a repository authority.

## Related

- [Chapter 12: Ecosystem & Reference](./README.md)
- [Automation Scripts](./automation.md)
- [Google Workspace Migration Guide](./google-workspace.md)
- [Knowledge Base Migration](./kb-migration.md)
- [Microsoft 365 Migration Guide](./microsoft-365.md)

# OpenClaw and General Bots 🟡 BETA

OpenClaw and General Bots Desktop both put an assistant on the user machine, with different assumptions about data and packaging.

![The desktop guide map: Chat and Drive, the four engines, settings and help](../../assets/guides/desktop-map.svg)

## What OpenClaw is

This page treats OpenClaw as an external personal-assistant project; no claim about its implementation or release history is made from a source outside this repository.

## Where they overlap

| Shared idea | General Bots Desktop |
|---|---|
| Assistant on the user's machine | Desktop app with a local botserver |
| Conversation and file work | Chat and Drive in one shell |
| Extensibility | BASIC tools and app commands in the full platform |

## Where they differ

| Dimension | General Bots Desktop |
|---|---|
| Surface | Chat and Drive only in the government edition |
| Engines | Local, own server or key, free model, subscription agent |
| Installation | Offline installer with verified component checksums |
| Version | 7.1.2 from the root `Cargo.toml` |

## When OpenClaw is the better fit

If an organization already standardised on that project and its workflow, keep it; this book does not assert a capability advantage.

## When General Bots is the better fit

When a private knowledge base, a local engine with an explicit privacy line, and a versioned bot repository are required.

## Summary

Both approaches put an assistant on a user machine; the distinguishing facts here are the shipped surfaces, the engine choice and the offline packaging.

## See Also

Authority: `DESIGN-SYSTEM.md` §0, `.product.gblite`, root `AGENTS.md` and `botserver/3rdparty.toml`.

## Limits

- No release date, version or model name for the external project is published here.
- No feature parity is promised.
- The desktop edition is Chat and Drive only.

## Related

- [Platform Comparison Matrix](./comparison-matrix.md)
- [OpenAI Frontier and General Bots](./openai-frontier.md)
- [Channels](../../admin/channels/channels.md)
- [Talk to the assistant](../../lite/02-assistant.md)

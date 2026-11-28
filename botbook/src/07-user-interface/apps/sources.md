# Sources 🟡 PREVIEW

<img src="../../assets/suite/sources-flow.svg" alt="Source ingestion flow">

<img src="../../assets/suite/sources-screen.svg" alt="Sources configuration screen">

<img src="../../assets/guides/desktop-map.svg" alt="Where source configuration fits in the General Bots desktop">

> **Not a launcher app.** Sources is feature-flagged with no catalogue entry, so it cannot be launched today.

<!-- botbook:not-an-app reason="feature-flagged with no catalogue entry, so it cannot be launched today" -->

## What it is

Sources is a feature-flagged configuration surface for the repositories, apps, prompts and MCP servers a bot can reference; it has no registry entry.

## Open it

There is no `sources` id in `all_apps()` and no tile in **Start**. Configuration that does ship lives in [Integrations](./integrations.md) and in the [MCP keyword](../../04-basic-scripting/keyword-use-mcp.md) flow.

## Do this

| Task | Where to go |
|---|---|
| Repository and app context | [Tasks](./tasks.md) |
| MCP server configuration | [USE MCP keyword](../../04-basic-scripting/keyword-use-mcp.md) |
| Autonomous work over sources | [Autonomous tasks](../../02-architecture-packages/autonomous-tasks.md) |
| Chat references | [Chat](./chat.md) |
| Suite overview | [Suite apps](./README.md) |

1. Decide whether the need is repository context, MCP tools or autonomous work.
2. Use [Tasks](./tasks.md) for repository-backed work and the [USE MCP keyword](../../04-basic-scripting/keyword-use-mcp.md) for MCP configuration.
3. Use [Chat](./chat.md) to reference the resulting context in a conversation.

## Limits

- No registry entry, launcher tile or `botui/ui/suite/sources/` module exists; the two SVGs are illustrative of a configuration flow, not of a launchable app.
- The tab vocabulary documented historically (Repositories, Apps, Prompts, Templates, News, MCP Servers, LLM Tools, Models) is not backed by a shipped surface, so no button is attributed to it.

## Related

- [Suite apps](./README.md)
- [USE MCP keyword](../../04-basic-scripting/keyword-use-mcp.md)
- [Tasks](./tasks.md)
- [Chat](./chat.md)
- [Autonomous tasks](../../02-architecture-packages/autonomous-tasks.md)

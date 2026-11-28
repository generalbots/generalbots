# Enterprise Platform Migration 🟡 BETA

This page maps familiar Microsoft 365 capabilities to the General Bots apps and mechanisms that exist today; it is a orientation table, not a migration plan.

![Developer guide map](../assets/guides/dev-map.svg)

## Migration Overview

General Bots is self-hosted and exposes its behaviour through apps, BASIC keywords and REST routes. Capability names are not endpoint names: before assuming parity, check the generated API reference and the app registry.

## Capability Mapping

| Area | Microsoft 365 concept | General Bots surface |
|---|---|---|
| Mail and communication | Exchange, Teams | [Mail app](../07-user-interface/apps/mail.md), [Meet app](../07-user-interface/apps/meet.md) |
| Calendar and scheduling | Outlook Calendar | [Calendar app](../07-user-interface/apps/calendar.md) |
| Files and storage | OneDrive, SharePoint | [Drive app](../07-user-interface/apps/drive.md) |
| Tasks and planning | Planner, To Do | [Tasks app](../07-user-interface/apps/tasks.md), [Project app](../07-user-interface/apps/project.md) |
| Users and directory | Azure AD | Directory and identity configuration |
| Automation | Power Automate | [Automation](./automation.md), `SET SCHEDULE`, `botautotask` |
| AI | Copilot | [AI and LLM](./ai-llm.md), [Knowledge Base](./knowledge-base.md) |

## What exists today

Each row above is backed by a compiled crate or a published app page. A feature that is not in the registry or the generated reference is not shipped.

## Parity Matrix

| Expectation | Status |
|---|---|
| Chat with grounded context | Shipped through KB retrieval and the Chat app |
| Office document editing | Shipped in the Docs, Sheet and Slides apps (preview maturity) |
| Multi-agent delegation | Shipped through BASIC keywords; see [Multi-Agent Orchestration](./multi-agent-orchestration.md) |
| Graph-compatible endpoint surface | Not documented here; check the generated REST reference |

## Migration Approach

1. Inventory the workflows that must survive the move.
2. Match each to an app or a BASIC keyword that exists.
3. Validate against the generated API reference before writing integration code.
4. Move data into Drive and the database through the supported import paths.

## Limits

- No per-user licensing cost or savings figure is asserted here; deployment cost is environment-specific.
- No Graph API compatibility is claimed without a generated route to verify it.
- Roadmap items are not documented as shipped; see [What shipped](../what-shipped.md).

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## See Also

- [Getting started](../01-getting-started/README.md) - First steps
- [BASIC Reference](../04-basic-scripting/README.md) - Scripting
- [REST API](../08-rest-api-tools/README.md) - API documentation
- [Ecosystem Reference](../12-ecosystem-reference/README.md) - Integration details

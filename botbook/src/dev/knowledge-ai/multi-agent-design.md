# Multi-Agent Office Suite — Design Document (vision and plan) 🟡 BETA

This page records the boundary between the multi-agent vision and what is shipped; plans themselves live as GitHub issues, not in the book.

![Developer guide map](../../assets/guides/dev-map.svg)

## Scope of this page

Earlier revisions of this page contained a long design sketch: a banking template, editor designs, compatibility goals and UI mockups. Those are plans, not shipped behaviour, and have been removed. For what exists today, use [What shipped](../../desktop/what-shipped.md), which marks each item; for the shipped agent surface use [Multi-Agent Orchestration](./multi-agent-orchestration.md) and the [Chapter 5 guide](../multi-agent/README.md).

## What is implemented now

| Area | Shipped mechanism |
|---|---|
| Delegation | `ADD BOT`, `DELEGATE TO BOT`, broadcast keywords |
| Model choice | `USE MODEL` and model routing configuration |
| Memory | User, bot and session scopes plus episodic summaries |
| Task work | `botautotask` classification, compilation and execution |
| Agent workspace | `botagent` Incus VMs and sandboxed execution |
| App editing | `botdesigner` and the Designer app |

## Where the vision lives

Planned features — such as full Graph API compatibility, a conversational banking template or a new editor — are tracked as issues with checklists. They are not described as available here.

## Limits

- No planned item in the old design is documented as shipped.
- A design sketch is not evidence of a keyword, endpoint or crate.
- app pages, not this page, decide which UI surfaces are visible.

## Related

- [What shipped](../../desktop/what-shipped.md) - Released work
- [Multi-Agent Orchestration](./multi-agent-orchestration.md) - Shipped coordination
- [Chapter 5: Multi-Agent Orchestration](../multi-agent/README.md) - Task workflow guide

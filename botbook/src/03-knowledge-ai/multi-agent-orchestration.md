# Multi-Agent Orchestration 🟡 BETA

Multi-agent orchestration lets one bot delegate work to other bots, route a turn to a chosen model and share memory across scoped sessions.

![Developer guide map](../assets/guides/dev-map.svg)

## Overview

The shipped surface is a set of BASIC keywords plus the `botagent`, `botautotask` and memory crates. There is no separate free-form protocol to configure from this chapter.

## Core Keywords

| Keyword | Effect |
|---|---|
| `ADD BOT` | Register another bot as a participant in the session. |
| `DELEGATE TO BOT` | Hand a turn to a named bot. |
| Broadcast keywords | Send a message to multiple registered bots via universal messaging. |
| `USE MODEL` | Select the model used for subsequent turns. |

See the [ADD BOT](../04-basic-scripting/keyword-add-bot.md), [DELEGATE TO BOT](../04-basic-scripting/keyword-delegate-to-bot.md) and [USE MODEL](../04-basic-scripting/keyword-use-model.md) references.

## Memory Management

| Scope | Keywords | Visibility |
|---|---|---|
| User | `SET USER MEMORY`, `GET USER MEMORY` | Across bots for one person |
| Bot | `SET BOT MEMORY`, `GET BOT MEMORY` | One bot only |
| Session | `SET`, `GET` | Current conversation only |
| Episodic | `REMEMBER` / `RECALL` path | Summarised episodes |

## Model Routing

`USE MODEL` and the model-routing configuration choose the provider for a turn. The retrieval layer reads `llm-url`, `llm-key`, `llm-model` and `llm-endpoint-path` when a mode needs the LLM.

## Hybrid RAG Search

Each bot's retrieval is scoped to its own collections; `rag-mode` selects the strategy. See [Retrieval and RAG](./hybrid-search.md) for the six modes and their limits.

## Code Sandbox

`botagent` owns sandboxed execution in per-user Incus VMs. All Incus invocations go through the command guard; execution is gated by consent where configured. See [Agent Workspaces](../05-multi-agent/agent-workspaces.md).

## Patterns and Best Practices

| Pattern | Mechanism |
|---|---|
| Router | `DELEGATE TO BOT` chooses the specialist. |
| Expert panel | Broadcast keywords collect several answers. |
| Escalation | Handoff to a human via [Transfer to Human](./transfer-to-human.md). |
| Supervisor | A bot reviews delegated results before answering. |

## Limits

- Delegation requires the target bot to be registered and available.
- `TRANSFER CONVERSATION` is not a registered keyword; use the handoff flow instead.
- Memory scopes are distinct: a session key is not visible to another bot.
- No model or top-k value is fixed by the orchestration layer.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## See Also

- [ADD BOT Keyword](../04-basic-scripting/keyword-add-bot.md)
- [DELEGATE TO BOT Keyword](../04-basic-scripting/keyword-delegate-to-bot.md)
- [Memory Management](./memory-management.md)
- [Chapter 5 guide](../05-multi-agent/README.md)

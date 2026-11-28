# Transfer to Human 🟡 BETA

Transfer to human moves a conversation into an attendant queue using the `bothandoff` and `botattendant` crates, with optional LLM assistance for the agent.

![Developer guide map](../../assets/guides/dev-map.svg)

## Overview

The handoff crate owns queue storage, routes and handlers; the attendant crate owns sessions and attachments. A bot initiates a handoff when its script or tool decides the conversation needs a person.

## How It Works

| Step | Owner |
|---|---|
| 1. Bot sets the handoff flag in session state | BASIC / tool |
| 2. Queue entry is created | `bothandoff` storage |
| 3. An available attendant accepts the session | `botattendant` |
| 4. Messages continue with the human in the loop | chat surface |
| 5. Optional assistance suggests replies and summaries | `botattendance` LLM assist |

## Configuration

The `attendant` Cargo feature compiles the attendant crate. Queue configuration lives in the Attendance Queue chapter; see [Attendance Queue](../../admin/channels/attendance-queue.md).

```basic
' Trigger a handoff from a tool or handler
USE TOOL "transfer-to-human"
```

## The `needs_human` Flag

The flag is session state consulted by the bot before it answers. A script can set it directly; the tool path sets it as part of the handoff.

## Transfer Result

A transfer either finds an attendant and starts the session, or leaves the conversation in the queue. The bot should tell the customer which happened rather than claiming a live agent is present.

## LLM Tool Integration

When LLM assist is enabled, the attendant can see suggested replies, polished wording and an auto-summary of the prior bot conversation. Those are advisory; they do not change routing.

## Attendant Console

The console shows queued sessions, the customer conversation and the assist controls that are enabled in configuration.

## WhatsApp Attendant Mode

WhatsApp sessions use the same queue. Commands operate on the queue and on the assist features; see the [WhatsApp quick start](../../admin/channels/whatsapp-quick-start.md).

## Limits

- No attendant can be invented by a prompt; a real queue entry and an accepting agent are required.
- The `needs_human` flag is session-scoped.
- LLM assist does not replace the attendant and cannot send on their behalf.

## Related

- [Chapter overview](./README.md) - Index of this chapter.

## See Also

- [LLM-Assisted Attendant](./attendant-llm-assist.md) - AI copilot features
- [Attendance Queue Module](../../admin/channels/attendance-queue.md) - Full queue configuration
- [CRM Automations](../../admin/channels/attendance-queue.md#crm-automations) - Sales and collections

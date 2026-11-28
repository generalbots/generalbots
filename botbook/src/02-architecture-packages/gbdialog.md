# .gbdialog Dialogs 🟡 BETA

The `.gbdialog` prefix holds the BASIC `.bas` files that define a bot's tools and event handlers.

## Layout

```
{bot}.gbdialog/
├── start.bas        session entry point (suggestions, memory, context)
├── tables.bas       schema declarations, parsed at compile time
├── {tool}.bas       callable tools, compiled to {tool}.ast
└── schedulers/      scheduled jobs
```

`start.bas` runs on WebSocket connect and again on the first message; a Redis flag keyed by session id prevents a second run in the same session. Without a `PROMPT-{CHANNEL}.md` in the bot's `.gbot/`, the runtime uses a generic fallback prompt and tools stop being called. This behaviour is specified in the root `AGENTS.md`.

## Execution

```
.bas in ALM repo → materialized in work dir → compiled to .ast → CALL "tool" or TOOL_EXEC (type 6) → result in chat
```

`tables.bas` is never called with `CALL`: it is parsed automatically to drive `sync_bot_tables()`. TOOL_EXEC bypasses the LLM and knowledge base entirely.

## Source of truth

For git-owned bots the repository is authoritative. Editing a `.bas` file straight in Drive is out-of-band; the git monitor materializes the repository copy and the archive pass removes the Drive edit.

## Limits

| Claim | Status |
|---|---|
| Invented keywords | A keyword must be registered in a `botbasic_*` crate or `botserver/src/basic/keywords/`. |
| File counts, timeouts, tool limits | Not asserted here; use the generated keyword reference and the system-limits page. |
| Direct Drive edits for git-owned bots | Archived, not used. |

## Related

- [Quick Start](../01-getting-started/quick-start.md) — a first conversation.
- [Knowledge Base](../03-knowledge-ai/knowledge-base.md) — the document surface.
- [Chapter 03: Knowledge Base](../03-knowledge-ai/README.md) — how KB context is injected.
- [Conversation](../03-knowledge-ai/conversation.md) — the chat flow.
- [KB and TOOL system](../03-knowledge-ai/kb-and-tools.md) — the keyword surface.
- [AI and LLM](../03-knowledge-ai/ai-llm.md) — generation path.
- [UI overview](../07-user-interface/README.md) — the suite surface.
- [External APIs](../08-rest-api-tools/external-apis.md) — outbound calls from tools.
- [System limits](../09-security/system-limits.md) — documented quotas.
- [Package overview](../02-architecture-packages/README.md) — chapter index.
- [.gbdialog reference](../02-architecture-packages/gbdialog.md) — this page.

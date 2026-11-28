# Multi-Agent Keywords 🟡 BETA

Multi-agent keywords address other bots and transfer the conversation between them.

<img src="../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

The catalog registers `ADD BOT`, `DELEGATE TO BOT`, `BROADCAST TO BOTS`, `TRANSFER CONVERSATION` and `BOT REFLECTION`.

## Keyword → effect

| Keyword | Effect |
|---|---|
| `ADD BOT` | Register a bot |
| `DELEGATE TO BOT` | Hand the turn to a bot |
| `BROADCAST TO BOTS` | Address several bots |
| `TRANSFER CONVERSATION` | Move the conversation |

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `chat` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).
- `ADD BOT WITH TRIGGER`, `ADD BOT WITH TOOLS` and similar variants are not registered.

## Related

- [ADD BOT](./keyword-add-bot.md)
- [DELEGATE TO BOT](./keyword-delegate-to-bot.md)
- [BOT REFLECTION](./keyword-bot-reflection.md)
- [Multi-Agent Orchestration](../03-knowledge-ai/multi-agent-orchestration.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

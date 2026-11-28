# ADD BOT Keywords 🟡 BETA

`ADD BOT` registers another bot in the current workspace.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`ADD BOT` adds a bot identity that the conversation can address.

## Unregistered forms

`ADD BOT WITH TRIGGER`, `ADD BOT WITH TOOLS`, `ADD BOT WITH SCHEDULE` and `REMOVE BOT` are absent from the closed catalog and are not documented here.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `chat` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [DELEGATE TO BOT](./keyword-delegate-to-bot.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

# ADD MEMBER Keywords 🟡 BETA

`ADD MEMBER` adds a person to the conversation.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`ADD MEMBER` registers a participant so they can be addressed in the session.

## Unregistered forms

`REMOVE_MEMBER`, `CREATE_TEAM`, `LIST_MEMBERS` and the underscore spellings are not in the closed catalog.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `chat` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [ADD BOT](./keyword-add-bot.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

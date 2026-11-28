# ON UPDATE OF 🟡 BETA

`ON UPDATE OF` declares a file-change trigger.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`ON UPDATE OF` registers a handler that runs when the monitored file changes.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `automation` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [ON](./keyword-on.md)
- [GET](./keyword-get.md)
- [SAVE](./keyword-save.md)
- [GET BOT MEMORY](./keyword-get-bot-memory.md)
- [SEND MAIL](./keyword-send-mail.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

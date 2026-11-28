# SEND TEMPLATE Keywords 🟡 BETA

`SEND TEMPLATE` delivers a stored message template.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`SEND TEMPLATE` renders a named template and sends it through the chosen channel.

## CREATE TEMPLATE

Templates are created and stored outside the keyword; the catalog exposes the send form only.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `mail` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [SEND MAIL](./keyword-send-mail.md)
- [SEND SMS](./keyword-sms.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

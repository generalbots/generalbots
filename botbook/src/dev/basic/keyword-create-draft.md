# CREATE DRAFT Keyword 🟡 BETA

`CREATE DRAFT` creates an email draft.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`CREATE DRAFT` prepares a message without sending it.

## Unregistered forms

`SEND_TEMPLATE`, `SEND_TEMPLATE_TO` and `CREATE_TEMPLATE` underscore names are not in the closed catalog; the catalogued form is `SEND TEMPLATE`.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `mail` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

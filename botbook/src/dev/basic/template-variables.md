# Template Variables 🟡 BETA

Templates are rendered by the send keyword; the catalog does not define a placeholder syntax.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`SEND TEMPLATE` is the catalogued delivery form. Substitution rules belong to the template store, not to the keyword registration.

## Verified boundary

| Claim | Status |
|---|---|
| `SEND TEMPLATE` is registered | Yes, in the closed catalog |
| A `{{name}}` placeholder syntax | Not published in the keyword authority |
| A `message_templates` schema | Not published in the keyword authority |

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- No built-in variable list, channel constraint or database column is asserted here because none is in the keyword authority.

## Related

- [SEND TEMPLATE Keyword](./keywords.md)
- [SET SCHEDULE](./keyword-set-schedule.md)
- [Universal Messaging](./universal-messaging.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

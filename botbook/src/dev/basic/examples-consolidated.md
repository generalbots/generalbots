# Webhook Integrations and Jobs Examples 🟡 BETA

Webhook examples run a tool when an external system calls into the bot.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
WEBHOOK "https://hooks.example.com/order" WITH data
```

## What it does

`WEBHOOK` is registered for the automation feature and receives a payload that the script can read.

## Pattern

| Step | Keyword |
|---|---|
| Receive | `WEBHOOK` |
| Store | `SAVE` |
| Reply | `TALK TO` |

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `automation` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).
- No external service, credential or endpoint is asserted here; each deployment supplies its own.

## Related

- [Keywords Reference](./keywords.md)
- [WEBHOOK](./keyword-webhook.md)
- [SET SCHEDULE](./keyword-set-schedule.md)
- [Data Operations](./keywords-data.md)
- [File Operations](./keywords-file.md)
- [HTTP Operations](./keywords-http.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

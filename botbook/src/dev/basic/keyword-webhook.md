# WEBHOOK 🟡 BETA

`WEBHOOK` posts a payload to an external webhook URL.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
WEBHOOK "url" WITH data
```

## Example

```basic
WEBHOOK "https://hooks.example.com/notify" WITH data
```

## What it does

`WEBHOOK` sends data to the named URL and exposes the request data to the running script.

## TALK TO

To answer a specific recipient from a webhook handler, use the registered `TALK TO` form: [Talk to specific recipients](./keyword-talk.md#talk-to-specific-recipients).

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Available only when the `automation` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [Talk to specific recipients](./keyword-talk.md#talk-to-specific-recipients)
- [TALK TO](./keyword-talk.md#talk-to-specific-recipients)
- [SET SCHEDULE](./keyword-set-schedule.md)
- [ON](./keyword-on.md)
- [USE KB](./keyword-use-kb.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

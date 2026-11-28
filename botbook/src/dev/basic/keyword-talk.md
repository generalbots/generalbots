# TALK 🟡 BETA

`TALK` sends a message to the current conversation.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
TALK "text"
```

## Example

```basic
TALK "Order confirmed"
```

## What it does

`TALK` evaluates one expression and delivers the result as a bot response in the active session. It is the primary way a BASIC tool speaks to the user.

## Talk to specific recipients

A second registered form sends a direct message to one recipient.

```basic
TALK TO user_id, "Your report is ready"
```

The first expression is the recipient id, the second is the message; both are evaluated at run time.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- `TALK TO` is a separate registered syntax: `["TALK", "TO", "$expr$", ",", "$expr$"]` — recipient first, then message (`crates/botbasic_core/src/keywords/hearing/talk.rs`).

## Related

- [SEND MAIL](./keyword-send-mail.md)
- [HEAR](./keyword-hear.md)
- [PRINT](./keyword-print.md)
- [Universal Messaging](./universal-messaging.md)
- [WEBHOOK](./keyword-webhook.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

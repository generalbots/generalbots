# SEND SMS 🟡 BETA

`SEND SMS` sends a short message to a phone number.

<img src="../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
SEND SMS TO "+5511999999999" MESSAGE "text"
```

## Example

```basic
SEND SMS TO "+5511999999999" MESSAGE "Your code is ready"
```

## What it does

`SEND SMS` delivers a text message through the configured SMS channel.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Available only when the `whatsapp, telegram or mail` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [SEND WHATSAPP](./universal-messaging.md)
- [SEND MAIL](./keyword-send-mail.md)
- [SEND TEMPLATE](./keyword-send-template.md)
- [Universal Messaging](./universal-messaging.md)
- [SMS Provider Configuration](../10-configuration-deployment/sms-providers.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

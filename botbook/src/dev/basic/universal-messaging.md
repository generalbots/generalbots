# Universal Messaging & Multi-Channel 🟡 BETA

Universal messaging lets one keyword address more than one channel.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
SEND TO "target" MESSAGE "text"
```

## What it does

The catalog exposes `SEND TO` and `SEND SMS` as the channel-oriented messaging forms, alongside `SEND MAIL`.

## Forms

| Keyword | Effect |
|---|---|
| `SEND TO` | Send a message to a named target |
| `SEND SMS` | Send a text message to a phone number |
| `SEND MAIL` | Send email with four positional arguments |

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `whatsapp, telegram or mail` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).
- Channel names are configuration, not keyword arguments; none are invented here.

## Related

- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

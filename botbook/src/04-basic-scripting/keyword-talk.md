# TALK 🟡 BETA

`TALK` sends a message to the current conversation. It is the normal
user-facing output keyword.

## Syntax

```basic
TALK "Hello"
TALK "Total: " + total
TALK TO recipient, "message"
```

The one-argument form sends a `BOT_RESPONSE` on the session's channel. The
`TALK TO` form sends to an explicit recipient using the channel adapter.

## Example

```basic
TALK "What is your name?"
HEAR name
TALK "Hello, " + name
```

## Limits

- `TALK` sends text; it does not return a value the script can use.
- The reply address depends on the channel. For WhatsApp the adapter uses the
  sender's phone; for a background run the session may have no live channel.
- `TALK TO` takes `recipient, message`, not `TO ... WITH ...`.
- Use `SEND FILE TO` for attachments, not `TALK` with a path.

Implementation: `botserver/crates/botbasic_core/src/keywords/hearing/talk.rs`
(`execute_talk`, `talk_keyword`).

See also [HEAR](./keyword-hear.md), [PRINT](./keyword-print.md) and
[the generated dialog reference](./generated/dialog.md).

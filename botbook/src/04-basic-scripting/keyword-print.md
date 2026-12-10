# PRINT 🟡 BETA

`PRINT` writes a value to the bot log at trace level. It is not an alias for
`TALK` and does not send a chat message.

## Syntax

```basic
PRINT value
```

The expression is evaluated and logged with `trace!("PRINT: {value}")`. The
keyword returns unit. With normal log levels the line is invisible.

## Example

```basic
total = quantity * price
PRINT "total=" + total
TALK "The total is " + total
```

Use `TALK` for anything the user should see. `PRINT` exists for development
diagnostics.

## Limits

- `PRINT` does not write stdout, a file, or the conversation. It is a trace log.
- It takes one expression, not a comma-separated format list.
- Because it is trace-level, enabling it in production can be noisy and may
  include user data; keep it out of normal tool paths.
- For structured diagnostics, prefer returning a map and letting the caller
  decide.

Implementation: `botserver/crates/botbasic_core/src/keywords/print.rs`.

See also [TALK](./keyword-talk.md) and
[the generated dialog reference](./generated/dialog.md).

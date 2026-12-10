# SET USER 🟡 BETA

`SET USER "<uuid>"` changes which user the current session acts as. It is an
administrative helper for tests and impersonation, not a normal dialog keyword.

## Syntax

```basic
SET USER "00000000-0000-0000-0000-000000000000"
```

The argument must be a UUID. A malformed value is logged and ignored; it does
not raise. The update is performed through the runtime's session store.

## Example

```basic
SET USER user_id
TALK "Session now acts as " + user_id
```

## Limits

- The value must be a UUID string. Names and emails are not resolved.
- The call updates the session row asynchronously; it does not change the
  conversation history or the bot.
- Invalid input fails silently, so validate before calling.
- Do not expose this keyword to untrusted users; it changes authorization
  context for later turns.

Implementation: `botserver/crates/botbasic_core/src/keywords/set_user.rs`.

See also [the generated dialog reference](./generated/dialog.md).

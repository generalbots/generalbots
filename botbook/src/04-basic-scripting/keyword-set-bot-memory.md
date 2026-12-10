# SET BOT MEMORY 🟡 BETA

`SET BOT MEMORY "key", value` stores a key/value pair that survives sessions
for the whole bot. `GET BOT MEMORY "key"` reads it.

## Syntax

```basic
SET BOT MEMORY "company_name", "Acme"
name = GET BOT MEMORY "company_name"
```

The value is converted to a string. Writing an existing key updates it in place;
writing a new key inserts a row scoped to the bot and its branch.

## Example

```basic
SET BOT MEMORY "announcements", announcement_text

' a later turn or tool
text = GET BOT MEMORY "announcements"
SET CONTEXT "announcements" AS text
```

## Limits

- The write is spawned asynchronously and returns unit immediately. A read in
  the same script may see the previous value; do not use write-then-read as a
  synchronization primitive.
- The read form is `GET BOT MEMORY "key"`. There is no `SET ... AS ...` form.
- Memory is per bot, not per user; use `SET USER MEMORY` for per-user facts.
- There is no expiry. Use `REMEMBER` for a short-lived value.

Implementation: `botserver/crates/botbasic_data/src/keywords/bot_memory.rs`.

See also [GET BOT MEMORY](./keyword-get-bot-memory.md),
[SET USER MEMORY](./keyword-set-user-memory.md) and
[the generated data reference](./generated/data.md).

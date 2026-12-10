# SET USER MEMORY 🟡 BETA

`SET USER MEMORY "key", value` stores a per-user preference.
`GET USER MEMORY "key"` reads it.

## Syntax

```basic
SET USER MEMORY "timezone", "America/Sao_Paulo"
zone = GET USER MEMORY "timezone"
```

Values are stored as strings and scoped to the session's user id. The write is
asynchronous and returns unit; the read is a zero-argument-prefixed function
that takes the key.

## Example

```basic
SET USER MEMORY "language", "pt-BR"
language = GET USER MEMORY "language"
TALK "I will answer in " + language
```

## Limits

- The write returns before the row is guaranteed to be visible. Do not rely on
  an immediate read in the same script.
- A missing key returns an empty string, not an error.
- This is not bot-wide memory. Use `SET BOT MEMORY` for shared facts.
- `GET USER FACTS` returns the stored fact array; it is a separate function.

Implementation: `botserver/crates/botbasic_data/src/keywords/user_memory.rs`.

See also [GET USER MEMORY](./keyword-get-user-memory.md),
[SET BOT MEMORY](./keyword-set-bot-memory.md) and
[the generated data reference](./generated/data.md).

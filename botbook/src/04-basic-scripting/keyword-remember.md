# REMEMBER / RECALL 🟡 BETA

`REMEMBER` stores a value with an expiry; `RECALL` reads it back. The pair is a
short-lived user memory, not the long-lived bot memory.

## Syntax

```basic
REMEMBER "key", value, "duration"
value = RECALL "key"
```

The duration is a string such as `"1h"`, `"30m"` or `"7d"`; it is parsed by
`parse_duration`. The store is keyed by the session user.

## Example

```basic
REMEMBER "pending_order", order_id, "30m"

' later in the same conversation
order_id = RECALL "pending_order"
IF order_id != "" THEN
    TALK "Continuing order " + order_id
END IF
```

## Limits

- `REMEMBER` takes exactly key, value and duration. There is no two-argument
  form and no `REMEMBER "key" = value`.
- The value is stored as JSON; arrays are flattened to strings.
- `RECALL` returns a string; a missing key returns an empty string rather than
  raising.
- This is not `SET BOT MEMORY`: the value expires and is scoped to the user.

Implementation: `botserver/crates/botbasic_ai/src/keywords/remember.rs`.

See also [SET BOT MEMORY](./keyword-set-bot-memory.md),
[SET USER MEMORY](./keyword-set-user-memory.md) and
[the generated KB reference](./generated/kb.md).

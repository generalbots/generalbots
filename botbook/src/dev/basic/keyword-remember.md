# REMEMBER / RECALL Keywords 🟡 BETA

`REMEMBER` persists a key/value pair across sessions.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
REMEMBER "key" = value
```

## Example

```basic
REMEMBER "preferred_name" = name
```

## What it does

`REMEMBER` writes a durable value that can be read back with `RECALL` in a later turn or session.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- `RECALL` is the registered read counterpart; both appear in the closed catalog.

## Related

- [SET USER MEMORY](./keyword-set-user-memory.md)
- [GET USER MEMORY](./keyword-get-user-memory.md)
- [SET BOT MEMORY](./keyword-set-bot-memory.md)
- [GET BOT MEMORY](./keyword-get-bot-memory.md)
- [Memory Management](../knowledge-ai/memory-management.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

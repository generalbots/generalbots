# SET 🟡 BETA

`SET` assigns a value to a BASIC variable.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
SET name = expression
```

## Example

```basic
SET total = 10
```

## What it does

`SET` binds an expression to a name for later use in the same script. Values are held in the script scope, not in bot or user memory.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.

## Related

- [GET](./keyword-get.md)
- [HEAR](./keyword-hear.md)
- [FORMAT](./keyword-format.md)
- [SET BOT MEMORY](./keyword-set-bot-memory.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

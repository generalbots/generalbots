# SET_CONTEXT Keyword 🟡 BETA

`SET CONTEXT` stores a named value in the conversation context.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
SET CONTEXT "key" = value
```

## Example

```basic
SET CONTEXT "language" = "pt-BR"
```

## What it does

`SET CONTEXT` writes a key/value pair into the context carried with the session so later steps can read it.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- The keyword is catalogued as `SET CONTEXT`; the underscore spelling is not a registered form.

## Related

- [`SET BOT MEMORY`](./keyword-set-bot-memory.md)
- [`GET BOT MEMORY`](./keyword-get-bot-memory.md)
- [`SET SCHEDULE`](./keyword-set-schedule.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

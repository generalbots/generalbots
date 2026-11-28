# SET BOT MEMORY 🟡 BETA

`SET BOT MEMORY` writes a value to the bot-wide memory store.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
SET BOT MEMORY "key" = value
```

## Example

```basic
SET BOT MEMORY "api_token" = token
```

## What it does

`SET BOT MEMORY` stores a value under a key shared by all sessions of the bot.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- The matching read form is `GET BOT MEMORY`.

## Related

- [GET BOT MEMORY](./keyword-get-bot-memory.md)
- [SET](./keyword-set.md)
- [REMEMBER](./keyword-remember.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

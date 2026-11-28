# GET BOT MEMORY 🟡 BETA

`GET BOT MEMORY` reads a value from the bot-wide memory store.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
value = GET BOT MEMORY "key"
```

## Example

```basic
value = GET BOT MEMORY "api_token"
```

## What it does

`GET BOT MEMORY` returns the value previously written under a key shared by every session of the bot.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- The matching write form is `SET BOT MEMORY`; user-scoped memory uses a different keyword.

## Related

- [SET BOT MEMORY](./keyword-set-bot-memory.md)
- [SET](./keyword-set.md)
- [GET](./keyword-get.md)
- [REMEMBER](./keyword-remember.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

# USE TOOL 🟡 BETA

`USE TOOL` invokes a named tool of the current bot.

<img src="../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
USE TOOL "tool_name"
```

## Example

```basic
USE TOOL "get_weather"
```

## What it does

`USE TOOL` runs the tool with the given name from the bot's tool set during the current turn.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- The tool must be registered for the bot; the keyword does not create one.

## Related

- [CLEAR TOOLS](./keyword-clear-tools.md)
- [Tool Definition](../08-rest-api-tools/tool-definition.md)
- [PARAM Declaration](../08-rest-api-tools/param-declaration.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

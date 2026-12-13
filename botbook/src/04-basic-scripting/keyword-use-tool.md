# USE TOOL 🟡 BETA

`USE TOOL "name"` associates a tool with the current session so the model can
call it. The tool must already exist in the bot's `.gbdialog`.

## Syntax

```basic
USE TOOL "weather"
USE TOOL "weather.bas"
```

The operand is normalized to a bare tool name: an optional `.gbdialog/` prefix
and a `.bas` suffix are stripped. The name must be one safe path component
(letters, digits, `-`, `_`, `.`), otherwise the keyword raises an error.

## Example

```basic
USE TOOL "lookup-order"
TALK "Order lookup is available"
```

## Limits

- `USE TOOL` associates an existing tool; it does not create one. There is no
  `ADD TOOL` form: the pre-release spelling never had a registration and the
  compiler now stops it with `E-BAS-0002`, naming `USE TOOL` as the replacement.
- The manifest for an MCP-backed tool is `{tool}.mcp.json` in the bot's work
  directory; without it the call fails with
  `Tool '<name>' is not available. .mcp.json file not found.`
- The keyword returns a message string and blocks while the association is
  stored.
- Do not pass a path with `..` or a slash; it is rejected.

Implementation: `botserver/crates/botbasic_ai/src/keywords/use_tool.rs`.

See also [CLEAR TOOLS](./keyword-clear-tools.md),
[USE MCP](./keyword-use-mcp.md) and
[the generated AI reference](./generated/ai.md).

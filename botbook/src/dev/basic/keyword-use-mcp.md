# USE MCP 🟡 BETA

`USE MCP` selects an MCP backend for tool discovery. This form is **not registered** at runtime; it is catalogued only.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## What it does

`USE MCP` attaches a configured MCP server so its tools can be invoked.

## Invoking an MCP-backed tool

Use the registered `USE TOOL` keyword with the name exposed by the selected MCP server.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Available only when the `automation` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).
- `MCP LIST TOOLS` and `MCP INVOKE` are separate catalog entries.

## Related

- [keyword reference](./generated/index.md)
- [USE TOOL](./keyword-use-tool.md)
- [Generated BASIC reference](./generated/index.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

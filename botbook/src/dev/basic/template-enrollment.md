# Enrollment Tool Example 🟡 BETA

An enrollment tool gathers values with `HEAR` and stores them with a registered write keyword.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
HEAR email
SAVE email TO contacts
```

## What it does

The verified vocabulary is limited to the catalog: `HEAR` for input, `SET` for variables and `SAVE` for a table row.

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Field names and table names are bot-defined; none are invented here.

## Related

- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

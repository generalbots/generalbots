# INSTR 🟡 BETA

`INSTR` finds the position of a substring.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
INSTR(text, "needle
```

## Example

```basic
INSTR("hello world", "world")
```

## What it does

`INSTR` is a registered string function that returns where a needle appears in a text value.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Registered as an engine function (`crates/botbasic_core/src/keywords/string_functions.rs`).

## Related

- [FORMAT](./keyword-format.md)
- [SET](./keyword-set.md)
- [IS NUMERIC](./keyword-is-numeric.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

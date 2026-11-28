# LAST Keyword 🟡 BETA

`LAST` returns the final element of a list.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
LAST(list)
```

## Example

```basic
LAST(items)
```

## What it does

`LAST` is a registered engine function used as a call expression; it reads the last element of a list.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Registered as an engine function, not a statement (`crates/botbasic_core/src/keywords/last.rs`).

## Related

- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

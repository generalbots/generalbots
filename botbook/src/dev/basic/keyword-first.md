# FIRST Keyword 🟡 BETA

`FIRST` returns the first element of a list.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
FIRST(list)
```

## Example

```basic
FIRST(items)
```

## What it does

`FIRST` is a registered engine function used as a call expression; it reads element zero of a list.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Registered as an engine function, not a statement (`crates/botbasic_core/src/keywords/first.rs`).

## Related

- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

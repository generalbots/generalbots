# FILTER 🟡 BETA

`FILTER` selects list items whose field matches a value.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
FILTER list, "field", "value"
```

## Example

```basic
FILTER orders, "status", "open"
```

## What it does

`FILTER` walks a list and keeps the items where the named field equals the supplied value.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.

## Related

- [FIND](./keyword-find.md)
- [MAP](./keyword-map.md)
- [FOR EACH](./keyword-for-each.md)
- [AGGREGATE](./keyword-aggregate.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

# AGGREGATE 🟡 BETA

`AGGREGATE` reduces a list field to a single value.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
AGGREGATE list, "field", "sum"
```

## Example

```basic
AGGREGATE orders, "total", "sum"
```

## What it does

`AGGREGATE` applies an operation such as `sum` to one field of a list and returns the result.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- The operation name is passed as an argument — only operations implemented by the runtime are valid.

## Related

- [FIND](./keyword-find.md)
- [GROUP BY](./keyword-group-by.md)
- [FILTER](./keyword-filter.md)
- [MAP](./keyword-map.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

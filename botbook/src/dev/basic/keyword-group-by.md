# GROUP BY 🟡 BETA

`GROUP BY` groups a list by a field.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
GROUP BY list, "field"
```

## Example

```basic
GROUP BY orders, "customer"
```

## What it does

`GROUP BY` partitions a list on the value of one field and returns the groups.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.

## Related

- [AGGREGATE](./keyword-aggregate.md)
- [PIVOT](./keyword-pivot.md)
- [FILTER](./keyword-filter.md)
- [FIND](./keyword-find.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

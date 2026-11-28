# GET Keyword 🟡 BETA

`GET` reads records from a table.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
GET FROM table WHERE condition
```

## Example

```basic
GET FROM customers WHERE status = "active"
```

## What it does

`GET` queries a bot table and returns the matching rows. The registered form names the table and a condition.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- The exact clause grammar is fixed by the runtime; see the generated data reference for the full form.

## Related

- [`FIND`](./keyword-find.md)
- [`FORMAT`](./keyword-format.md)
- [`PRINT`](./keyword-print.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

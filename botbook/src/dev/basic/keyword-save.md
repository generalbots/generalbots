# SAVE 🟡 BETA

`SAVE` writes a record to a table.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
SAVE record TO table
```

## Example

```basic
SAVE customer TO customers
```

## What it does

`SAVE` inserts or updates a record in a bot table, returning the stored row.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.

## Related

- [INSERT](./keyword-insert.md)
- [UPDATE](./keyword-update.md)
- [DELETE](./keyword-delete.md)
- [FIND](./keyword-find.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

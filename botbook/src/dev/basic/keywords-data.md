# Data Operations 🟡 BETA

Data operations read, filter and write bot tables through registered keywords.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Example

```basic
GET FROM customers WHERE status = "active"
```

## What it does

The catalog exposes `GET`, `FIND`, `FILTER`, `FIRST`, `LAST`, `GROUP BY`, `AGGREGATE`, `INSERT`, `UPDATE`, `DELETE`, `SAVE`, `JOIN`, `MAP`, `MERGE` and `PIVOT`.

## Keyword → effect

| Keyword | Effect |
|---|---|
| `GET` | Query rows |
| `FIND` | Search a table |
| `FILTER` | Select list items by field |
| `SAVE` | Write a record |
| `AGGREGATE` | Reduce a field |

## Limits

- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- Listed in the closed keyword catalog in `botserver/src/basic/keywords/mod.rs`; the runtime reference publishes no exact signature for it, so this page does not invent one.
- `GET` has an exact published signature; the other names in this family do not.

## Related

- [SAVE](./keyword-save.md)
- [INSERT](./keyword-insert.md)
- [UPDATE](./keyword-update.md)
- [DELETE](./keyword-delete.md)
- [MERGE](./keyword-merge.md)
- [FILL](./keyword-fill.md)
- [MAP](./keyword-map.md)
- [FILTER](./keyword-filter.md)
- [AGGREGATE](./keyword-aggregate.md)
- [JOIN](./keyword-join.md)
- [PIVOT](./keyword-pivot.md)
- [GROUP BY](./keyword-group-by.md)
- [TABLE](./keyword-table.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

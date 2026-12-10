# PIVOT 🟡 BETA

`PIVOT` sums a numeric field for each value of a grouping field. It is a
two-column rollup, not a general cross-tabulation.

## Syntax

```basic
result = PIVOT data, "row_field", "value_field"
```

## Behaviour

For every record, `PIVOT` reads `row_field` as the group key and adds
`value_field` (parsed as a number, default `0`) to that group's total. The
result is an array of maps with two keys: the original `row_field` name and the
original `value_field` name.

```basic
sales = FIND "sales", "year=2025"
totals = PIVOT sales, "region", "amount"

FOR EACH row IN totals
    TALK row.region + ": " + row.amount
NEXT
```

## Limits

- There are exactly three arguments. A separate column field, an aggregate
  name, and `PIVOT data, row, column, value, "AVG"` are not registered.
- The only aggregate is `SUM`; use `AGGREGATE` for count, average, minimum or
  maximum.
- Rows whose `row_field` is missing are grouped under the empty string.
  `value_field` values that do not parse as numbers count as `0`.
- Group order is not guaranteed because the implementation uses a `HashMap`.

Implementation: `botserver/crates/botbasic_data/src/keywords/data_operations/execute_filter.rs`
(`execute_pivot`), registered in `register_pivot_keyword.rs`.

See also [AGGREGATE](./keyword-aggregate.md) and
[the generated data reference](./generated/data.md).

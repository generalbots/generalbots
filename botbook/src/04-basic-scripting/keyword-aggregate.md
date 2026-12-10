# AGGREGATE 🟡 BETA

> **Reference lookup.** The authoritative signature, status and source file for this keyword are in the [generated BASIC reference](/04-basic-scripting/generated/index.html). The notes below are hand-written usage; where they disagree with the generated reference or the code, the generated reference and the code win.

`AGGREGATE` reduces an array of records to one number. It is the arithmetic
counterpart of `FILTER`: load rows with `FIND` or `FILTER`, then aggregate one
numeric field.

## Syntax

```basic
result = AGGREGATE "SUM", rows, "amount"
result = AGGREGATE "COUNT", rows, "amount"
```

The three arguments are the operation, the data, and the field name, in that
order. The operation is a string (case-insensitive) and the field is read from
each record.

## Operations

| Operation | Result |
|---|---|
| `SUM` | total of the numeric values |
| `AVG` / `AVERAGE` | arithmetic mean (0 for an empty set) |
| `COUNT` | number of numeric values found |
| `MIN` | smallest numeric value |
| `MAX` | largest numeric value |

Any other operation is a runtime error. `COUNT` counts values that parse as
numbers, not rows, so a field that is empty on some records yields a smaller
count than the row count.

## Example

```basic
orders = FIND "orders", "status=completed"
total = AGGREGATE "SUM", orders, "amount"
average = AGGREGATE "AVG", orders, "amount"
count = AGGREGATE "COUNT", orders, "amount"

TALK "Orders: " + count + ", total: " + total + ", average: " + average
```

## Limits

- The data argument is an in-memory array. A table name is not a valid data
  argument; call `FIND` first.
- There is no `WHERE` clause inside `AGGREGATE`. Filter before aggregating.
- Only numeric fields are aggregated; values that do not parse as numbers are
  skipped.

Implementation: `botserver/crates/botbasic_data/src/keywords/data_operations/execute_filter.rs`
(`execute_aggregate`), registered in `register_delete_keyword.rs`.

# UPDATE 🟡 BETA

`UPDATE` changes existing rows that match a filter. The update values are a
record map; the filter is a string.

## Syntax

```basic
rows = UPDATE "table", "filter", #{ field: value, other: value }
```

The filter uses the same `field=value` syntax as `FIND` and `DELETE`, for
example `"id=123"` or `"status=pending"`. Only the fields present in the map are
written; an empty value becomes `NULL`.

`UPDATE` returns the number of affected rows as an integer. It does not return
the updated records.

## Example

```basic
changed = UPDATE "orders", "id=" + order_id, #{
    status: "shipped",
    shipped_at: NOW(),
    tracking_number: tracking_id
}
TALK "Updated " + changed + " order(s)"
```

## Limits

- There is no SQL-shaped `UPDATE table SET ... WHERE ...` grammar and no
  `ON connection` clause. Write the filter as the second argument and the
  values as the third.
- The filter is parsed and interpolated into the SQL string. Do not pass raw
  user input as the filter; validate it first.
- An update that matches no row returns `0`, not an error.

Implementation: `botserver/crates/botbasic_data/src/keywords/data_operations/query_table_field.rs`
(`execute_update`), registered in the same module.

See also [SET](./keyword-set.md), [DELETE](./keyword-delete.md) and
[the generated data reference](./generated/data.md).

# SET 🟡 BETA

`SET` updates columns in matching rows. It is the string-oriented sibling of
`UPDATE`: the assignments arrive as one `"column=value, ..."` string instead of
a record map.

## Syntax

```basic
rows = SET "table", "filter", "column=value, other=value"
```

`SET` parses the third argument into `column = $n` placeholders, appends the
filter to the `WHERE` clause, and executes the update. It returns the number of
affected rows.

```basic
changed = SET "orders", "status=pending", "status=processing, updated_at=" + NOW()
TALK "Updated " + changed + " row(s)"
```

## Limits

- There is no `SET name = expression` variable-assignment form in the runtime;
  use ordinary BASIC assignment (`name = expression`).
- Column names are restricted to ASCII letters, digits and `_`. Each assignment
  must contain exactly one `=`.
- Values are interpolated into the statement; do not assemble the assignment
  string from untrusted input.
- For structured updates prefer `UPDATE "table", "filter", #{ ... }`.

Implementation: `botserver/crates/botbasic_data/src/keywords/set.rs`
(`execute_set`).

See also [UPDATE](./keyword-update.md) and
[the generated data reference](./generated/data.md).

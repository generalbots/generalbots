# SAVE 🟡 BETA

`SAVE` inserts or updates one row. The row is identified by an `id` field inside
the record map, not by a separate argument.

## Syntax

```basic
SAVE "table", #{ id: id, name: name, email: email }
```

The two arguments are the table name and the record. `SAVE` builds an
`INSERT ... ON CONFLICT (id) DO UPDATE`, so a new `id` inserts and an existing
`id` updates the other fields. Empty values are written as `NULL`.

The compiler also accepts a positional form where the variable names match the
table's columns:

```basic
SAVE "customers", id, name, email
```

It rewrites that line into a map before evaluation. Columns whose names do not
match a variable are left out; the rewrite does not invent a separate `id`
argument.

## Example

```basic
record = #{ id: customer_id, name: customer_name, email: customer_email }
SAVE "customers", record
TALK "Saved customer " + customer_id
```

## Limits

- The table must have an `id` primary key; the upsert is keyed on `id`.
- `SAVE` writes the bot's PostgreSQL database. There is no `ON connection`
  clause.
- Table triggers registered with `ON ... OF` run after the write.
- A positional `SAVE` silently drops variables that do not match a column, so
  prefer the map form when the schema matters.

Implementation: `botserver/crates/botbasic_data/src/keywords/data_operations/register_pivot_keyword.rs`
(`execute_save`); the positional rewrite is in
`botserver/crates/botbasic_compiler/src/save_conversion/`.

## SAVE FROM UNSTRUCTURED

`SAVE FROM UNSTRUCTURED "table", text` extracts one record from free text with
the bot LLM and inserts it into `table`. It is a different verb from `SAVE`: the
compiler rewrites it to `save_from_unstructured(table, text)`, which returns the
new record id (or an `ERROR:` string). The same verb spelled `SAVE_FROM_UNSTRUCTURED`
in older scripts is accepted.

```basic
id = SAVE FROM UNSTRUCTURED "leads", "Maria Silva, ACME, maria@acme.test"
```

The table must exist and the session role needs write access. The schema drives
the extraction prompt; columns the model cannot fill are left at their defaults.

See also [INSERT](./keyword-insert.md), [UPDATE](./keyword-update.md) and
[the generated data reference](./generated/data.md).

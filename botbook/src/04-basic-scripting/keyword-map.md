# MAP 🟡 BETA

`MAP` renames keys in every record of an array. It is not a general
`map(expression)` operator: the second argument is a comma-separated list of
`old->new` pairs.

## Syntax

```basic
rows = MAP data, "old_key->new_key, other_key->renamed"
```

The first argument must be an array of objects. Pairs with no `->` are ignored;
keys not named in the list are copied unchanged. Records that are not objects
produce an empty result map for that element.

## Example

```basic
users = FIND "users", "status=active"
rows = MAP users, "name->full_name, email->address"

FOR EACH row IN rows
    TALK row.full_name + " <" + row.address + ">"
NEXT
```

## Limits

- The second argument is a mapping string, not an expression. `MAP(rows, "item * 1.1")`
  is not evaluated; it has no `->`, so nothing is renamed.
- There is no field-extraction form. Select the field after mapping, or read it
  from each record directly.
- The original array is not modified.

Implementation: `botserver/crates/botbasic_data/src/keywords/data_operations/execute_insert.rs`
(`execute_map`), registered in `register_delete_keyword.rs`.

See also [FILTER](./keyword-filter.md), [FOR EACH](./keyword-for-each.md) and
[the generated data reference](./generated/data.md).

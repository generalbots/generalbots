# MERGE 🟡 BETA

`MERGE` has two unrelated meanings in BASIC. The data form upserts records into
a table; the workflow form marks a join point in a parallel workflow.

## Data upsert

```basic
result = MERGE "table", data, "key_column"
```

`data` is an object or an array of objects. For each record, `MERGE` looks up
`key_column`; an existing row is updated with every other field in the record,
and a missing row is inserted. Records without a key are skipped.

The result is a map:

| Field | Meaning |
|---|---|
| `command` | `"merge"` |
| `table`, `key_field` | the arguments echoed back |
| `inserted` | rows inserted |
| `updated` | rows whose key matched and had at least one update |

There is no fourth `update_columns` argument, no `unchanged` counter and no
`total` counter.

```basic
contacts = [
    #{ email: "ana@example.com", name: "Ana" },
    #{ email: "bo@example.com", name: "Bo" }
]
result = MERGE "contacts", contacts, "email"
TALK "inserted " + result.inserted + ", updated " + result.updated
```

## Workflow join

```basic
MERGE "section_name"
```

Inside a `PARALLEL` block this marks the point that waits for every branch
declared in the named section. It does not touch the database.

## Limits

- The data form uses the bot's PostgreSQL connection; the table must exist.
- Key matching is a string comparison, and the key value is interpolated into
  the query. Do not build `key_column` from user input.
- Missing or duplicate keys are not reported as errors.

Implementation: `botbasic_data .../execute_insert.rs` (`execute_merge`) for the
data form and `botbasic_ai/src/keywords/workflow_dag.rs` for the workflow form.

See also [INSERT](./keyword-insert.md), [UPDATE](./keyword-update.md) and
[the generated data reference](./generated/data.md).

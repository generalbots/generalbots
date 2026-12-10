# INSERT 🟡 BETA

> **Reference lookup.** The authoritative signature, status and source file for this keyword are in the [generated BASIC reference](/04-basic-scripting/generated/index.html). The notes below are hand-written usage; where they disagree with the generated reference or the code, the generated reference and the code win.

`INSERT` adds one record to a table and returns the stored row, including any
generated `id`. It is the insert-only sibling of `SAVE`, which decides between
insert and update from an `id` field.

## Syntax

```basic
row = INSERT "enrollments", #{ name: name, email: email, course: course }
```

The two arguments are the table name and the record as an object map. Unlike
`SAVE`, `INSERT` does not look for an `id` field to update an existing row.

## Parameters

| Parameter | Type | Meaning |
|---|---|---|
| `table` | string | target table |
| `record` | object map | column names to values |

The compiler also converts the positional form into this map form before
evaluation, so a script written as `INSERT "t", id, a, b` arrives at the same
handler with the values packed into a record.

## Access and triggers

Before the write, `check_table_access` enforces the table's write permission for
the session's roles. After the write, table triggers run the `INSERT` handlers
registered for that table (`ON INSERT OF`), so a tool does not have to call the
follow-up itself.

## Example

```basic
data = #{
    name: customer_name,
    email: customer_email,
    created: NOW()
}
row = INSERT "customers", data
TALK "Created customer " + row.id
```

## Limits

- There is no `INSERT INTO … WITH …` grammar and no `ON connection` clause; the
  connection is the bot's database. `INSERT` takes exactly the table and the
  record map.
- The table must exist and the session must hold write access, or the keyword
  returns an access error instead of writing.

Implementation:
`botserver/crates/botbasic_data/src/keywords/data_operations/query_table_field.rs`.

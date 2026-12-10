# JOIN 🟡 BETA

> **Reference lookup.** The authoritative signature, status and source file for this keyword are in the [generated BASIC reference](/04-basic-scripting/generated/index.html). The notes below are hand-written usage; where they disagree with the generated reference or the code, the generated reference and the code win.

`JOIN` combines two arrays of records on a shared key. It is an in-memory inner
join: every left record is matched against right records whose key field has the
same value, and each match produces one output record.

## Syntax

```basic
rows = JOIN left, right, "customer_id"
```

The three arguments are the left array, the right array, and the key field name.

## Semantics

| Behaviour | Detail |
|---|---|
| Match | equality of the key field, compared as text |
| Output | one record per match; a left record with several right matches appears several times |
| Field collision | the left record's field wins; the right field is not copied over it |
| No match | the left record is dropped (inner join, not a left join) |

## Example

```basic
orders = FIND "orders", "status=open"
customers = FIND "customers", "active=true"

enriched = JOIN orders, customers, "customer_id"

FOR EACH row IN enriched
    TALK row.customer_id + " — " + row.name + " — " + row.total
NEXT row
```

## Limits

- `JOIN` is not a string concatenation function. To turn an array into text,
  build the string in a loop, or use the language's array helpers; the
  three-argument `JOIN` is the record join above.
- Both arguments must be arrays of records. The key must exist on both sides; a
  record without the key is skipped.
- The result is held in memory. Bound the input with `FIND … LIMIT` when the
  tables can be large.

Implementation:
`botserver/crates/botbasic_data/src/keywords/data_operations/execute_filter.rs`
(`execute_join`).

# SYNCHRONIZE 🟡 BETA

`SYNCHRONIZE` is advertised as an ETL keyword, but the registration is an empty
function. Calling it today does nothing and returns no result.

## Status

```basic
SYNCHRONIZE "/api/customers", "customers", "id", "page", "limit"
```

| Piece | Status |
|---|---|
| `register_synchronize_keywords` | present, body is `{}` |
| config/transform/conflict types | defined in the module |
| runtime registration | none |

The module documents a five-argument form and defines `SynchronizeConfig`,
`TransformConfig`, `ConflictResolution` and `SyncResult`, but
`register_synchronize_keywords` has an empty body, so no custom syntax is
installed. The generated reference has no `SYNCHRONIZE` row for the same
reason.

## What to use instead

- `GET` / `FIND` to read an endpoint or table.
- `MERGE "table", data, "key"` to upsert fetched records.
- A scheduled tool (`SET SCHEDULE`) plus `POST` for the outbound call.

Do not ship a script that relies on pagination, transforms or conflict
resolution through this keyword until the registration is implemented and the
generated reference shows a signature.

Implementation: `botserver/crates/botbasic_system/src/keywords/synchronize/register_synchronize_keywords.rs`.

See also [MERGE](./keyword-merge.md) and
[the generated system reference](./generated/system.md).

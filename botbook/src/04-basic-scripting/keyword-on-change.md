# ON CHANGE 🟡 BETA

`ON CHANGE` is listed by the compiler's directive table, but no runtime handler
registers a folder monitor. A script that starts with `ON CHANGE` is not a
working file watcher today.

## Status

| Form | Registered? |
|---|---|
| `ON CHANGE "path"` | no |
| `ON CHANGE "path" EVENTS "create,modify"` | no |

The name appears in `get_all_keywords()` and in the mutually-exclusive trigger
table, which is why it looks implemented. Search the compiler and the runtime
for a `register_custom_syntax(["ON", "CHANGE", …])` call and you will not find
one.

## What to use instead

- Scheduled polling: `SET SCHEDULE "0 * * * *"` and compare a folder listing
  with the previous run.
- Webhook delivery: `WEBHOOK "endpoint"` if the storage provider can call out.
- `ON UPDATE OF "table"` for database changes.

Do not copy the folder-monitor examples that name Google Drive, OneDrive or
Dropbox event types; those tables and callbacks do not exist in this tree.

See [the generated control reference](./generated/control.md) and
[SET SCHEDULE](./keyword-set-schedule.md).

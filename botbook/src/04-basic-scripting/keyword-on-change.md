# ON CHANGE 🟡 BETA

`ON CHANGE` has a `Directive` enum variant and a row in the compiler's
mutually-exclusive trigger table, but the preprocessor never matches or inserts
it. No runtime handler registers a folder monitor either. A script that starts
with `ON CHANGE` is not a working file watcher today.

## Status

| Form | Registered? |
|---|---|
| `ON CHANGE "path"` | no |
| `ON CHANGE "path" EVENTS "create,modify"` | no |

`get_all_keywords()` no longer advertises the name. The only remaining trace is
the unused enum variant in `basic_errors.rs`, which is why it still looks
implemented in the trigger table. Search the compiler for
`Directive::OnChange` and the runtime for a `register_custom_syntax(["ON",
"CHANGE", …])` call and you will find neither.

## What to use instead

- Scheduled polling: `SET SCHEDULE "0 * * * *"` and compare a folder listing
  with the previous run.
- Webhook delivery: `WEBHOOK "endpoint"` if the storage provider can call out.
- `ON UPDATE OF "table"` for database changes.

Do not copy the folder-monitor examples that name Google Drive, OneDrive or
Dropbox event types; those tables and callbacks do not exist in this tree.

See [the generated control reference](./generated/control.md) and
[SET SCHEDULE](./keyword-set-schedule.md).

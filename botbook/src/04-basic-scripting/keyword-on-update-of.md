# ON UPDATE OF 🟡 BETA

`ON UPDATE OF` is a compile-time directive that registers a table trigger. It
must be a top-level line in the script, not a runtime statement inside an
expression.

## Syntax

```basic
ON UPDATE OF "table_name"
```

The script containing the line becomes the trigger script. A second form names
another script explicitly:

```basic
ON UPDATE OF "table_name" DO CALL "handler_script"
```

## Behaviour

The compiler resolves the bot and branch, removes old trigger rows for the
table, and inserts `system_automations` rows for insert, update and delete. The
trigger then runs the named script through `execute_script` with trigger context
fields such as `trigger_record_id`, `trigger_old_status` and
`trigger_new_status`.

Use `CALL "handler_script"` inside the handler to run another tool by name.

## Limits

- Only one trigger directive is allowed per script. `SET SCHEDULE`, `WEBHOOK`,
  `ON EMAIL`, `ON CHANGE` and `ON UPDATE OF` are mutually exclusive and produce
  compiler error `E-BAS-0001`.
- The bare form uses the current script's name; the `DO CALL` form uses the
  quoted script. The script must be in the bot's `.gbdialog`.
- Recompiling replaces the trigger rows for the table, so an out-of-band
  registration is not preserved.

Implementation: `botserver/crates/botbasic_compiler/src/preprocess_basic.rs`
and `botserver/crates/botbasic_system/src/keywords/on_update.rs`.

See also [ON](./keyword-on.md) and
[the generated control reference](./generated/control.md).

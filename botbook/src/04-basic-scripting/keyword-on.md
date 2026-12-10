# ON 🟡 BETA

`ON <trigger> OF "<table>"` registers a database trigger for the current bot
branch and returns the number of rows written.

## Syntax

```basic
ON INSERT OF "orders"
ON UPDATE OF "orders"
ON DELETE OF "orders"
```

The trigger type is one of `INSERT`, `UPDATE`, `DELETE` (case-insensitive). The
table name is quoted. The script is registered as
`<table>_<trigger>.bas` and is executed when the matching write happens.

The return value is an integer row count. An unknown trigger type raises a
runtime error.

## Example

```basic
ON INSERT OF "orders"
TALK "New order received"
```

The script named by the registration is what runs; the `TALK` in the same file
is not a callback body that is re-entered for each event. Put the reaction in
the trigger script.

## Limits

- `ON` is not a general event bus. There is no `ON EVENT` registration with a
  filter argument here; `ON EVENT "name"` is a separate compiler directive.
- Trigger rows are branch-scoped and idempotent on
  `(bot_id, kind, param)`.
- Do not combine `ON UPDATE OF` with another trigger directive in the same
  script (`E-BAS-0001`).
- The old `ON INSERT OF` example that expects the surrounding `TALK` to run on
  every insert is misleading: the registered script is the handler.

Implementation: `botserver/crates/botbasic_system/src/keywords/on.rs`
(`on_keyword`, `execute_on_trigger`).

See also [ON UPDATE OF](./keyword-on-update-of.md) and
[the generated control reference](./generated/control.md).

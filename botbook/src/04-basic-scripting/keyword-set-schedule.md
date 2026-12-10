# SET SCHEDULE 🟡 BETA

`SET SCHEDULE` is a compile-time directive that turns the script into a cron
job. The compiler stores the schedule; the runtime does not evaluate the line.

## Syntax

```basic
SET SCHEDULE "0 9 * * 1"
```

The argument is a cron expression (five fields: minute, hour, day of month,
month, day of week). The value is registered against the script that contains
the directive.

```basic
SET SCHEDULE "*/15 * * * *"
TALK "This tool runs every 15 minutes"
```

## Limits

- The runtime accepts a cron string. Natural-language phrases such as
  `"every hour"` are not converted by the current compiler; use `0 * * * *`.
- The script may contain only one trigger directive. `SET SCHEDULE`,
  `ON UPDATE OF`, `WEBHOOK`, `ON EMAIL` and `ON CHANGE` conflict
  (`E-BAS-0001`).
- A scheduled tool is still a normal tool: it can be called directly, and the
  LLM may call it unless its `PARAM`/`DESCRIPTION` headers say otherwise.

Implementation: the directive is consumed in
`botserver/crates/botbasic_compiler/src/preprocess_basic.rs`; the conflict table
is `basic_errors.rs`.

See also [CREATE TASK](./keyword-create-task.md) and
[the generated control reference](./generated/control.md).

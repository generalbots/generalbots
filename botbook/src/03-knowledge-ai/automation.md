# Automation

Bots run work without a user in two ways: a script schedule (`SET SCHEDULE`)
and table or event triggers (`ON UPDATE OF`, `ON EMAIL`, `WEBHOOK`). The
Automations app is the operator-facing scheduler described in
[Automations](./../07-user-interface/apps/automations.md); this page covers the
script-side mechanism.

## SET SCHEDULE

`SET SCHEDULE "0 9 * * 1-5"` registers the current script for periodic
execution. The BASIC preprocessor extracts the expression and creates or
updates a `system_automations` row (`kind = Scheduled`, `param` = script name,
branch-scoped). Removing the line deletes the row on the next compile, and
the row is branch-scoped, so deleting the branch removes it. A six-field cron is normalised to five fields.

The classic scheduler in `botcore/src/automation/mod.rs` ticks every 60
seconds, reads active scheduled rows, and runs a due script in an `Automation`
session. It updates `last_triggered` after the run and skips a row whose
`last_triggered` is under a minute old, so the minimum granularity is one
minute. A failure is logged and not retried, and one failing row does not stop
the others. Rows are branch-scoped: the executor resolves the org and branch
from the owning bot and refuses a mismatch rather than guessing a tenant.

## Event triggers

`ON UPDATE OF "table"` (optionally `DO CALL "script"`), `ON EMAIL` and
`WEBHOOK` register the same `system_automations` table with a different
`kind`; the trigger row points at the script that runs. The tool being
compiled is the tool that runs, and `ON EVENT` takes only the event name.

## Operational notes

- A scheduled script has no user session, so `TALK` has no recipient; write the
  result to bot memory, a file or a channel instead.
- The scheduler reads the compiled `.ast`; a script that has never compiled
  does not run.
- `system_automations` is the audit surface: `is_active`, `schedule`, `param`,
  `last_triggered` and `kind` describe each row.

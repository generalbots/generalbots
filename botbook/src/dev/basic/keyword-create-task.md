# CREATE TASK 🟡 BETA

`CREATE TASK` creates a task record.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
CREATE TASK "title", "assignee", "due", project
```

## Example

```basic
CREATE TASK "Review contract", "ana", "2026-12-01", project
```

## What it does

`CREATE TASK` registers a task with a title, assignee, due value and project.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Available only when the `tasks` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [BOOK](./keyword-book.md)
- [SET SCHEDULE](./keyword-set-schedule.md)
- [SEND MAIL](./keyword-send-mail.md)
- [ADD MEMBER](./keyword-add-member.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

# SET SCHEDULE 🟡 BETA

`SET SCHEDULE` registers a script to run on a cron schedule.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
SET SCHEDULE "0 9 * * 1"  ' cron, set by the platform for scheduled intents
```

## Example

```basic
SET SCHEDULE "0 9 * * 1"
```

## What it does

`SET SCHEDULE` associates the current tool with a cron expression so the platform runs it on that cadence.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- The platform sets the schedule for scheduled intents; the expression is a cron string.

## Related

- [GET BOT MEMORY](./keyword-get-bot-memory.md)
- [SET BOT MEMORY](./keyword-set-bot-memory.md)
- [SEND MAIL](./keyword-send-mail.md)
- [GET](./keyword-get.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

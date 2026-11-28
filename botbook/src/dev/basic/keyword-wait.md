# WAIT Keyword 🟡 BETA

`WAIT` pauses a script for a number of seconds.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
WAIT seconds
```

## Example

```basic
WAIT 5
```

## What it does

`WAIT` suspends execution for the given interval before the next statement runs.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- In RUNTIME mode a wait holds the script thread; see [Execution Modes](./execution-modes.md).

## Related

- [Execution Modes](./execution-modes.md)
- [`SET SCHEDULE`](./keyword-set-schedule.md)
- [`PRINT`](./keyword-print.md)
- [`TALK`](./keyword-talk.md)
- [`HEAR`](./keyword-hear.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

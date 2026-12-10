# WAIT 🟡 BETA

`WAIT seconds` pauses the script thread. It is capped at 300 seconds.

## Syntax

```basic
WAIT 5
WAIT 0.5
```

The argument must be a non-negative integer or float. The call sleeps for the
requested duration and returns `"Waited <n> seconds"`. A negative value raises
an error; a value above 300 is silently capped at 300.

## Example

```basic
TALK "Checking again in five seconds"
WAIT 5
result = GET "https://api.example.com/status"
```

## Limits

- `WAIT` blocks the script thread; it is not an asynchronous timer. Long waits
  occupy a worker.
- The maximum is 300 seconds regardless of the argument.
- There is no `WAIT FOR EVENT` registration in the core `WAIT` keyword; events
  have their own timeout form in the AI crate.
- For recurring work use `SET SCHEDULE`, not a loop of `WAIT`.

Implementation: `botserver/crates/botbasic_core/src/keywords/wait.rs`.

See also [SET SCHEDULE](./keyword-set-schedule.md) and
[the generated control reference](./generated/control.md).

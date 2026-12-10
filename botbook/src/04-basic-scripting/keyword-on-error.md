# ON ERROR 🟡 BETA

`ON ERROR` comes in three forms: `RESUME NEXT`, `GOTO 0`, and a block handler.
Only `RESUME NEXT` and the block form actually suppress or route an error.

## Syntax

```basic
ON ERROR RESUME NEXT
ON ERROR GOTO 0
ON ERROR (handler block)
```

`ON ERROR RESUME NEXT` sets a thread-local flag and clears the last error. When
a keyword fails, the failure is recorded and execution continues. Test it with
`IF ERROR THEN` (or `ERROR`), read the text with `ERROR MESSAGE`, and clear it
with `CLEAR ERROR`. `ON ERROR GOTO 0` disables resume-next mode.

## Example

```basic
ON ERROR RESUME NEXT
MOVE "inbox/report.pdf", "archive/report.pdf"

IF ERROR THEN
    TALK "Move failed: " + ERROR MESSAGE
    CLEAR ERROR
ELSE
    TALK "Moved"
END IF
```

## Limits

- `ON ERROR GOTO <label>` with a non-zero label only logs the label. The runtime
  does not jump to a BASIC label; use the block form or `RESUME NEXT` plus
  `IF ERROR THEN`.
- The block form is registered as `["ON", "ERROR", "$block$"]`; a failed
  handler re-raises. It is not a labelled `GOTO` construct.
- `PRINT` is not a user-facing output; use `TALK` in the handler.
- Error state is per script thread and is cleared at the start of
  `ON ERROR RESUME NEXT`.

Implementation: `botserver/crates/botbasic_core/src/keywords/errors/on_error.rs`
and `botserver/crates/botbasic_core/src/keywords/dag.rs`.

See also [the generated control reference](./generated/control.md).

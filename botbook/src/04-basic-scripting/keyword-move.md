# MOVE 🟡 BETA

`MOVE` renames an object in the bot's drive. It copies the object and then
deletes the source; it does not return a result object.

## Syntax

```basic
MOVE "old/path", "new/path"
```

Both arguments are object keys relative to the bot's `.gbdrive`. The keyword
returns unit on success and raises a runtime error on failure. Sources or
destinations beginning with `account://` use the connected-account path, which
downloads and re-uploads the bytes.

## Example

```basic
MOVE "inbox/report.pdf", "archive/2026/report.pdf"
TALK "Report archived"
```

## Limits

- `MOVE` is copy-then-delete, not an atomic rename. If the delete fails, the
  copy has already happened.
- Paths are validated by the drive location; parent traversal (`../`) and
  absolute paths are rejected.
- The call has a 60-second timeout. A large cross-provider move can hit it.
- The old `MOVE source TO destination` spelling is not registered. Use the
  comma form.

Implementation: `botserver/crates/botbasic_system/src/keywords/file_ops/handlers/register_copy_keyword.rs`
(`register_move_keyword`) and `file_ops/copy_move.rs` (`execute_move`).

See also [COPY](./keyword-copy.md), [WRITE](./keyword-write.md) and
[the generated files reference](./generated/files.md).

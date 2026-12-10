# WRITE 🟡 BETA

`WRITE` stores text as an object in the bot's drive. The path comes first and
the content second.

## Syntax

```basic
WRITE "path/to/file.txt", content
```

A string is written as-is. Any other value is serialized to JSON before it is
stored. Parent directories are part of the object key and need no separate
creation step.

```basic
report = "# Sales\n\nTotal: " + total
WRITE "reports/sales.md", report
```

## Limits

- There is no `WRITE content TO "path"` form, no `AS TABLE`, no `AS LINES` and
  no `APPEND` flag. A second write replaces the object.
- `WRITE` returns unit; it does not return the path or a confirmation object.
- The object is written through the configured drive repository, not to the host
  filesystem. Paths with `../` or a leading `/` are rejected.
- Binary output such as PDFs is produced by the keyword that owns the format
  (`GENERATE PDF`), not by `WRITE`.

Implementation: `botserver/crates/botbasic_system/src/keywords/file_ops/handlers/trap_or_raise.rs`
(`register_write_keyword`) and `file_ops/basic_io.rs` (`execute_write`).

See also [READ](./keyword-read.md), [MOVE](./keyword-move.md) and
[the generated files reference](./generated/files.md).

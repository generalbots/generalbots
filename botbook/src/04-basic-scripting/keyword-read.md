# READ 🟡 BETA

`READ` returns the UTF-8 text of an object in the bot's drive.

## Syntax

```basic
content = READ "path/to/file.txt"
```

The path is relative to the bot's `.gbdrive`. The call reads the object through
the configured drive repository and fails if the object is missing or is not
valid UTF-8.

## Example

```basic
template = READ "templates/welcome.md"
TALK template
```

## Limits

- `READ` takes one argument. There is no `READ FILE` registration; `READ TEXT`
  is a different keyword for extracting text from PDFs and other documents.
- Binary files cannot be read with `READ`; use the document/media tool that
  matches the format.
- Paths are checked by the drive location, so `../` and absolute paths are
  rejected.
- A missing object raises an error; it does not return an empty string.

Implementation: `botserver/crates/botbasic_system/src/keywords/file_ops/handlers/trap_or_raise.rs`
(`register_read_keyword`) and `file_ops/basic_io.rs` (`execute_read`).

See also [WRITE](./keyword-write.md), [LIST](./keyword-list.md) and
[the generated files reference](./generated/files.md).

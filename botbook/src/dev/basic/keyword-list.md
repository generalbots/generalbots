# LIST 🟡 BETA

`LIST` enumerates files in a folder.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
LIST "folder"
```

## Example

```basic
LIST "inbox"
```

## What it does

`LIST` returns the entries stored under the named folder path.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Available only when the `drive` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [READ](./keyword-read.md)
- [WRITE](./keyword-write.md)
- [COPY](./keyword-copy.md)
- [MOVE](./keyword-move.md)
- [DELETE FILE](./keyword-delete-file.md)
- [UPLOAD](./keyword-upload.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

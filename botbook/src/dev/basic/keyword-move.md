# MOVE 🟡 BETA

`MOVE` relocates a file in bot storage.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
MOVE "old/path", "new/path"
```

## Example

```basic
MOVE "inbox/a.pdf", "archive/a.pdf"
```

## What it does

`MOVE` changes the path of an existing file from source to destination.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Available only when the `drive` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [COPY](./keyword-copy.md)
- [DELETE FILE](./keyword-delete-file.md)
- [READ](./keyword-read.md)
- [WRITE](./keyword-write.md)
- [LIST](./keyword-list.md)
- [UPLOAD](./keyword-upload.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

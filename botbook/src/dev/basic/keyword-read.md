# READ 🟡 BETA

`READ` loads the contents of a file.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
content = READ "path"
```

## Example

```basic
content = READ "inbox/report.txt"
```

## What it does

`READ` returns the bytes of the named file. `READ TEXT` is a separate registered form for document text extraction.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Available only when the `drive` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [WRITE](./keyword-write.md)
- [LIST](./keyword-list.md)
- [DOWNLOAD](./keyword-download.md)
- [UPLOAD](./keyword-upload.md)
- [DELETE FILE](./keyword-delete-file.md)
- [GET](./keyword-get.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

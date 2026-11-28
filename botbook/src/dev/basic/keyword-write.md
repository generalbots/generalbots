# WRITE 🟡 BETA

`WRITE` writes content to a file.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
WRITE "path", content
```

## Example

```basic
WRITE "out/report.txt", content
```

## What it does

`WRITE` stores the given content at the named path in bot storage.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Available only when the `drive` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [READ](./keyword-read.md)
- [LIST](./keyword-list.md)
- [DELETE FILE](./keyword-delete-file.md)
- [COPY](./keyword-copy.md)
- [MOVE](./keyword-move.md)
- [UPLOAD](./keyword-upload.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

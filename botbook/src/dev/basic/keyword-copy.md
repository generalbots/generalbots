# COPY 🟡 BETA

`COPY` copies a file from one path to another.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
COPY "from", "to"
```

## Example

```basic
COPY "inbox/a.pdf", "archive/a.pdf"
```

## What it does

`COPY` duplicates a file in the bot file storage at the destination path.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Available only when the `drive` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [MOVE](./keyword-move.md)
- [DELETE FILE](./keyword-delete-file.md)
- [READ](./keyword-read.md)
- [WRITE](./keyword-write.md)
- [LIST](./keyword-list.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

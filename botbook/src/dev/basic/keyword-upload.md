# UPLOAD 🟡 BETA

`UPLOAD` stores data as a file in bot storage.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
UPLOAD data, "path"
```

## Example

```basic
UPLOAD data, "inbox/input.csv"
```

## What it does

`UPLOAD` writes the supplied data to the destination path.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Available only when the `drive` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [DOWNLOAD](./keyword-download.md)
- [READ](./keyword-read.md)
- [WRITE](./keyword-write.md)
- [LIST](./keyword-list.md)
- [DELETE FILE](./keyword-delete-file.md)
- [COPY](./keyword-copy.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

# DOWNLOAD 🟡 BETA

`DOWNLOAD` fetches a remote file into bot storage.

<img src="../../assets/guides/dev-map.svg" alt="Where BASIC scripting sits in the Developer guide">

## Syntax

```basic
DOWNLOAD "url", "path"
```

## Example

```basic
DOWNLOAD "https://example.com/report.pdf", "inbox/report.pdf"
```

## What it does

`DOWNLOAD` retrieves a URL and writes the bytes to the local path given.

## Limits

- Registered with positional arguments only — the signature shown is the exact form; named arguments are not part of the keyword.
- Available only when the `drive` Cargo feature is enabled (`botserver/src/basic/keywords/mod.rs`).

## Related

- [UPLOAD](./keyword-upload.md)
- [READ](./keyword-read.md)
- [WRITE](./keyword-write.md)
- [LIST](./keyword-list.md)
- [GENERATE PDF](./keyword-generate-pdf.md)
- [Chapter 4: BASIC Scripting](./README.md)
- [Generated BASIC Reference](./generated/index.md)

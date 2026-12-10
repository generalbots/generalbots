# UPLOAD 🟡 BETA

`UPLOAD data, "path"` writes an uploaded file into the bot's drive.

## Syntax

```basic
path = UPLOAD file, "inbox/report.pdf"
```

`file` is the file value produced by `HEAR ... AS FILE` (or a compatible map
with name/content). The destination is an object key under the bot's
`.gbdrive`. The keyword returns the stored path.

## Example

```basic
HEAR document AS FILE "Upload a PDF"
saved = UPLOAD document, "inbox/" + document.name
TALK "Saved to " + saved
```

## Limits

- `UPLOAD` takes the file value and the destination. The old
  `UPLOAD file TO "path"` spelling is not registered.
- The file must arrive from `HEAR` or the channel adapter; a bare string path is
  not an uploaded file.
- The destination is a drive object path, not a host path. `../` and absolute
  paths are rejected.
- Writing to an existing object replaces it; use a unique name when that matters.

Implementation: `botserver/crates/botbasic_system/src/keywords/file_ops/handlers/register_extract_keyword.rs`
(`register_upload_keyword`) and `file_ops/transfer.rs` (`execute_upload`).

See also [DOWNLOAD](./keyword-download.md), [WRITE](./keyword-write.md) and
[the generated files reference](./generated/files.md).

# DOWNLOAD 🟡 BETA

> **Reference lookup.** The authoritative signature, status and source file for this keyword are in the [generated BASIC reference](/04-basic-scripting/generated/index.html). The notes below are hand-written usage; where they disagree with the generated reference or the code, the generated reference and the code win.

`DOWNLOAD` fetches a URL from the internet and writes the bytes to a path in the
bot's storage. It is a file-transfer keyword, not a link generator.

## Syntax

```basic
local_path = DOWNLOAD "https://example.com/report.pdf", "inbox/report.pdf"
```

The two arguments are the source URL and the destination path in the bot's
storage. The keyword returns the destination path.

## Limits and checks

| Property | Value |
|---|---|
| Request timeout | 60 seconds |
| Maximum size | 64 MiB |
| URL policy | the shared `fetch_user_url` guard refuses unsafe or private targets |
| Destination | written through the bot's storage layer, scoped to the bot |

A failed request, a non-success HTTP status, an oversized body or a refused URL
is an error returned to the script; nothing is written to the destination.

## Example

```basic
path = DOWNLOAD "https://example.com/exports/orders.csv", "inbox/orders.csv"
rows = READ path AS TABLE
TALK "Imported " + LEN(rows) + " rows"
```

## Related

- `EXTRACT` unpacks an archive that is already in storage.
- `UPLOAD` moves a local file into the bot's storage.
- `READ` / `WRITE` read and write a stored file.
- `COPY` / `MOVE` / `LIST` operate on stored paths.

Implementation:
`botserver/crates/botbasic_system/src/keywords/file_ops/register_extract_keyword.rs`
and `file_ops/transfer.rs` (`execute_download`).

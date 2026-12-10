# MERGE PDF 🟡 BETA

`MERGE PDF` concatenates the contents of several drive objects into one output
object. Despite the name it does not merge PDF page trees; it reads each input
as text and writes a combined text file.

## Syntax

```basic
result = MERGE PDF files, "output/path.pdf"
```

`files` is an array of paths or a single path. The result map contains `url`
and `localName` for the written object.

## Example

```basic
files = ["reports/part-1.html", "reports/part-2.html"]
result = MERGE PDF files, "reports/combined.pdf"
TALK "Written to " + result.localName
```

## Limits

- The inputs are read with `READ`, so they must be valid UTF-8. Binary PDFs are
  not concatenated.
- The output is written with `WRITE`; the `.pdf` suffix is conventional, not a
  conversion. Use `GENERATE PDF` when a real PDF is required.
- The call has a 120-second timeout.
- For a real page merge, use an external PDF tool or produce the document from
  a template with `GENERATE PDF`.

Implementation: `botserver/crates/botbasic_system/src/keywords/file_ops/pdf.rs`
(`register_merge_pdf_keyword`, `execute_merge_pdf`).

See also [GENERATE PDF](./keyword-generate-pdf.md) and
[the generated files reference](./generated/files.md).

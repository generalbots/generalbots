# Office Active Content and External References

This policy is the single answer for what happens to macros, scripts, external
links, linked images, embedded objects, interactive fields, calculated values
and unsupported metadata when a document is imported, previewed, indexed,
thumbnailed, exported in the background or reopened offline. It covers Docs,
Sheet, Slides, Project and the shared Office preview.

Implementation: `botserver/crates/botsecurity-core/src/office_active_content/`.
The policy matrix is data (`office_active_content_policy.json`) so the Rust
boundary and the offline Node contract test read the same rows.

## What is never allowed

- No macro, script, OLE/ActiveX object, `altChunk`, iframe, form control, remote
  image or external stylesheet is executed, fetched or resolved by a
  conversion.
- An external reference is never fetched while previewing, indexing,
  thumbnailing, exporting in the background or reopening offline. The only
  links a preview keeps are same-document anchors (`href="#…"`).
- An unknown part type, relationship type or URL scheme is **fail-closed**. The
  converter is not called and the caller must not index, thumbnail or export
  the file.
- Conversion reads the stored bytes; it never rewrites the protected original.
  Import macro stripping produces a new byte sequence before the upload gate,
  and cancelling a conversion leaves the original untouched.

## Approved behavior by feature and surface

`Preserve inert` means cached data may be displayed but is never recalculated,
executed or linked. `Neutralize` keeps the inert label (for example link text)
and drops the active part (the target).

| Feature | Import | Preview / index / thumbnail / background export / offline reopen | Export |
|---|---|---|---|
| Macro (VBA, XLM macro sheet) | Strip and report | Strip and report | Strip and report |
| Script (HTML/JS/VBS/SVG handlers) | Strip and report | Strip and report | Strip and report |
| External link | Refuse the conversion | Neutralize to label + report | Neutralize to label + report |
| Remote/linked image | Refuse the conversion | Strip without fetching + report | Strip without fetching + report |
| Embedded object (OLE, ActiveX, package, altChunk) | Strip and report | Strip and report | Strip and report |
| Interactive field (form control, customUI) | Strip and report | Neutralize to inert text + report | Neutralize to inert text + report |
| Calculated value / calculation chain | Preserve cached value; no recalculation | Preserve cached value; no recalculation | Preserve cached value; no recalculation |
| Unsupported metadata | Omit and report | Preserve inert and report | Preserve inert and report |
| Unknown type or scheme | Fail closed | Fail closed | Fail closed |

The same rows apply to every product family. A part is never treated as
passive merely because a product is expected to use a different format: an
OOXML package is not a Project file, and a Project plan is not an Office
container.

## Classification rules

The package walk reads only entry names and bounded `.rels` XML. It does not
expand XML, images, embedded files or relationship targets.

| Seen in the package | Class |
|---|---|
| `vbaProject.bin`, macrosheets, VBA data, ODF `Basic/` | Macro |
| `.js`, `.vbs`, `.wsf`, `.hta`, `.xhtml`, `.html`, `.svg` | Script |
| `embeddings/`, `activex/`, `msos/`, `altChunk`, `oleObject.bin` | Embedded object |
| External links, connections, query tables, external data | External link |
| `customUI/` | Interactive field |
| `calcChain.xml` | Calculated value |
| `customXml/` | Unsupported metadata |
| Passive XML, relationships, raster images, fonts, legacy media, docProps, ODF `mimetype`/`META-INF` | Passive (retained inert) |
| Anything else | Unknown → fail closed |

Relationship targets are classified from their scheme before any other rule:
`javascript:`, `vbscript:`, SVG/HTML `data:` are scripts; `http(s)`, `ftp`,
`mailto`, `tel` and protocol-relative targets are external; `file:` is local;
`data:image/…` raster payloads are inline; an unknown or application scheme
(`ms-word:`, `ms-excel:`, `ms-powerpoint:`) is unknown and fails closed. A
hyperlink or image whose target is a normal internal package path stays passive.

## Conversion receipt

Every boundary returns bounded counts, not payloads:

- `preserved` — passive or cached-inert items kept;
- `omitted` — removed items (macro, script, embedded object, remote image);
- `neutralized` — kept labels whose active part was removed (external link,
  interactive field, unknown metadata wrapper);
- `unsupported` — types or elements the policy could not classify;
- `refused` — items or conversions stopped by the policy.

At most 16 item names (128 characters each) are listed; the counters still
describe the full package. The preview renders the receipt only when something
was omitted, neutralized or unsupported, so an untouched document shows the
existing preview unchanged. The standalone HTML export writes the same counts
as an inert `gb-active-content` comment. A receipt never claims that a removed
feature survived, and a refused conversion returns an error instead of a
partial preview.

## Format notes

- **Docs** (`.docx`, `.doc`, `.odt`, `.rtf`): DOCX/DOC/ODT/RTF previews go
  through the local converter. Images are embedded as data URIs; remote or SVG
  data images are removed by the HTML boundary. Hyperlink labels are always
  previewed as text, never as a live external target.
- **Sheet** (`.xlsx`, `.xls`, `.xlsb`, `.ods`): values are shown as cached
  display strings. Formulas are not recalculated and no external workbook,
  query table or connection is opened.
- **Slides** (`.pptx`, `.ppt`): slide text, tables and speaker notes are read
  locally. Embedded media is rendered only as passive inline raster images;
  embedded objects and SVG data images are removed.
- **Project** (`.xml`, `.mpp`, `.csv`, `.json`): the project importer does not
  accept an Office package. Any macro, script, embedded object or external
  relationship encountered there is fail-closed rather than reinterpreted as a
  project feature.
- **Legacy binary packages** (`.doc`, `.xls`, `.ppt`) are outside the zip
  inventory. The upload gate remains the authority before they reach a
  converter; an unsupported legacy preview returns the normal conversion error
  rather than a guessed result.

## External resolution and offline behavior

There is no product switch that permits a converter to resolve an external
reference. Passive viewing, indexing, thumbnail generation, background export
and offline reopening all use the same rows above. A remote image is never
fetched to make a preview: it is removed and counted. Clicking a neutralized
link does nothing because the target attribute was dropped.

PDF export keeps its existing guarantees: external URLs are plain text and
strict mode refuses embedded objects it cannot flatten (#3196). DOCX/ODT
exports are generated from the editor model rather than from a foreign package.
HTML and Markdown exports run the same active-content sanitizer and carry the
receipt.

## Derived artifact classification

A preview, thumbnail, search excerpt, attachment, version or export is a
derived artifact (#3718). The source classification is the only authority:

- A source with no classification is refused; an unrecognised level is not
  downgraded to internal or public.
- Previews and hosted PDFs carry the authored label. A thumbnail keeps the
  label but cannot keep a required watermark, so it is shown as an explicit
  downgrade instead of claiming the control was applied.
- Export, print, download and reshare are independent permissions. An export
  needs both the caller's permission and a source policy that authorises it.
- The Drive preview refuses a missing, expired or unlabeled artifact with the
  localized explanation and approved alternative, and labels the originating
  thumbnail once the preview returns its classification.
- A Docs, Sheet or Slides export that publishes the classifier (Docs PDF and
  DOCX, the Sheet export job and every Slides format) carries the label in the
  downloaded package and in `x-gb-artifact-metadata`; the Office save notice
  shows the label, or the downgrade when the watermark was not applied. A
  refused export never falls back to saving the editor HTML.
- Docs ODT, HTML and Markdown exports, and the client-side Slides PDF print
  path, do not publish classifier headers yet; they are recorded as a gap
  rather than being shown as classified.

## Verification

Offline contract (no browser, server or network):

```bash
cargo test --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin ui-tests-batch-40
cargo test --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin ui-tests-batch-41
```

`scripts/botcheck/src/bin/ui_tests_batch_40/issue_3718.rs` models the shipped
client policy, checks every refusal and its alternative, reads synthetic
preview/export metadata, and pins the preview, thumbnail and export wiring plus
all ten locale catalogs.

`scripts/botcheck/src/bin/ui_tests_batch_41/issue_3722.rs` (with
`issue_3722_policy.rs`) checks the shipped classification rows against inert
synthetic part names and relationship targets, every feature/surface pair and
action, and the fail-closed paths and preview/export wiring. Rust unit
tests in `office_active_content/tests.rs` exercise the same boundaries,
including the bounded receipt and package relationship reading; they run with
`cargo test -p botsecurity-core` in CI.

## Gaps and ownership

- The sanitizer is intentionally conservative: unknown HTML tags are unwrapped
  and counted as unsupported, so a new editor element needs an allowlist row
  before it can render in a preview or export.
- The package inventory covers zip-based OOXML/ODF. Legacy binary formats rely
  on the upload gate and the format-specific converter, not on this inventory.
- Local converters and platform readers remain owned by their crates
  (`docx-rs`, `calamine`, `quick-xml`, `zip`); dependency pinning, license
  inventory and build verification stay with the existing `Cargo.lock`,
  `deny.toml` and `LICENSES-*` process. This policy governs their output, not
  their upgrade lifecycle.
- Receipt message keys are stable internal keys. Wiring them into the localized
  import-notice surface needs the related UI catalogue work before any new
  user-facing sentence is shown.

## See also

- [Security overview](./) — where the assurance controls sit in the chapter
- [Input Guardrails: SSRF, DLP, Injection, Files](./input-guardrails.md) — the
  upload gate and hostile-file scanning that run before a converter
- [Office Accessibility Conformance Baseline](./office-a11y-conformance.md) —
  the separate accessibility baseline for the three editors
- [Office Fidelity Contract](../07-user-interface/apps/office-fidelity.md) —
  the format contract these converters implement

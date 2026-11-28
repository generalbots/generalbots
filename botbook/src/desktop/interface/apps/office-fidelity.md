# Office Fidelity Contract — DOCX, PPTX, XLSX

<img src="../../../assets/guides/desktop-map.svg" alt="Where the office editors sit in the General Bots desktop">

> **Not a launcher app.** This is the format contract shared by Docs, Sheets and Slides.

<!-- botbook:not-an-app reason="cross-app format contract, not a launcher app" -->

## What it is

Office Fidelity Contract states the rules that keep an edit to a real DOCX, PPTX or XLSX from losing the parts the editor does not model.

## Open it

There is no tile. Open the editor you need — [Docs](./docs.md), [Sheets](./sheet.md) or [Slides](./slides.md) — from **Start**; the contract applies to all three.

## Do this

| # | Rule | What it means in practice |
|---|---|---|
| 1 | **Originals are durable** | Every import path stores the source package next to the model; fidelity is a property of the stored file, not a process cache. |
| 2 | **Save patches** | A save writes edits into the original package and only the affected OOXML parts change; an untouched part stays byte-identical. |
| 3 | **Export reuses the save path** | The `.docx` / `.pptx` / `.xlsx` export endpoints use the preserving path, so a download cannot lose what a save would keep. |
| 4 | **No silent fallback** | A missing or unpatchable package produces an explicit `regenerated` signal or an error; the suite never quietly ships a rebuilt file. |

1. Open a real Office file in one of the three editors.
2. Change a word, save, and confirm the file is patched rather than rewritten.
3. Export the result; the export follows the same preserving path as save.

## Limits

- An edit the model cannot express is reported with a message naming the limitation instead of being dropped.
- `.xls`, `.xlsb` and `.ods` workbooks are kept as source snapshots but never patched with xlsx parts; save writes a named sibling file and the response says which file was written.
- A malformed package returns an error and the original object is not overwritten.
- The fidelity lab proposed in issue #2457 does not exist yet; this page states the contract and points at the small regressions that pin it.

### Verified coverage gaps

The fidelity matrix is derived from the regressions that actually ship. The following capability is deliberately disclosed as absent rather than implied:

| Capability | Status |
|---|---|
| Cross-browser smoke matrix (Chrome, Firefox, Edge, Safari) for open/edit/save/export | Not implemented |

**That lab does not exist yet.** The contract above is pinned by the offline office-fidelity tests; no four-browser runner or browser-project config is shipped in this repository.

## Related

- [Docs](./docs.md)
- [Sheets](./sheet.md)
- [Sheet Parity Plan](./sheet-parity-plan.md)
- [Slides](./slides.md)
- [Drive](./drive.md)

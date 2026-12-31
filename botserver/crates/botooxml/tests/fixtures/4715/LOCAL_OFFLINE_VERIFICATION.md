# R08 local offline verification record

Date: 2026-12-30. Scope: offline lane, no production API, no cargo.
Host tools: LibreOffice `26.8.3.1 680(Build:1)`, `pdftoppm` 96 dpi PNG,
`pdftotext`, `LC_ALL=C.UTF-8`, `TZ=UTC`; project Gantt inert oracle additionally
used the shared loopback headless Chromium `156.0.8078.149`, Node `v22.24.0`,
repository `project-gantt-geometry-render.js`/`project-schedule.js`, and the
prebuilt pure-Rust `botooxml.wasm` `gb_gantt_render` export.

This record supplements `R08_ACCEPTANCE.md` with executed local render-oracle
evidence for the approved inert baselines. It does **not** claim native
Microsoft Office/Microsoft Project or server-product browser preview capture
approval.

## Positive renders

Each source package in `botsampledocs/cases/` was copied unchanged, rendered
with headless LibreOffice to PDF, and page 1 rasterized at 96 dpi. Each page-1
image was byte-identical to the approved `no-edit-page-1.png` baseline
(0 changed pixels, 0 pixels above antialias tolerance).

| App | Case | Approved baseline SHA-256 | Page size | Changed pixels |
| --- | --- | --- | --- | --- |
| Docs | `DOCX-AGREEMENT-01` | `5f06a14d54d36d433c6f335ff1a5afcdbc600730e5829bf3b631293dd3410872` | 816x1056 | 0 |
| Sheet | `XLSX-CLOSE-01` | `84e81f3355a25f33a4ccd450b08ac971dae508e5f5f790d1993111c499aa2c77` | 1123x794 | 0 |
| Slides | `PPTX-BOARD-01` | `ab09110e2a471bfe7b60755cc158084b30107dd5833902fd2e469149bb9241ad` | 960x720 | 0 |

Original source packages and approved baseline PNGs were read-only and their
SHA-256 values were unchanged after every run.

## Intentionally damaged renders

Each damaged package was a disposable copy with one XML mutation; the original
fixture and approved baseline were never written.

| App | Mutation | Semantic/text delta | Page-1 changed region | Baseline unchanged |
| --- | --- | --- | --- | --- |
| Docs | `word/document.xml`: `Service Agreement ` -> `Service Agreement (DAMAGED) ` | PDF text line changed to `Service Agreement (DAMAGED) 2026`; word boxes unchanged | 734 pixels (721 above tolerance=2), fraction 0.000852, bbox `[212,99,317,111]` (106x13), max delta 255 | yes |
| Slides | `ppt/slides/slide10.xml`: `Board Agenda` -> `Board Agenda DAMAGED` | `Calibri` -> `Calibri DAMAGED`; 7 words vs 6 | 1016 pixels (1003 above tolerance=2), fraction 0.001470, bbox `[222,43,340,60]` (119x18), max delta 255 | yes |
| Sheet | `xl/worksheets/sheet1.xml`: `B2` value `90` -> `990` | PivotA/PivotB pages 3-4 text changed (`90` -> `990`, `Total Resu` `2000` -> `2900`) | 0 pixels on page 1; mutation was on a later page not covered by the page-1 baseline PNG | yes |
| Sheet extra | `xl/worksheets/sheet1.xml`: A2 date `2023-12-01` -> `2023-12-01 DAMAGED` | Page-1 text changed | 415 pixels (411 above tolerance=2), fraction 0.000465, bbox `[442,101,508,111]` (67x11), max delta 255 | yes |

The first Sheet mutation is a useful negative control: a purely page-1 raster
comparison misses later-page damage, so semantic all-page/text comparison must
run first. The extra Sheet mutation confirms page-1 changed-region detection
works for Sheet as well.

## Project Gantt inert render oracle (separate from native Microsoft Project)

The project fixture `botsampledocs/project/PROJECT-XML-01.xml` was rendered in a
minimal fixture shell using the repository browser Gantt renderer
(`project-gantt-geometry-render.js`) after obtaining geometry from the real
`ProjectGanttScheduleCore` schedule arithmetic and `GBGR1` codec with the
prebuilt `botooxml.wasm` `gb_gantt_render` export. Environment: Chromium
`156.0.8078.149` headless, `1280x720`, scale `1.0`, `en-US`, `UTC`, pinned
Helvetica→NimbusSans and Arial→LiberationSans font hashes. This is an **inert
offline fixture render oracle**, not Microsoft Project native, not a server
product-preview capture, and not an approved native/browser capture.

| Variant | Source | Result |
| --- | --- | --- |
| Positive | `PROJECT-XML-01.xml` (SHA-256 `b24eb189…e6e1`) rendered to `botsampledocs/project/renders/PROJECT-XML-01/gantt-no-edit.png` (SHA-256 `6354ab6c…a07bb`) | 2 rows, 2 critical bars, 1 FS dependency arrow (Design days 20693-20694, Build days 20695-20696); positive self-compare 0 changed pixels |
| Intentionally damaged | In-memory disposable copy of the fixture: Build start/finish moved to 2026-09-01/2026-09-02 and Build→Design PredecessorLink removed (overlapping Design, dependency lost); rendered to `project_gantt_damaged.png` (SHA-256 `0536d1e3…11d73`) | Geometry delta `project:bar:2 dx=-80px` (start day 20695→20693); effect `dependencies=1→0`; changed region bbox `[517,118,644,236]`, 15598 changed pixels (15590 above tolerance 2), fraction `0.016925`, max delta 217 |

Pinned metadata is `project_gantt_render_oracle.json`; it keeps
`native_office_evidence=false`, `native_microsoft_project_evidence=false` and
`product_preview_evidence=false`. The original Project fixture, all approved
sources and approved LibreOffice PNGs were unchanged.

## Approved reference digest mutation

All seven `path=`/`sha256=` entries in `approved_inert_references.txt` match the
actual in-tree PNG files (six LibreOffice oracles plus the project Gantt fixture
oracle). Mutating pixel `(0,0)` in a disposable copy of
`botsampledocs/cases/renders/DOCX-RESUME-01/no-edit-page-1.png` changed its
SHA-256 from `0712ad21...8732dc` to `41190f74...69f296`; the digest no longer
matched the recorded value and the image comparison reported 1 changed pixel
(bbox `[0,0,0,0]`, 1x1, max delta 128). Metadata records
`app=project status=approved-inert-render-baseline` and
`native_browser=unverified-no-approved-capture`; the project oracle metadata
exposes the same explicit non-native flags.

## Served WASM check

One low-load GET of `https://pragmatismo.generalbots.org/suite/js/botooxml.wasm`
returned HTTP 200, `content-type: application/wasm`, 246774 bytes, SHA-256
`1391dc0003b9a060fd4fc3bef7fc79a7b18723c4d8d6c1155619343c58593d22`.
That matches the in-tree `botui/ui/suite/js/botooxml.wasm` byte-for-byte.
`node botserver/crates/botooxml/scripts/check_wasm_readiness.js` reports
`wasm-readiness: OK`. This is served-artifact identity only, not a raster
preview comparison.

## Source-only oracle coverage

These Rust tests exist and are inspected by the offline lane, but were not
re-executed with cargo here (CI evidence is tracked in issue #4715):

- Missing font -> `UnverifiedReason::MissingFont`;
  missing baseline -> `MissingBaseline`; missing tolerance, skipped test,
  missing image baseline and environment mismatches stay `Unverified`.
- Lost glyph, extra glyph, wrong UID, clipped control, label/kind/text/control
  and effect changes fail before image comparison.
- Geometry tolerance boundary is enforced; changed-region/antialias tolerances
  are explicit; compare is deterministic and never writes the baseline.
- Approved reference SHA-256 values are asserted against in-tree bytes while
  native/browser evidence remains explicitly unverified.

## Remaining gaps (still open)

- No real native Microsoft Office/Microsoft Project renderer capture exists
  in-tree; the project Gantt oracle is an inert browser fixture render only.
- No server-product browser preview capture/pixel baseline exists in-tree for
  the Rust preview rendering; the project oracle is not the server product
  route and has no reviewer-approved capture manifest.
- Executable Rust/CI rerun is outside this offline lane; see the linked CI run
  in issue #4715 for the last executed bundle.

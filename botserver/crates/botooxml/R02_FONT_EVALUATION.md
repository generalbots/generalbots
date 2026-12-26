# R02 — deterministic text shaping: font evaluation status

This note records the exact state of R02 (#4710). It does not claim shaping
results that were not measured.

## What exists in this tree

- `botooxml/src/text.rs` and `text_shape.rs` implement a deterministic,
  pure-Rust approximation with the pinned metrics version `gb-pinned-metrics-1`.
- `FontRegistry::pinned_defaults()` registers family names (Helvetica, Arial,
  Liberation Sans, DejaVu Sans, Noto Sans, Calibri, Times New Roman, Courier
  New) against a shared synthetic advance table (`FontFace::pinned`). No font
  binary is loaded and no OpenType table is read.
- Shaping covers:
  - grapheme-safe clusters for combining marks (including CJK kana voicing and
    ideographic tone marks U+302A..U+302F, U+3099..U+309A), variation
    selectors, skin tones, ZWJ emoji sequences, emoji tag sequences
    (U+E0020..U+E007F), regional-indicator pairs and CRLF;
  - script/direction classification (Latin, Arabic, Hebrew, CJK, Emoji,
    Common) and mixed-direction run ordering; Arabic/Hebrew clusters emit an
    `UnsupportedShaping` warning even when embedded in a Latin-based run, and
    embedded RTL clusters keep `is_rtl` for selection/caret geometry;
  - synthetic Latin ligature records (`ff`, `fi`, `fl`, `ffi`, `ffl`);
  - glyph-to-cluster, cursor-stop and selection-range maps;
  - cluster-boundary line-break opportunities for spaces, hyphens and CJK;
  - explicit `ShapingWarning` records for missing fonts, unknown glyphs
    (including unsupported scripts mapped to `Common`), approximated
    Arabic/Hebrew shaping and mixed-direction runs;
  - zero-width combining marks, variation selectors, skin tones and ZWJ stay
    zero-width under bold/italic metrics.
- Unit tests in `src/text_tests.rs` and `src/text_shape_closure_tests.rs`
  define cases for English ligatures, Arabic approximation, mixed RTL digits,
  combining accents, CJK and emoji clusters, missing-font/unknown-glyph and
  unsupported-script warnings, grapheme-safe line breaks and CRLF, pinned
  metrics, deterministic widths/selection/cursor snapshots (including RTL and
  mixed-script geometry), visual glyph-to-text map lookup, oversized-input and
  selection-range refusals, and bold/italic zero-width marks.

## Blocked decision: pinned-font and shaping-crate evaluation

The [issue prompt](https://github.com/generalbots/generalbots/issues/4710)
asks for an evaluation of `rustybuzz`, `ttf-parser`, `unicode-bidi`,
`unicode-linebreak` and a grapheme-segmentation crate on pinned redistributable
fonts. That evaluation is **blocked by the single-dependency pure-Rust WASM
contract** enforced by `scripts/check_wasm_readiness.js`:

- `botooxml/Cargo.toml` production dependencies must be exactly `flate2`
  (workspace-pinned `default-features = false`, `miniz_oxide` only), with
  default features empty and no target-specific dependency table.
- `Cargo.lock` must list exactly `["flate2"]` as `botooxml` dependencies, and
  the reachable graph is checked for forbidden native/bridge packages.
- Adding any shaping/font crate to `botooxml` requires an approved dependency
  contract revision plus a lockfile update; it cannot be done locally under
  R02 without violating the contract.

Candidate disposition in this checkout:

| Candidate | Manifest/lock state | Decision |
| --- | --- | --- |
| `rustybuzz` | absent from manifest and lock | blocked by dependency contract |
| `ttf-parser` | absent from manifest and lock | blocked by dependency contract |
| `unicode-bidi` | `0.3.18` in lock only transitively for other workspace crates | not importable directly; direct dep blocked |
| `unicode-linebreak` | absent from manifest and lock | blocked by dependency contract |
| grapheme crate (`unicode-segmentation`) | `1.13.3` in lock only transitively for other workspace crates | not importable directly; direct dep blocked |

Pinned font inventory: the repository does contain redistributable PDF.js
standard `LiberationSans-{Regular,Bold,Italic,BoldItalic}.ttf` files under
`botui/ui/suite/vendor/pdfjs/standard_fonts/`, plus unrelated UI WOFF2/TTF
assets (Inter/Fira/KaTeX/codicon). Those Liberation Sans TTFs are not owned by
or loaded by `botooxml`, and decoding OpenType metrics without `ttf-parser` or
`rustybuzz` would require a new dependency or an unapproved custom parser.
Therefore no font-table evaluation was run, and no real-font advance/parity
claim is made here.

Real font metrics, contextual Arabic joining/positioning, full UAX #9 bidi,
full UAX #14 line breaking and full UAX #29 grapheme rules remain
approximated or simplified and are disclosed through warnings where
implemented. Native-vs-WASM shaping parity and browser/OS font rendering are
not proven here.

## CI coverage

- `workspace-tests` (`.github/workflows/ci.yml`, matrix entry `botooxml`)
  runs `cargo test -p botooxml --lib`, which compiles the crate and runs every
  `text::tests::*` and `text::closure_tests::*` case above.
- `botooxml-wasm` runs wasm32 check/build/smoke plus
  `cargo test --locked -p botooxml --lib bridge`; that filter matches only
  bridge tests, so the text shaping tests are expected from `workspace-tests`
  or an authorized `cargo test --locked -p botooxml --lib` run.
- `workspace-test-matrix` validates that `botooxml` stays a full-library
  selection; `check_wasm_readiness.js` enforces the single-dependency pure-Rust
  manifest and the 450-line source limit.

## Honest status

R02 has a deterministic pure-Rust approximation with explicit warnings and
unit-test fixtures, and static checks (`check_wasm_readiness.js`,
`git diff --check`) can run without Rust. In this lane `cargo`/`rustc` were not
run, so the new and existing Rust tests are statically written but unexecuted
here; CI or an authorized runner must execute
`cargo test --locked -p botooxml --lib` before claiming passing test evidence.
The requested pinned-font/shaping-crate evaluation is blocked pending an
approved dependency-contract decision and a pinned-font fixture owned by
`botooxml`. The full R02 positive check (stable real-font advances, selection
ranges and cursor stops in the pinned environment across all named scripts)
therefore remains **blocked/unverified**, not complete.

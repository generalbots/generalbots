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
  - grapheme-safe clusters for combining marks, variation selectors, skin
    tones, ZWJ emoji sequences and regional-indicator pairs;
  - script/direction classification (Latin, Arabic, Hebrew, CJK, Emoji,
    Common) and mixed-direction run ordering; Arabic/Hebrew clusters emit an
    `UnsupportedShaping` warning even when embedded in a Latin-based run, and
    embedded RTL clusters keep `is_rtl` for selection/caret geometry;
  - synthetic Latin ligature records (`ff`, `fi`, `fl`, `ffi`, `ffl`);
  - glyph-to-cluster, cursor-stop and selection-range maps;
  - cluster-boundary line-break opportunities for spaces, hyphens and CJK;
  - explicit `ShapingWarning` records for missing fonts, unknown glyphs,
    approximated Arabic/Hebrew shaping and mixed-direction runs;
  - zero-width combining marks, variation selectors, skin tones and ZWJ stay
    zero-width under bold/italic metrics.
- Existing unit tests in `src/text_tests.rs` define cases for English
  ligatures, Arabic approximation, mixed RTL digits, combining accents, CJK
  and emoji clusters, missing-font/unknown-glyph warnings, grapheme-safe line
  breaks, pinned metrics, deterministic widths/selection/cursor snapshots,
  glyph-to-text map lookup, oversized-input and selection-range refusals, and
  bold/italic zero-width marks.

## CI coverage

- `workspace-tests` (`.github/workflows/ci.yml`, matrix entry `botooxml`)
  runs `cargo test -p botooxml --lib`, which compiles the crate and runs every
  `text::tests::*` case above.
- `botooxml-wasm` runs wasm32 check/build/smoke plus
  `cargo test --locked -p botooxml --lib bridge`; that filter matches only
  bridge tests, so `text::tests` evidence comes from `workspace-tests`.
- `workspace-test-matrix` validates that `botooxml` stays a full-library
  selection; `check_wasm_readiness.js` enforces the single-dependency pure-Rust
  manifest and the 450-line source limit.

## What is missing for the R02 positive check

- **No pinned redistributable font evaluation.** The repository does not pin
  a redistributable shaping font (for example a specific Noto/DejaVu/TTF
  fixture) under `botooxml`, and no evaluation was run against such a font.
  The only font binaries in the repository are unrelated UI vendor assets
  (KaTeX WOFF2 and VS Code codicon TTF); they are not registered in the
  shaping registry or used as R02 fixtures.
- **No candidate shaping-crate evaluation.** `botooxml/Cargo.toml` declares
  only `flate2` (pure-Rust `miniz_oxide`) as a direct dependency. The
  workspace lock contains `unicode-bidi` 0.3.18 and `unicode-segmentation`
  1.13.3 transitively for other workspace crates, and neither is used by this
  crate. `rustybuzz`, `ttf-parser` and `unicode-linebreak` are absent from the
  manifest and lock. Therefore the requested comparison of
  rustybuzz/ttf-parser/unicode-bidi/unicode-linebreak/unicode-segmentation on
  pinned fonts has not been performed.
- Real font metrics, contextual Arabic joining/positioning, full UAX #9 bidi,
  full UAX #14 line breaking and full UAX #29 grapheme rules remain
  approximated or simplified and are disclosed through warnings where
  implemented.
- Native-vs-WASM shaping parity and browser/OS font rendering are not proven
  here; those need an authorized build/runtime pass and pinned font assets.

## Honest status

R02 has a deterministic pure-Rust approximation with explicit warnings and
unit-test fixtures. It does not yet have a measured pinned-font evaluation,
so the full R02 positive check (stable real-font advances, selection ranges
and cursor stops in the pinned environment across all named scripts) remains
unverified.

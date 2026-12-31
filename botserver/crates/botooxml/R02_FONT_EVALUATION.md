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
    ideographic tone marks U+302A..U+302F, U+3099..U+309A), variation selectors,
    skin tones, keycap sequences (digit/#/* + variation selector + U+20E3, one
    atomic emoji glyph/cluster), ZWJ emoji sequences, emoji tag sequences
    (U+E0020..U+E007F), regional-indicator pairs, Hangul Jamo composition and
    CRLF;
  - script/direction classification (Latin, Arabic, Hebrew, CJK, Emoji,
    Common) and mixed-direction run ordering; Arabic/Hebrew clusters emit an
    `UnsupportedShaping` warning even when embedded in a Latin-based run, and
    embedded RTL clusters keep `is_rtl` for selection/caret geometry;
  - ASCII and Arabic-Indic/Extended Arabic-Indic decimal digits with numeric
    separators, signs and percent/currency joiners form contiguous LTR numeric
    runs inside RTL text; pure numbers stay LTR and mixed RTL numbers emit the
    explicit `DirectionalApproximation { mixed_rtl_numbers: true }` warning;
    bidi controls and unmirrored RTL brackets also emit the directional warning;
  - synthetic Latin ligature records (`ff`, `fi`, `fl`, `ffi`, `ffl`), atomic
    with respect to clusters, selection, cursor stops and wrapping;
  - glyph-to-cluster, cursor-stop and selection-range maps;
  - cluster-boundary line-break opportunities for spaces, hyphens and CJK
    characters with guards against line-start closing punctuation and line-end
    opening punctuation;
  - explicit `ShapingWarning` records for missing fonts, unknown glyphs
    (including unsupported scripts mapped to `Common`), approximated
    Arabic/Hebrew shaping, approximated CJK glyph/line-break behavior, atomic
    emoji/keycap metrics, approximated combining-mark attachment offsets and
    mixed-direction/numeric/bidi-control/bracket-mirroring approximations;
  - zero-width combining marks, variation selectors, skin tones and ZWJ stay
    zero-width under bold/italic metrics.
- Unit tests in `src/text_tests.rs`, `src/text_shape_closure_tests.rs`,
  `src/text_fixture_tests.rs` and `src/text_deterministic_tests.rs` plus
  `src/pagination_shaping_wrapping_tests.rs` define cases for English
  ligatures, Arabic approximation, mixed RTL digits/separators and Arabic-Indic
  digits, combining accents, keycap/emoji/ZWJ/Hangul atomic clusters, CJK
  punctuation-safe breaks, missing-font/unknown-glyph and unsupported-script
  warnings, grapheme-safe line breaks and CRLF, pinned metrics, deterministic
  widths/selection/cursor snapshots (including RTL and mixed-script geometry),
  visual glyph-to-text map lookup, oversized-input and selection-range
  refusals, bold/italic zero-width marks and the pinned font source-hash
  manifest.
- `src/pagination_layout.rs` now wraps paragraphs through `shape_text` and
  `line_break_opportunities` cluster-safe boundaries instead of
  `split_whitespace`/raw char sums. Explicit newlines (LF/CRLF), blank lines
  and multiple spaces are preserved, no grapheme cluster is split, line boxes
  stay deterministic, and shaping warnings become explicit
  `shaping-approximation`, `unknown-glyph` or `directional-approximation`
  pagination diagnostics (`src/pagination_tests.rs`).
- `src/bridge.rs` / `src/bridge_codec.rs` / `src/bridge_shape.rs` expose a
  bounded `op=shape` query (`font`, `size_milli`, `bold`, `italic`, optional
  `selection`) returning glyph-to-text map, cursor stops, selection geometry,
  break opportunities, warnings and metrics version. Legacy `op=edit/undo/
  rerender` envelopes and the normalized `outcome=rendered:<glyph_count>` wire
  string stay unchanged for JS compatibility; Rust `BridgeResponse.shaping`
  now carries the report for rerenders and shape queries instead of dropping
  warnings.
- `scripts/botcheck/src/bin/office-tools.rs` adds the bounded
  `office_shape_text` (alias `office_text_shape`) CLI with deterministic JSON
  output and exit codes 0/2/3. It includes the pure `botooxml` text module by
  path so the standalone `botcheck` workspace needs no new dependency or
  lockfile change.
- `tests/fixtures/4710/pinned_fonts.txt` records SHA-256/byte counts for the
  existing repository Liberation Sans TTF files as metadata only
  (`loaded_by_botooxml=false`); no font was copied or loaded.
- `tests/fixtures/4710/metrics_reference.json` and `provenance.txt` are the
  committed deterministic offline oracle generated from those pinned fonts by
  `tools/r02_font_metrics_oracle.py` (Python standard library only, minimal
  sfnt `head`/`hhea`/`hmtx`/`cmap`/`name`/`OS/2` parser; no `fontTools`). The
  JSON records `unitsPerEm`, ascent/descent/lineGap, cmap glyph ids, per-glyph
  advances and representative string totals for all four faces, plus
  `approximationOracleDelta` showing real mismatches against
  `gb-pinned-metrics-1` (for example real line height `1.149902` em vs `1.2`
  em approximated; regular digit `1` `0.556152` em real vs `0.278` em
  approximated). `text_fixture_tests.rs` verifies the committed hashes, oracle
  values and explicit mismatch record without forcing equality and without
  loading a font binary.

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
or loaded by `botooxml`. `tests/fixtures/4710/pinned_fonts.txt` pins their
source hashes and byte counts, and the offline Python generator
`tools/r02_font_metrics_oracle.py` parsed them at fixture-generation time to
produce `metrics_reference.json` plus `provenance.txt` (license file, hashes,
parser algorithm and zero parser dependencies). `botooxml` itself still does
not load or parse any font binary: its Rust tests only verify the committed
JSON/manifest hashes and assert the recorded approximation deltas. No
`ttf-parser`/`rustybuzz` or custom Rust OpenType parser was added, and no
native-vs-approximation parity is claimed.

Contextual Arabic joining/positioning, full UAX #9 bidi, full UAX #14 line
breaking and full UAX #29 grapheme rules remain approximated or simplified and
are disclosed through warnings where implemented. The committed oracle now
pins real Liberation Sans metrics and exposes how far the synthetic
`gb-pinned-metrics-1` table differs (ascent/descent are close, line gap/height
and many glyph advances are not), so native shaping work can later consume
those values without adding dependencies now. Native-vs-WASM shaping parity
and browser/OS font rendering are not proven here.

## CI coverage

- `workspace-tests` (`.github/workflows/ci.yml`, matrix entry `botooxml`)
  runs `cargo test -p botooxml --lib`, which compiles the crate and runs every
  `text::tests::*` and `text::closure_tests::*` case above.
- `botooxml-wasm` runs wasm32 check/build/smoke plus
  `cargo test --locked -p botooxml --lib bridge`; that filter matches bridge
  tests (including the new shape-query/rerender report cases), so the text
  shaping and pagination tests are expected from `workspace-tests` or an
  authorized `cargo test --locked -p botooxml --lib` run.
- The portable CLI tests are compiled by
  `cargo test --locked --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin office-tools -- tests_shape`
  on CI or an authorized runner.
- `workspace-test-matrix` validates that `botooxml` stays a full-library
  selection; `check_wasm_readiness.js` enforces the single-dependency pure-Rust
  manifest and the 450-line source limit.

## Honest status

R02 has a deterministic pure-Rust approximation with explicit warnings,
unit-test fixtures, and a committed real-font metrics oracle generated offline
with Python standard-library parsing. Static checks
(`python3 tools/r02_font_metrics_oracle.py --check`,
`python3 tools/r02_font_metrics_oracle.py --selftest`,
`node botserver/crates/botooxml/scripts/check_wasm_readiness.js`,
`git diff --check`) run without Rust. In this lane `cargo`/`rustc` were not
run, so the new and existing Rust tests are statically written but unexecuted
here; CI or an authorized runner must execute
`cargo test --locked -p botooxml --lib` before claiming passing test evidence.
The requested pinned-font/shaping-crate evaluation and native font shaping are
still blocked pending an approved dependency-contract decision and loading a
pinned font binary in `botooxml`; the committed JSON oracle records real
metrics for a future authorized consumer without loading fonts in the crate
now. The full R02 positive check (real-font shaping advances, selection ranges
and cursor stops in the pinned environment across all named scripts) therefore
remains **blocked/unverified**, not complete. The deterministic approximation,
pagination integration, bridge shape query and bounded CLI are documented in
`botbook/src/07-user-interface/apps/office-text-shaping.md`.

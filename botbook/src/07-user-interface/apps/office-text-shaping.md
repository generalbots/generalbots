# Office text shaping — deterministic approximation

Docs, Sheets and Slides share the pure-Rust `botooxml` text core for
deterministic glyph, cluster, cursor, selection and line-break geometry. This
page documents the approximation contract implemented today; it does not claim
real OpenType font shaping.

## Deterministic approximation contract

- `botooxml/src/text.rs` and `text_shape.rs` publish metrics version
  `gb-pinned-metrics-1` and a pinned synthetic advance table for Helvetica,
  Arial, Liberation Sans, DejaVu Sans, Noto Sans, Calibri, Times New Roman and
  Courier New through `FontRegistry::pinned_defaults()`.
- No font binary is loaded and no OpenType table is parsed. Unknown families
  resolve to the Helvetica pin and emit a `MissingFont { requested, used }`
  warning. Unknown code points emit `UnknownGlyph` with a positive fallback
  advance instead of clipping.
- Grapheme clusters stay intact for combining marks, variation selectors, skin
  tones, keycap sequences (`digit/#/* + variation selector + U+20E3`), ZWJ emoji
  sequences, emoji tags, regional-indicator flag pairs, Hangul Jamo/LV/LVT
  composition and CRLF. Line-break opportunities occur only at cluster
  boundaries after spaces, hyphens and between CJK characters, excluding
  forbidden line-start closing punctuation and line-end opening punctuation.
- Script/direction classification, simplified bidi run ordering, cursor stops,
  cluster-safe selection ranges and a visual glyph-to-cluster map are
  deterministic across native and `wasm32-unknown-unknown` builds. ASCII and
  Arabic-Indic/Extended Arabic-Indic digits plus numeric separators/signs form
  contiguous LTR numeric runs inside RTL text; pure numbers stay LTR.
- Synthetic Latin ligatures (`ff`, `fi`, `fl`, `ffi`, `ffl`) merge into one
  cluster/glyph while keeping logical byte ranges searchable.

## Pagination integration

`pagination_layout.rs` wraps paragraphs with `shape_text` and
`line_break_opportunities` instead of whitespace splitting or raw character
sums. Explicit LF/CRLF newlines, blank lines and multiple spaces are preserved;
wrapping cuts only at shape break opportunities or whole grapheme clusters, so
combining accents, ZWJ emoji and CJK text never split a grapheme. Line boxes
remain deterministic. Shaping warnings are surfaced as explicit pagination
diagnostics (`shaping-approximation`, `unknown-glyph`,
`directional-approximation`) and set preview quality to approximate; missing
fonts keep the existing `font-substitution` diagnostic and `font_substituted`
line flag.

## Warnings and missing fonts

Warnings are part of the shaping result, never silently dropped:

| Warning | Meaning |
| --- | --- |
| `missing-font` | Requested family was not registered; pinned Helvetica fallback used. |
| `unsupported-shaping` | Arabic/Hebrew joining and mark positioning, CJK glyph/line-break approximations, atomic emoji/keycap metrics or combining-mark attachment offsets are approximated. |
| `unknown-glyph` | Code point has no known glyph; replacement advance is positive. |
| `directional-approximation` | Mixed LTR/RTL runs, numeric runs in RTL text, bidi controls or RTL bracket mirroring use simplified bidi ordering. |

Approximations remain explicit in bridge reports, CLI JSON and pagination
diagnostics.

## UAX and OpenType deviations

| Area | Current approximation |
| --- | --- |
| OpenType | No `GSUB`/`GPOS`/`kern`/`cmap`/`hmtx` tables; pinned advance widths only. |
| Arabic/Hebrew | No contextual joining forms or mark positioning; RTL run ordering is simplified. |
| Bidi | Simplified run ordering with contiguous LTR numeric runs (ASCII/Arabic-Indic digits and separators/signs), not full UAX #9 (isolate/embedding controls unmodeled, RTL brackets not mirrored). |
| Line breaking | Cluster-safe spaces/hyphens/CJK breaks with CJK closing/opening punctuation guards, not full UAX #14. |
| Grapheme segmentation | Custom cluster rules covering combining/emoji/keycap/CJK marks, Hangul Jamo, CRLF, not full UAX #29. |
| Font substitution | Family aliases share one synthetic table; no per-family metrics. |
| Fonts | Repository Liberation Sans TTFs are fingerprinted and their metrics are committed as an offline JSON oracle; `botooxml` never loads font binaries. |

## CLI parity surface

The standalone `office-tools` binary exposes a bounded command:

```bash
cargo run --locked --quiet \
  --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools \
  --bin office-tools -- office_shape_text \
  --text "office" --font Helvetica --size 12 --selection 0:6
```

`office_text_shape` is an alias. Options: `--text` or `--text-hex` (mutually
exclusive), `--font`, `--size`, `--bold`, `--italic`, `--selection START:END`.
Successful stdout is one canonical JSON object with schema
`office-shape-text-v1`, `ok: true`, `metrics_version`, direction/script/font,
glyph and cluster counts, advances, glyph-to-cluster map, clusters, cursor
stops, selection geometry, break opportunities and warnings.

Exit codes are deterministic:

- `0` — shaped JSON or `--help` usage JSON.
- `2` — usage/argument refusal (`missing-or-conflicting-text`, `malformed-hex`,
  `invalid-utf8`, unrecognized flag, malformed selection/size argument).
- `3` — bounded shaping refusal (`too-large`, `invalid-size`,
  `invalid-selection`).

Input text is bounded to 65,536 bytes in the CLI (below the library's
`MAX_TEXT_BYTES`); observed output is deterministic and requires no network.

## Bridge schema

The bounded native/WASM bridge keeps `GBR1` compatibility:

- Existing `op=edit`, `op=undo` and `op=rerender` envelopes are unchanged.
- Rerender still serializes the legacy `outcome=rendered:<glyph_count>` string
  (8-field response) for existing JS hosts, while Rust `BridgeResponse.shaping`
  carries the full `ShapeReport` including warnings.
- A new `op=shape` operation carries `font=<hex family>`, `size_milli=<u32>`,
  `bold=0|1`, `italic=0|1` and optional `selection=START:END`. Its outcome is
  `outcome=shaped:<sections>` with sections
  `metrics_version`, `font`, `direction`, `script`, `glyph_count`,
  `cluster_count`, `advance_milli`, `glyphs` (glyph index + cluster byte span +
  x/advance milli-px), `cursor`, `selection`, `breaks` and `warnings`.
- Shape queries are bounded by `MAX_SHAPE_FONT_FAMILY_BYTES=128`,
  `MAX_SHAPE_ENTRIES=4096` per map/list and `MAX_SHAPE_REPORT_BYTES=262144`;
  oversized requests return a typed refusal (`too-large`) or `invalid-shaping`
  for invalid size/selection. `server_revalidate_response` verifies shape
  reports and rerender reports against the source text and revision.
- The pure bridge exposes protocol version `1`; existing parity fixture wire
  bytes are unchanged.

## Pinned fixture manifest and remaining blocker

`botserver/crates/botooxml/tests/fixtures/4710/pinned_fonts.txt` records
SHA-256 and byte counts for the repository's existing redistributable
`LiberationSans-{Regular,Bold,Italic,BoldItalic}.ttf` files under
`botui/ui/suite/vendor/pdfjs/standard_fonts/`. `text_fixture_tests.rs` verifies
those hashes; the manifest marks `loaded_by_botooxml=false` and no font binary
was copied.

`tests/fixtures/4710/metrics_reference.json` is the committed deterministic
offline oracle generated from those exact pinned fonts by
`tools/r02_font_metrics_oracle.py` (Python standard library minimal
`head`/`hhea`/`hmtx`/`cmap`/`name`/`OS/2` parser; no `fontTools`, no new Rust
dependency). `provenance.txt` pins the generator, license file/hash and source
font hashes. The JSON records for all four faces:

- `unitsPerEm=2048`, `head` bbox, `hhea` ascender/descender/lineGap (em
  `0.905273`/`0.211914`/`0.032715`, line height `1.149902`) and `OS/2`;
- `cmap` glyph ids and `hmtx` advances for representative Latin upper/lower,
  digits, spaces and punctuation;
- total advance widths and glyph sequences for representative test strings
  (`"General Bots"`, the pangram, alphabet/digit/punctuation runs,
  `"office efficient workflow"`, `"R02 #4710 pinned metrics"`);
- `approximationOracleDelta`: the current `gb-pinned-metrics-1` approximation
  next to the real oracle value and signed delta. Fixture tests assert these
  recorded mismatches rather than forcing equality (for example real line
  height `1.149902` em vs `1.2` em approximated; regular `1` is `0.556152` em
  real vs `0.278` em approximated).

Real-font shaping evaluation (`rustybuzz`, `ttf-parser`, `unicode-bidi`,
`unicode-linebreak`, a grapheme crate, or loading the Liberation Sans binaries)
remains **blocked** by the single-dependency pure-Rust WASM contract in
`botserver/crates/botooxml/scripts/check_wasm_readiness.js`: production
dependencies must remain exactly the workspace `flate2` pin with only
`miniz_oxide`. See `botserver/crates/botooxml/R02_FONT_EVALUATION.md` for the
candidate table and CI evidence expectations.

### How native shaping can consume the oracle later (no deps now)

The committed JSON is a stable test oracle and test-vector source, not a
runtime dependency:

1. A future approved native shaping implementation (for example `rustybuzz`
   plus `ttf-parser` behind a dependency-contract revision or native-only
   feature) can assert its shaped advances, glyph ids, caret/selection stops
   and line metrics against `metrics_reference.json` for the same pinned
   strings and font hashes without re-deriving fixtures.
2. Alternatively, a future `gb-pinned-metrics-2` can embed a compact static
   advance/cmap table generated from this JSON (a build-time table, not a
   font parser) to replace the synthetic `FontFace::advance_em` buckets while
   keeping production dependencies unchanged.
3. `botooxml` keeps reading only the JSON via `include_str!` in tests today;
   no font binary is decoded at runtime or build time and no lockfile/manifest
   change is made now.

## Verification commands

```bash
python3 tools/r02_font_metrics_oracle.py --check
python3 tools/r02_font_metrics_oracle.py --selftest
node botserver/crates/botooxml/scripts/check_wasm_readiness.js
cargo test --locked -p botooxml --lib
cargo test --locked --manifest-path scripts/botcheck/Cargo.toml \
  --no-default-features --features tools --bin office-tools -- tests_shape
git diff --check
```

CI is the compile/test authority; the WASM job runs
`cargo test --locked -p botooxml --lib bridge` and the readiness static check.

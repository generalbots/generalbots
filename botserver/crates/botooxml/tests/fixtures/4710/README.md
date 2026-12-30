# R02 (#4710) deterministic text-shaping fixture manifest

`pinned_fonts.txt` records the repository's existing redistributable
Liberation Sans standard fonts (`botui/ui/suite/vendor/pdfjs/standard_fonts/`)
by path, byte count and SHA-256, together with the pinned metrics version
`gb-pinned-metrics-1`. It is a source-hash manifest only: `botooxml` does not
load, decode or parse these fonts and no font binary was copied into this
directory.

`metrics_reference.json` is the deterministic, committed **offline oracle**
generated from those exact pinned TTF bytes by
`tools/r02_font_metrics_oracle.py` using only the Python standard library (a
minimal sfnt `head`/`hhea`/`hmtx`/`cmap`/`name`/`OS/2` struct parser; no
`fontTools`, no new Rust dependency). It records, for all four faces:

- `unitsPerEm`, `head` bbox, `hhea` ascent/descent/lineGap/advanceWidthMax,
  `OS/2` metrics and `name` family/subfamily/version/copyright;
- per-character glyph ids (`cmap`) and advance widths in font units and em for
  representative Latin upper/lower, digits, spaces and punctuation;
- total advance widths and glyph sequences for representative strings
  (`"General Bots"`, pangram, alphabets, digits, punctuation,
  `"office efficient workflow"`, `"R02 #4710 pinned metrics"`);
- `approximationOracleDelta`: the current `FontFace::advance_em` approximation
  side by side with the real oracle advance and the signed delta, so fixture
  tests expose mismatches honestly instead of forcing parity.

`provenance.txt` records the generator, parser algorithm/no dependencies, font
paths/hashes/bytes, license file/hash (`LICENSE_LIBERATION`, GNU GPL v2 with
Liberation font embedding exception) and
`real_font_shaping=blocked-single-dependency-wasm-contract`.

`botooxml` fixture tests in `src/text_fixture_tests.rs` read the JSON with
`include_str!` and verify the font/ license hashes, oracle metrics, glyph cmap
samples, representative strings and explicit approximation deltas without ever
loading a font binary. Keep JSON/provenance in sync after changing fonts:

```bash
python3 tools/r02_font_metrics_oracle.py --write
python3 tools/r02_font_metrics_oracle.py --check
python3 tools/r02_font_metrics_oracle.py --selftest
```

Real OpenType shaping/metrics evaluation remains blocked by the
single-dependency pure-Rust WASM contract (production dependencies must stay
exactly `flate2` with `miniz_oxide`). See `R02_FONT_EVALUATION.md` and
`botbook/src/07-user-interface/apps/office-text-shaping.md`.

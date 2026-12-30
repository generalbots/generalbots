# R02 (#4710) deterministic text-shaping fixture manifest

`pinned_fonts.txt` records the repository's existing redistributable
Liberation Sans standard fonts (`botui/ui/suite/vendor/pdfjs/standard_fonts/`)
by path, byte count and SHA-256, together with the pinned metrics version
`gb-pinned-metrics-1`. It is a source-hash manifest only: `botooxml` does not
load, decode or parse these fonts and no font binary was copied into this
directory.

Real OpenType shaping/metrics evaluation remains blocked by the
single-dependency pure-Rust WASM contract (production dependencies must stay
exactly `flate2` with `miniz_oxide`). See `R02_FONT_EVALUATION.md` and
`botbook/src/07-user-interface/apps/office-text-shaping.md`.

# R08 preview-comparison inert fixtures

These files are synthetic, hand-authored test data for the pure-Rust
semantic-first comparison oracle (`botooxml::compare`), not screenshots or
captures from a native renderer or browser.

- `pinned_environment.txt` pins fonts, locale, time zone, scale, viewport,
  renderer version and explicit comparison tolerances for the fixture case.
- `inert_reference_4x4.rgba` is 4x4 raw RGBA (64 bytes) used only as inert
  reference image data. It is approved fixture data, not external evidence.
- `approved_inert_references.txt` records prior in-tree approved external
  reference metadata from `botsampledocs/manifest.json` (pinned LibreOffice
  render SHA-256 values, scope and pending status), and
  `compare::tests::approved_inert_reference_files_match_recorded_sha256_and_native_stays_unverified`
  checks each recorded SHA-256 against the actual in-tree image. It is inert
  metadata, not a decoded or compared capture, and project/native/browser
  raster evidence is explicitly unverified.
- `R08_ACCEPTANCE.md` maps each acceptance criterion to concrete code, tests,
  fixtures and CI jobs without claiming unrun evidence.
- `LOCAL_OFFLINE_VERIFICATION.md` records the offline LibreOffice 26.8.3.1
  positive/damaged changed-region checks, digest mutation detection and served
  WASM identity check, while keeping native/browser raster baselines explicitly
  unverified.

Real native-vs-browser raster evidence still requires an approved external
reference image and an authorized renderer run; until then that image evidence
is explicitly unverified rather than fabricated from these fixtures. No
rasterizer dependency is added and no golden/baseline file is rewritten.

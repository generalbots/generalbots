# R08 preview-comparison inert fixtures

These files are synthetic/hand-authored test data and inert render-oracle
metadata for the pure-Rust semantic-first comparison oracle
(`botooxml::compare`), not screenshots or captures from a native Microsoft
renderer or from the server product-preview route.

- `pinned_environment.txt` pins fonts, locale, time zone, scale, viewport,
  renderer version and explicit comparison tolerances for the fixture case.
- `inert_reference_4x4.rgba` is 4x4 raw RGBA (64 bytes) used only as inert
  reference image data. It is approved fixture data, not external evidence.
- `approved_inert_references.txt` records prior in-tree approved external
  reference metadata from `botsampledocs/manifest.json` (six pinned LibreOffice
  render SHA-256 values) plus the project Gantt inert fixture oracle
  (`botsampledocs/project/renders/PROJECT-XML-01/gantt-no-edit.png`, painted by
  repository `project-gantt-geometry-render.js` from botooxml.wasm
  `gb_gantt_render` in headless Chromium). These are offline render-oracle
  baselines, not native Microsoft Office/Microsoft Project renders and not
  browser product-preview captures. `compare::tests::approved_inert_reference_files_match_recorded_sha256_and_native_stays_unverified`
  checks each recorded SHA-256 against the actual in-tree image. It is inert
  metadata, not a decoded or compared native capture, and native/browser
  preview approval is explicitly unverified.
- `project_gantt_render_oracle.json` pins the project fixture render oracle:
  source fixture digest, renderer/build/fonts/viewport/tolerance, geometry
  engine identity, positive reference digest, and the intentionally damaged
  comparison (disposable in-memory XML copy overlapping Build with Design and
  removing the dependency link) with geometry deltas, effects and changed
  region. `project_gantt_damaged.png` is that damaged candidate PNG.
- `R08_ACCEPTANCE.md` maps each acceptance criterion to concrete code, tests,
  fixtures and CI jobs without claiming unrun evidence.
- `LOCAL_OFFLINE_VERIFICATION.md` records the offline LibreOffice 26.8.3.1
  positive/damaged changed-region checks, the project Gantt browser oracle
  positive/damaged check, digest mutation detection and served WASM identity
  check, while keeping native/browser capture approval explicitly unverified.
- `NATIVE_BROWSER_CAPTURE_CONTRACT.md` documents the exact metadata required
  before any future native/browser baseline may be approved (app, renderer/build,
  font hashes, locale, TZ, scale, viewport, tolerances, changed regions and PNG
  digests). The deterministic offline validator
  `botserver/crates/botooxml/scripts/validate_r08_baseline_manifest.py` verifies
  the seven reference hashes and project oracle metadata, requires
  `approved-inert-render-baseline` / `unverified-no-approved-capture`, and
  rejects mutated/missing digests or false `native_browser=verified` claims
  without a complete approved capture manifest. Its regression is
  `scripts/tests/issue_4715_r08_baseline_contract_offline.py`.

Real native-vs-browser raster evidence still requires real native Microsoft
Office/Microsoft Project captures, real server product-preview browser captures
and reviewer approval; until then that native/browser image evidence is
explicitly unverified rather than fabricated from these fixtures. No rasterizer
dependency is added and no golden/baseline file is rewritten.

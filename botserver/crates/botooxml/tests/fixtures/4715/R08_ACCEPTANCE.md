# R08 acceptance map — native/browser preview comparison

Status: source and inert fixtures are present. Local offline LibreOffice
positive/damaged checks for Docs/Sheet/Slides and a project browser-Gantt
fixture-oracle positive/damaged render check were recorded on 2026-12-30 in
`LOCAL_OFFLINE_VERIFICATION.md`; executable Rust runs and real native Microsoft
Office/Microsoft Project + server-product browser captures are still **not
verified in this offline closure**. Run the CI/suggested commands on an
authorized runner before claiming native or browser preview PASS.

## Criteria → concrete evidence

| Criterion | Code / fixture | Test / proof | Executed by |
| --- | --- | --- | --- |
| Pin fonts, locale, time zone, scale, viewport, renderer version | `botooxml/src/compare.rs` (`RenderEnvironment::validate`), `tests/fixtures/4715/pinned_environment.txt`, `botooxml/src/compare_office.rs` (`OfficePreviewMetadata::rust_office`) | `compare::tests::geometry_tolerance_boundary_and_pinned_environment_checks_are_explicit`, `compare::fixture_tests::pinned_fixture_environment_and_tolerance_are_explicit_and_valid`, `compare::fixture_tests::fixture_unverified_states_never_become_passed_and_baseline_is_not_updated` | `workspace-tests` matrix (`botooxml`) |
| Compare semantic layout first, images second | `botooxml/src/compare_eval.rs` (semantic failures return before image compare) | `compare::tests::lost_glyph_wrong_uid_and_clipped_control_fail_even_with_identical_pixels`, `compare::fixture_tests::each_app_has_a_positive_and_damaged_fixture_comparison_with_changed_regions`, per-app damaged tests | `workspace-tests` matrix |
| No rasterizer/codec dependency added before audit | `botserver/crates/botooxml/Cargo.toml` (only pure-Rust `flate2`/`miniz_oxide`), `tests/fixtures/4715/README.md` | `botserver/crates/botooxml/scripts/check_wasm_readiness.js`; `botooxml-wasm` CI job compiles/checks lib only | `botooxml-wasm` CI job |
| Keep PDF generation in a separate export path | `botdocs/src/pdf/portable.rs` (`render_pdf_display_list`), `botdocs/src/pdf/portable_compare.rs` (read-only projection) | `pdf::portable::tests::render_pdf_display_list_preserves_current_pdf_bytes_and_geometry` | `workspace-tests` matrix (`botdocs`) |
| Store explicit fixture tolerances | `tests/fixtures/4715/pinned_environment.txt` (`geometry_delta_css_px=0.5`, `allowed_antialias_delta=2`, `max_changed_region_fraction=0.01`), `compare.rs` (`RenderTolerance::validate`) | `compare::fixture_tests::pinned_fixture_environment_and_tolerance_are_explicit_and_valid`, `compare::fixture_tests::fixture_antialias_and_changed_region_tolerances_are_enforced_with_region_evidence` | `workspace-tests` matrix (`botooxml`) |
| Each app has positive + intentionally damaged comparison with geometry deltas, effects and changed regions | Fixtures `inert_reference_4x4.rgba` + `pinned_environment.txt`; adapters `botdocs/src/pdf/portable_compare.rs`, `botsheet/src/viewport_compare.rs`, `botslides/src/slide_scene_compare.rs`, `botproject/src/gantt_compare.rs` | `compare::fixture_tests::each_app_has_a_positive_and_damaged_fixture_comparison_with_changed_regions`; per-app tests below | `workspace-tests` matrix |
| Previously approved external reference may be inert data | `tests/fixtures/4715/approved_inert_references.txt` records six pinned `botsampledocs/manifest.json` LibreOffice baselines (Docs/Sheet/Slides) plus the project Gantt fixture oracle (`botsampledocs/project/renders/PROJECT-XML-01/gantt-no-edit.png`, `project_gantt_render_oracle.json`, `project_gantt_damaged.png`) | Parsed/asserted in `compare::fixture_tests::pinned_fixture_environment_and_tolerance_are_explicit_and_valid`; `compare::tests::approved_inert_reference_files_match_recorded_sha256_and_native_stays_unverified` verifies each recorded SHA-256 against the actual in-tree image; **not** native Microsoft Office/Microsoft Project and **not** decoded | `workspace-tests` matrix (`botooxml`) |
| Missing font, baseline, or skipped test is unverified | `botooxml/src/compare.rs` / `compare_eval.rs` (`UnverifiedReason`) | `compare::tests::missing_font_baseline_tolerance_and_skipped_test_are_unverified`, `compare::fixture_tests::fixture_unverified_states_never_become_passed_and_baseline_is_not_updated`, `compare_office::tests::office_preview_comparison_handles_semantics_images_and_unverified_states` | `workspace-tests` matrix |
| Lost glyph, wrong UID, clipped control fail even with matching/valid pixels | `compare_eval.rs` failure classification + candidate-wide clipped pass | `compare::tests::lost_glyph_wrong_uid_and_clipped_control_fail_even_with_identical_pixels`; `compare::fixture_tests::wrong_app_case_kind_label_control_and_duplicate_glyph_loss_fail`; Docs glyph/UID test; per-app clipped-hit/row tests | `workspace-tests` matrix |
| No automatic golden update | `compare_previews` takes `Option<&ApprovedBaseline>`; no writer/persist path | `compare::tests::compare_is_deterministic_and_never_updates_the_golden_baseline`, `compare::fixture_tests::fixture_unverified_states_never_become_passed_and_baseline_is_not_updated`, baseline snapshot assertions in per-app tests | `workspace-tests` matrix |
| Reopen/preserve unrelated bytes | Comparison is read-only over projected models; no package/source rewrite | `pdf::portable::tests::render_pdf_display_list_preserves_current_pdf_bytes_and_geometry`; fixture immutability in `botsampledocs/manifest.json` | `workspace-tests` matrix (`botdocs`) |
| Native/browser preview evidence stays unverified | Inert render-oracle baselines are recorded only as metadata; no real native Microsoft Office/Microsoft Project or server-product browser capture exists in tree | `approved_inert_references.txt` (`app=project status=approved-inert-render-baseline`, `native_browser=unverified`, project oracle metadata flags false); `validate_r08_baseline_manifest.py` + `scripts/tests/issue_4715_r08_baseline_contract_offline.py` verify the 7 digests + project oracle metadata/damaged region and reject false `native_browser=verified` without approved capture metadata | Offline Python validator/test; real native/product browser capture remains **unverified** |

## Native/browser capture metadata contract

`NATIVE_BROWSER_CAPTURE_CONTRACT.md` defines the exact required metadata for
future native/browser baselines: app/case/kind, renderer and build string,
font family/file/SHA-256 entries, locale, timezone, scale, viewport, explicit
tolerances, changed-region records and PNG reference/candidate paths plus
SHA-256 digests. The contract requires approved coverage for all four apps
(`docs`, `sheet`, `slides`, `project`) in both `native` and `browser` kinds
before `native_browser=verified` is accepted. No such native/product capture
manifest exists in this tree; the inert project Gantt fixture oracle is recorded
as `approved-inert-render-baseline` and `native_browser=unverified-no-approved-capture`,
so the contract remains documentation of the approval gate, not claimed native
render evidence.

## Per-app coverage

| App | Positive/damaged semantic proof | Inert image positive/damaged changed region | Clipped control | Glyph/UID failure proof |
| --- | --- | --- | --- | --- |
| Docs | `pdf::portable_compare::tests::actual_pdf_pages_feed_the_compare_oracle_deterministically`, `damaged_pdf_layout_reports_geometry_and_effect_deltas` | `pdf::portable_compare::tests::docs_pdf_preview_positive_image_and_damaged_changed_region` | `compare_office::tests::docs_hit_target_outside_page_or_clip_is_a_clipped_control_failure` | `pdf::portable_compare::tests::docs_pdf_lost_glyph_and_wrong_uid_fail_before_damaged_image_and_baseline_stays_unchanged`; core oracle tests |
| Sheet | `viewport_compare::tests::sheet_viewport_preview_is_deterministic_and_passes_against_its_baseline`, `damaged_sheet_viewport_reports_geometry_effect_and_text_deltas` | `viewport_compare::tests::sheet_viewport_positive_inert_image_and_clipped_hit_control_failure` | same test (`sheet:hit-target`) | same test (wrong UID) + core oracle tests |
| Slides | `slide_scene_compare::tests::slide_scene_preview_is_deterministic_and_passes_against_its_baseline`, `damaged_slide_scene_reports_geometry_effect_and_diagnostic_deltas` | `slide_scene_compare::tests::slide_scene_positive_inert_image_and_clipped_hit_control_failure` | same test (`slides:0:hit:10`) | same test (wrong UID) + core oracle tests |
| Project | `gantt_compare::tests::gantt_geometry_preview_is_deterministic_and_passes_against_its_baseline`, `damaged_gantt_geometry_reports_geometry_effect_and_text_deltas` | `gantt_compare::tests::gantt_geometry_positive_inert_image_and_clipped_row_control_failure`; project browser-Gantt fixture oracle positive/damaged PNG diff (`project_gantt_render_oracle.json`: bar delta -80px, dependency effect removed, changed region `[517,118,644,236]`, 15598 px) | same test (`project:row-hit:7`) | same test (wrong UID) + core oracle tests |

## CI jobs and commands

- `.github/workflows/ci.yml` `workspace-tests` matrix runs `cargo test -p <crate> --lib` for `botdocs`, `botooxml`, `botsheet`, `botslides`, and `botproject`; all R08 module tests above are inside those lib targets.
- `.github/workflows/ci.yml` `workspace-test-matrix` runs `quality-tools unit_coverage_report --check`; `botbook/src/12-ecosystem-reference/unit-coverage.md` must match static `#[test]` counts.
- `.github/workflows/ci.yml` `office-fidelity` runs `bottest --test office_fidelity` and the `office-fidelity` certifier self-test (broader Office contract; not native/browser preview comparison).
- Offline approval-contract checks (no cargo/browser/network):
  `python3 botserver/crates/botooxml/scripts/validate_r08_baseline_manifest.py`
  and `python3 scripts/tests/issue_4715_r08_baseline_contract_offline.py`.
- Suggested authorized commands from the issue:
  `cargo test --locked -p botooxml --lib`,
  `cargo test --locked -p botdocs --lib pdf::portable_compare`,
  `cargo test --locked -p botsheet --lib viewport_compare`,
  `cargo test --locked -p botslides --lib slide_scene_compare`,
  `cargo test --locked -p botproject --lib gantt_compare`,
  and the issue's `office_fidelity` / `office-fidelity --self-test` commands.

## Unverified / not run here

- Local LibreOffice 26.8.3.1 positive and intentionally damaged runs for Docs,
  Sheet and Slides are recorded in `LOCAL_OFFLINE_VERIFICATION.md`; they match
  the approved inert baselines and report explicit changed regions.
- The project browser-Gantt inert fixture oracle
  (`botsampledocs/project/renders/PROJECT-XML-01/gantt-no-edit.png`) was painted
  by repository `project-gantt-geometry-render.js` from the prebuilt
  `botooxml.wasm` `gb_gantt_render` export and compared to an intentionally
  damaged in-memory fixture mutation (Build overlapped with Design and lost its
  dependency): 15598 changed pixels, region `[517,118,644,236]`. It is **not**
  native Microsoft Project and **not** a server-product browser capture.
- No `cargo`, `rustc`, or real native Microsoft Office/Microsoft Project
  renderer was executed in this closure; Rust test results rely on the CI run
  linked from issue #4715.
- Real native-vs-product-browser raster capture and reviewer-approved pixel
  baselines remain unverified; no native capture was fabricated. The project
  inert render oracle closes the fixture-baseline gap only, without changing
  `native_browser=unverified-no-approved-capture`.

//! Regression coverage for #4252. A one-unit financial correction must
//! recalculate dependent totals and reconcile chart values on save. Reads the
//! shipped sources without spawning node, python or a server.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn repo_file(relative: &str) -> String {
    let root = repo_root();
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

#[test]
fn sheet_edit_refreshes_chart_model_after_recalculation() {
    let cascade = repo_file("botserver/crates/botsheet/src/handlers/cascade.rs");
    assert_contains(
        &cascade,
        "botsheet_core::chart_data::refresh_chart_data(worksheets)",
        "edit cascade refreshes model charts",
    );
    assert_contains(
        &cascade,
        "refresh_charts(worksheets);\n            outcome",
        "chart refresh runs after the workbook cascade",
    );
    assert!(
        cascade.matches("refresh_charts(worksheets);").count() >= 2,
        "both single-sheet and workbook cascades must refresh chart series"
    );
    assert!(
        cascade.contains("a chart may also\n/// point directly at the edited literal cell"),
        "chart refresh must not depend on formula cells being evaluated"
    );
}

#[test]
fn chart_cache_updates_stale_points_and_inserts_missing_cache() {
    let cache = repo_file("botserver/crates/botsheet/src/storage/xlsx_chart_cache.rs");
    assert_contains(&cache, "let mut formula_end: Option<usize> = None;", "formula span");
    assert_contains(
        &cache,
        "else if let Some(insert) = formula_end {",
        "insert cache after <f>",
    );
    assert_contains(
        &cache,
        "if areas_have_value(&kind, &areas, sheet) {",
        "only materialize a cache when points exist",
    );
    assert_contains(
        &cache,
        "points.push((count, format_number(number)));",
        "numeric points retain their range index",
    );
    assert_contains(&cache, "count += 1;", "ptCount tracks the full range");
    assert_contains(
        &cache,
        r#"<{} idx="{}"><{}>{}</{}></{}>"#,
        "points keep explicit idx",
    );
    let lines = cache.lines().count();
    assert!(lines <= 450, "xlsx_chart_cache.rs has {lines} lines (>450)");
}

#[test]
fn dependent_formula_caches_are_refreshed_or_invalidated() {
    let cache = repo_file("botserver/crates/botsheet/src/storage/xlsx_cell_cache.rs");
    assert_contains(
        &cache,
        "pub(crate) fn refresh_formula_cache(source_raw: &str, cache: Option<&FormulaCache>) -> String",
        "formula cache refresh entry",
    );
    assert_contains(
        &cache,
        "Some(cache) => {\n            let qname = v_span",
        "known result replaces <v>",
    );
    assert_contains(
        &cache,
        "None => {\n            if let Some((start, end, _)) = v_span {\n                edits.push((start, end, String::new()));",
        "unknown result removes a stale <v>",
    );
    assert_contains(
        &cache,
        "edits.push((attr.value_start, attr.value_end, expected.to_string()));",
        "cell type follows the new result",
    );
    let patch = repo_file("botserver/crates/botsheet/src/storage/xlsx_cell_patch.rs");
    assert_contains(
        &patch,
        "let replacement = refresh_formula_cache(source_raw, cache.as_ref());",
        "preserve path refreshes dependent formula cache",
    );
    assert_contains(
        &patch,
        "if formula_cache_matches(source_raw, cache.as_ref()) {",
        "matching formula cache stays byte-identical",
    );
}

#[test]
fn passthrough_reconciles_charts_after_all_worksheets_are_patched() {
    let passthrough = repo_file("botserver/crates/botsheet/src/storage/xlsx_passthrough.rs");
    assert_contains(
        &passthrough,
        "changed_cells.insert((worksheet.name.clone(), row, col));",
        "changed coordinates carry their sheet name",
    );
    assert_contains(
        &passthrough,
        "if semantic_edit && !changed_cells.is_empty() {",
        "cache reconciliation runs after changed cells are collected",
    );
    assert_contains(
        &passthrough,
        "super::xlsx_chart_cache::reconcile_chart_caches(&mut entries, sheet, &changed_cells)?;",
        "chart reconciliation runs after the worksheet loop",
    );
    let cell_patch = repo_file("botserver/crates/botsheet/src/storage/xlsx_cell_patch.rs");
    assert_contains(
        &cell_patch,
        "changed_cells.push((row, col));",
        "cell patcher reports changed cells",
    );
}

#[test]
fn nested_cross_sheet_iferror_and_text_evaluate_through_the_workbook() {
    let eval = repo_file("botserver/crates/botsheet-core/src/engine/eval.rs");
    assert_contains(
        &eval,
        "if name.eq_ignore_ascii_case(\"IFERROR\") && args.len() == 2 {",
        "typed IFERROR branch",
    );
    assert_contains(
        &eval,
        "CellValue::Error(_) => eval_expr_in(&args[1], worksheets, current),",
        "IFERROR evaluates the fallback only on an error",
    );
    assert_contains(
        &eval,
        "if name.eq_ignore_ascii_case(\"TEXT\") && args.len() == 2 {",
        "typed TEXT branch",
    );
    assert_contains(
        &eval,
        "super::formats::apply_format(&value, &code)",
        "TEXT formats the evaluated nested value",
    );
}

#[test]
fn financial_control_runtime_regressions_cover_correction_reopen_and_derivatives() {
    let calc = repo_file(
        "botserver/crates/botsheet/src/storage/xlsx_office_fidelity_4252_calc_tests.rs",
    );
    for needle in [
        "first_product_render_matches_the_pinned_native_control",
        "one_unit_correction_reconciles_dependents_other_months_and_charts",
        "34145.0 / 37220.0",
        "7803.0 / 193312.0",
        "expected_changed",
        "DRE Comparativo",
        "Pivot Categoria",
    ] {
        assert_contains(&calc, needle, "runtime calculation regression");
    }
    let save = repo_file(
        "botserver/crates/botsheet/src/storage/xlsx_office_fidelity_4252_save_tests.rs",
    );
    for needle in [
        "save_reconciles_stale_caches_preserves_parts_and_survives_reopen_and_revert",
        "stale_control_package",
        "apply_k2_correction(&mut reopened, 34144.0)",
        "width=\"13.5\"",
        "conditionalFormatting",
        "formula_bodies",
    ] {
        assert_contains(&save, needle, "runtime save/reopen regression");
    }
    let derivatives = repo_file(
        "botserver/crates/botsheet/src/storage/xlsx_office_fidelity_4252_derivatives_tests.rs",
    );
    for needle in [
        "manual_calculation_and_zero_denominator_derivatives_reconcile",
        "calcMode=\"manual\"",
        "IFERROR(K2/J2,0)",
        "unknown_formula_result_invalidates_stale_cache_instead_of_zero",
    ] {
        assert_contains(&derivatives, needle, "runtime derivative regression");
    }
    let layout = repo_file("botserver/crates/botsheet/src/storage/xlsx_layout_patch.rs");
    assert_contains(
        &layout,
        "value.parse::<f64>().ok()",
        "fractional column widths compare by rounded model width",
    );
}

#[test]
fn financial_control_fixture_is_pinned_for_this_regression() {
    let root = repo_root();
    let fixture = root.join("bottest/tests/fixtures/office-fidelity/Painel_Financeiro_Completo.xlsx");
    assert!(
        Path::new(&fixture).is_file(),
        "missing financial control fixture {}",
        fixture.display()
    );
    let manifest = repo_file("botsampledocs/manifest.json");
    assert_contains(
        &manifest,
        "39e3e650a0fd430cb76424c947acb028344a2d0d402df499d548923b6192a33b",
        "fixture hash pin",
    );
    let manifest: serde_json::Value =
        serde_json::from_str(&manifest).expect("valid botsampledocs manifest");
    let issues = manifest["cases"]
        .as_array()
        .and_then(|cases| cases.iter().find(|case| case["id"] == "XLSX-PAINEL-01"))
        .and_then(|case| case["issues"].as_array())
        .expect("financial fixture issue mapping");
    for required in [4245, 4246, 4247, 4249, 4251, 4252] {
        assert!(
            issues.iter().any(|issue| issue.as_i64() == Some(required)),
            "financial fixture issue mapping omits #{required}"
        );
    }
}

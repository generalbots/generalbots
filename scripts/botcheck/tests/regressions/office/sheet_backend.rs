//! Offline backend/UI persistence contracts for epic #4204 (#4211-#4216).
//!
//! Verifies the shipped pivot aggregation/persistence hooks and saved-pivot UI
//! guards stay intact alongside the sheet chart/pivot regression suite.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn suite_file(name: &str) -> String {
    repo_file(&format!(
        "botui/ui/suite/sheet/js/modules-sheet-advanced/{name}"
    ))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

#[test]
fn epic_backend_contracts_keep_axis_totals_and_persistence_hooks() {
    let aggregate = repo_file("botserver/crates/botsheet/src/handlers/pivot/aggregate.rs");
    assert_contains(
        &aggregate,
        "Aggregation::Count => Some(self.populated as f64)",
        "COUNT uses populated cells",
    );
    assert_contains(
        &aggregate,
        "if !row_axis {\n            row_totals.clear();\n        }",
        "row axis absence clears phantom row totals",
    );
    assert_contains(
        &aggregate,
        "if !col_axis {\n            col_totals.clear();\n        }",
        "column axis absence clears phantom column totals",
    );
    let helpers = repo_file("botserver/crates/botsheet/src/handlers/pivot/helpers.rs");
    assert_contains(
        &helpers,
        "Some(CellValue::Number(number)) => number.is_finite(),",
        "numeric observations stay finite",
    );
    assert_contains(
        &helpers,
        "Some(CellValue::Text(text)) => !text.trim().is_empty(),",
        "blank text observations stay unpopulated",
    );
    assert_contains(&helpers, "pub(super) fn cell_to_key", "blank grouping keys remain shared");

    let charts = repo_file("botserver/crates/botsheet/src/handlers/data_ops/charts.rs");
    for handler in [
        "pub async fn handle_create_chart(",
        "pub async fn handle_update_chart(",
        "pub async fn handle_move_chart(",
        "pub async fn handle_delete_chart(",
    ] {
        assert_contains(&charts, handler, "chart CRUD handler exists");
    }
    let charts_persist = repo_file("botserver/crates/botsheet/src/handlers/data_ops/charts_persist.rs");
    assert_contains(
        &charts_persist,
        "pub(super) async fn persist_chart_mutation(",
        "chart mutations persist across reload",
    );

    let passthrough = repo_file("botserver/crates/botsheet/src/storage/xlsx_passthrough.rs");
    assert_contains(&passthrough, "let renames = resolution.renames();", "chart edits use the workbook rename resolution");
    assert_contains(
        &passthrough,
        "super::xlsx_chart_patch::patch_chart_entries(&mut entries, sheet, &renames)?;",
        "chart edits patch existing packages",
    );
    assert_contains(
        &passthrough,
        "super::xlsx_pivots_write::patch_entries(&mut entries, sheet, false)?;",
        "new pivots emit native parts",
    );
    assert_contains(
        &passthrough,
        "super::xlsx_pivot_refresh::reconcile_pivot_caches(&mut entries, sheet, &changed_cells)?;",
        "pivot caches reconcile on cell edits",
    );
    assert_contains(
        &passthrough,
        "super::xlsx_chart_cache::reconcile_chart_caches(&mut entries, sheet, &changed_cells)?;",
        "chart caches reconcile on cell edits",
    );

    let pivot_writer = repo_file("botserver/crates/botsheet/src/storage/xlsx_pivots_write.rs");
    assert_contains(&pivot_writer, "pub fn patch_entries(", "native pivot package patcher exists");
    assert_contains(&pivot_writer, "pub fn inject_into_bytes(", "native pivot injector exists");

    let commit = suite_file("22d2_pivot_commit.js");
    assert_contains(&commit, "pivot_destination_missing", "refresh refuses a missing destination");
    let saved_ui = suite_file("22e_pivot_saved_ui.js");
    assert_contains(&saved_ui, "overwrite: true", "post-save update keeps overwrite confirmation");
    assert_contains(
        &saved_ui,
        "Promise.resolve().then(function () {",
        "saved actions run asynchronously after busy is set",
    );
}

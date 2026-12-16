//! Offline Rust regression checks for the #4211/#4214 Sheets chart fidelity
//! contracts. Reads the committed UI and handler sources without Node or a
//! browser, matching the rest of the botcheck suite.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!("cannot read {}: {error}", path.display())
    })
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text
        .find(start)
        .unwrap_or_else(|| panic!("missing marker: {start}"));
    let rest = &text[from..];
    let to = rest
        .find(end)
        .unwrap_or_else(|| panic!("missing marker after {start}: {end}"));
    &rest[..to]
}

#[test]
fn chart_modal_overrides_inline_shell_styles_for_contrast() {
    let css = read("botui/ui/suite/sheet/css/10_charting.css");
    let content = between(&css, "#chart-modal .ss-modal-content {", "}");
    assert!(content.contains("background:") && content.contains("!important"));
    assert!(content.contains("border-color:") && content.contains("!important"));
    assert!(content.contains("color:") && content.contains("!important"));
    let heading = between(&css, "#chart-modal .ss-modal-header h3 {", "}");
    assert!(heading.contains("color:") && heading.contains("!important"));
    let badge = between(&css, ".ss-charting-badge {", "}");
    assert!(badge.contains("--id-warn-bg"));
    assert!(!badge.contains("color-mix(in srgb, var(--id-ink)"));
    let toggle = between(&css, ".ss-charting-table-toggle {", "}");
    assert!(toggle.contains("--sheet-bg-elevated"));
    assert!(!toggle.contains("color-mix(in srgb, var(--id-ink)"));
}

#[test]
fn chart_js_keeps_live_ids_and_sends_cleared_label_range() {
    let charts = read("botui/ui/suite/sheet/js/modules-sheet-advanced/03_charts.js");
    let core_at = charts
        .find("window.SheetCore.currentSheetId")
        .expect("SheetCore lookup");
    let initial_at = charts
        .find("window.__SHEET_INITIAL_ID")
        .expect("initial id fallback");
    assert!(
        core_at < initial_at,
        "live SheetCore id must win over the stale initial id"
    );
    assert!(charts.contains("Data.rangeLabels"));
    let overlay = read("botui/ui/suite/sheet/js/modules-sheet-advanced/18_charts.js");
    assert!(overlay.contains("changes.label_range != null"));
    assert!(overlay.contains("function isRealId"));
    assert!(!overlay.contains("MUTED_FILL"));
    let editor = read("botui/ui/suite/sheet/js/modules-sheet-advanced/18a_chart_editor.js");
    assert!(editor.contains("[\"scatter\"") && editor.contains("[\"column\""));
    let data = read("botui/ui/suite/sheet/js/modules-sheet-advanced/31_charting_data.js");
    assert!(data.contains("rangeLabels: rangeLabels"));
    assert!(data.contains("activeName !== \"\""));
}

#[test]
fn chart_handlers_resolve_ids_and_report_missing_chart() {
    let handlers =
        read("botserver/crates/botsheet/src/handlers/data_ops/charts.rs");
    assert!(handlers.contains("let mut found = false;"));
    assert!(handlers.contains("charts.len() != before"));
    let persist =
        read("botserver/crates/botsheet/src/handlers/data_ops/charts_persist.rs");
    assert!(persist.contains("resolve_sheet_id"));
    assert!(persist.contains("eq_ignore_ascii_case(\"loading\")"));
    let model = read("botserver/crates/botsheet/src/handlers/data_ops/charts_model.rs");
    assert!(model.contains("scatterChart"));
    let write = read("botserver/crates/botsheet/src/storage/xlsx_write_charts.rs");
    assert!(write.contains("scatter_family"));
    let refs = read("botserver/crates/botsheet/src/storage/xlsx_chart_write_refs.rs");
    assert!(refs.contains("specs_from_shape"));
    let refresh = read("botserver/crates/botsheet-core/src/chart_data.rs");
    let refresh_impl =
        read("botserver/crates/botsheet-core/src/chart_data_refresh.rs");
    assert!(refresh.contains("chart_data_refresh"));
    assert!(refresh_impl.contains("resolve_name_spec"));
    assert!(refresh.contains("r0.min(r1)"));
}

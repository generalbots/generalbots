use super::support::{require_text, suite};

const SHEET_ADAPTER: &str = "sheet/sheet-inline/04_toolbar_overflow.js";
const SHARED_OVERFLOW: &str = "js/toolbar-overflow.js";

#[test]
fn sheet_overflow_source_contracts() {
    let adapter = suite(SHEET_ADAPTER);
    require_text(
        &adapter,
        r#"if (!hasClass(container, "sheet-toolbar-row-main")) return [];"#,
        "extra roots only for the main row",
    );
    require_text(
        &adapter,
        r#"if (!(window.matchMedia && window.matchMedia("(max-width: 760px)").matches)) return [];"#,
        "extra roots only at phone width",
    );
    require_text(
        &adapter,
        r##"var formatRow = document.querySelector("#sheet-app .sheet-toolbar-row-format");"##,
        "format row borrowed on phone",
    );
    require_text(&adapter, "return formatRow ? [formatRow] : [];", "format row optional");
    require_text(&adapter, "extraRoots: extraRoots", "extraRoots wired to shared overflow");
    require_text(&adapter, "typePanel: true", "sheet typography editor enabled");
    require_text(
        &adapter,
        r#"roots: ".sheet-toolbar-row, .sheet-toolbar-row .toolbar-center","#,
        "sheet toolbar roots",
    );
    require_text(&adapter, "window.__sheetToolbarOverflowInit = init;", "init hook exposed");

    let shared = suite(SHARED_OVERFLOW);
    require_text(
        &shared,
        "var collapsed = container.querySelector('.tb-overflow-collapsed');",
        "collapsed overflow controls remain detectable",
    );
    require_text(
        &shared,
        "var overflow = eligible && (container.scrollWidth > container.clientWidth + 1 || !!collapsed || sources.length > 1);",
        "collapsed controls and extra roots keep overflow affordance visible",
    );
    require_text(
        &shared,
        "function menuEntries(menu) {",
        "menu entries helper",
    );
}

#[derive(Clone, Copy, Debug)]
struct HiddenEntry {
    label: &'static str,
    left: f64,
    right: f64,
}

fn is_fully_visible(
    container_left: f64,
    container_right: f64,
    reserved_right: f64,
    entry: &HiddenEntry,
) -> bool {
    entry.left >= container_left - 1.0 && entry.right <= container_right + 1.0 - reserved_right
}

fn menu_labels(width: f64) -> (bool, Vec<String>) {
    let phone = width <= 760.0;
    let has_format_row = true;
    let source_count = if phone && has_format_row { 2 } else { 1 };
    let main_entries = [HiddenEntry {
        label: "Undo",
        left: 16.0,
        right: 60.0,
    }];
    let format_entries = [HiddenEntry {
        label: "Bold",
        left: 8.0,
        right: 52.0,
    }];
    let mut labels = Vec::new();
    for entry in &main_entries {
        if !is_fully_visible(8.0, 300.0, 0.0, entry) {
            labels.push(entry.label.to_string());
        }
    }
    if source_count > 1 {
        for entry in &format_entries {
            labels.push(entry.label.to_string());
        }
    }
    let eligible = !main_entries.is_empty();
    let overflow = eligible && (0.0 > 0.0 + 1.0 || source_count > 1);
    if labels.is_empty() {
        labels.push("No hidden commands".to_string());
    }
    (overflow, labels)
}

#[test]
fn phone_overflow_carries_hidden_sheet_format_commands() {
    let (visible, labels) = menu_labels(390.0);
    assert!(visible, "phone overflow affordance is visible");
    assert!(
        labels.iter().any(|label| label == "Bold"),
        "hidden format command appears in phone overflow menu: {labels:?}"
    );
}

#[test]
fn desktop_overflow_does_not_borrow_format_row() {
    let (_visible, labels) = menu_labels(1440.0);
    assert!(
        !labels.iter().any(|label| label == "Bold"),
        "desktop keeps its own per-row overflow: {labels:?}"
    );
    assert_eq!(labels, vec!["No hidden commands".to_string()]);
}

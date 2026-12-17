//! Port of `botui/ui/suite/tests/webtest_uat_gaps.js`.

use super::support::{exists, find_index, read, require_text};

const WRAPPER: &str = "botui/ui/suite/tests/webtest_uat_gaps.js";
const HARNESS: &str = "botui/ui/suite/tests/webtest-apps/00_harness.js";

const GAP_MODULES: &[&str] = &[
    "01_notes_reopen",
    "02_goals_30km",
    "03_goals_12books",
    "04_calendar_45min",
    "05_tasks_complete_delete",
    "06_db_tables_rows_sort",
    "07_db_query_console",
    "09_canvas_draw_select_fill",
    "10_canvas_undo_pdf",
    "11_canvas_wireframe_png",
    "12_canvas_flowchart_svg",
    "13_canvas_icon_svg",
    "14_db_sales_by_state",
    "15_pos_two_items_card",
    "16_canvas_fig_roundtrip",
    "17_canvas_share_collab",
    "18_canvas_org_chart_zoom",
    "19_canvas_screenshot_wireframe",
    "20_canvas_mindmap_rebalance",
    "21_canvas_boot_mount",
];

#[test]
fn uat_gaps_entry_loads_every_gap_module_through_the_apps_harness() {
    let wrapper = read(WRAPPER);
    require_text(
        &wrapper,
        "var harness = require(\"./webtest-apps/00_harness\");",
        "uat gaps wrapper loads the apps harness",
    );
    assert!(exists(HARNESS), "missing webtest-apps harness source");
    require_text(
        &wrapper,
        "require(\"./webtest-uat-gaps/\" + name);",
        "uat gaps wrapper iterates its module names",
    );
    require_text(&wrapper, "harness.finish();", "uat gaps harness finish");
    let harness_pos = find_index(&wrapper, "./webtest-apps/00_harness", "harness require");
    let loop_pos = find_index(&wrapper, "require(\"./webtest-uat-gaps/\"", "module loop");
    let finish_pos = find_index(&wrapper, "harness.finish();", "finish call");
    assert!(
        harness_pos < loop_pos && loop_pos < finish_pos,
        "wrapper order must be harness, gap modules, finish"
    );

    let mut previous = 0usize;
    for name in GAP_MODULES {
        let entry = format!("\"{name}\",");
        let at = find_index(&wrapper, &entry, "uat gaps module list entry");
        assert!(at >= previous, "gap module list must stay ordered at {name}");
        previous = at;
        let path = format!("botui/ui/suite/tests/webtest-uat-gaps/{name}.js");
        assert!(exists(&path), "missing uat gap module {path}");
    }
    assert_eq!(
        wrapper.matches("\".js\",").count(),
        0,
        "gap module names are extensionless"
    );
}

#[test]
fn apps_harness_exposes_the_contract_used_by_uat_gap_modules() {
    let harness = read(HARNESS);
    require_text(&harness, "module.exports = {", "apps harness export table");
    for export in [
        "SUITE_DIR,",
        "test,",
        "assert,",
        "readFile,",
        "fileExists,",
        "makeElement,",
        "makeDocument,",
        "loadScript,",
        "countListeners,",
        "finish,",
    ] {
        require_text(&harness, export, "apps harness export used by gap tests");
    }
    require_text(
        &harness,
        "function makeDocument(opts)",
        "apps harness document stub",
    );
    require_text(
        &harness,
        "function countListeners(el, type)",
        "apps harness listener counter",
    );
    require_text(
        &harness,
        "return Promise.all(PENDING).then(function () {",
        "apps harness waits for async tests",
    );
    require_text(
        &harness,
        "if (FAIL > 0) process.exit(1);",
        "apps harness exits non-zero on failure",
    );
}

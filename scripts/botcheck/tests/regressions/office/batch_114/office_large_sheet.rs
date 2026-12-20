//! Rust port of botui/ui/suite/tests/webtest-office-large/11_sheet.js.
//! Static matrix probes for the Sheets capabilities plus their evidence anchors.

use super::support::{
    find_line, scan_app_js, PROGRESS_CANCEL, SERVER_WINDOW,
};

const GRID: &str = "botui/ui/suite/sheet/js/constants/03_grid_render.js";
const GEOM: &str = "botui/ui/suite/sheet/js/constants/02_grid_geometry.js";
const LOAD: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/22_panels.js";
const INGEST: &str =
    "botui/ui/suite/sheet/js/modules-sheet-advanced/63_ingest_batch.js";
const XLSX: &str = "botserver/crates/botsheet/src/storage/import/xlsx.rs";
const ROUTES: &str = "botserver/crates/botsheet/src/routes.rs";
const ADMISSION: &str = "botserver/crates/botsheet/src/handlers/admission.rs";

fn anchor(rel: &str, pattern: &str) -> usize {
    find_line(rel, pattern)
}

#[test]
fn sheets_windowed_reads_is_a_documented_gap() {
    let load_anchor = anchor(LOAD, r"/api/sheet/load\?id=");
    assert!(load_anchor > 0);
    assert_eq!(
        scan_app_js("Sheets", SERVER_WINDOW),
        0,
        "no /load?range / start_row window parameter in shipped sheet code"
    );
    let geom_anchor = anchor(GEOM, "visibleRowRange");
    assert!(geom_anchor > 0);
}

#[test]
fn sheets_progress_cancel_is_a_documented_gap() {
    assert_eq!(
        scan_app_js("Sheets", PROGRESS_CANCEL),
        0,
        "no AbortController/progress-bar/cancel affordance in sheet code"
    );
    let statuses = anchor(
        INGEST,
        r#"var STATUSES = \["queued", "parsing", "review""#,
    );
    assert!(
        statuses > 0,
        "batch exposes the queued/parsing/review status list"
    );
    let parse = anchor(INGEST, "SheetIngestSim.ensureParse");
    assert!(
        parse > 0,
        "each file advances through the local simulated parse"
    );
}

#[test]
fn sheets_virtualized_render_is_shipped() {
    assert!(anchor(GRID, r#""virtual-grid""#) > 0);
    assert!(anchor(GEOM, "visibleRowRange") > 0);
    assert!(anchor(GRID, "getOrCreateNode") > 0);
}

#[test]
fn sheets_memory_caps_are_pinned_in_rust_import_guard() {
    assert!(
        anchor(XLSX, "import_budget") > 0,
        "budget checked before DOM build"
    );
    assert!(
        anchor(XLSX, "check_full_grid(bytes, budget.max_rows)?;") > 0,
        "bounded streaming pre-scan"
    );
    assert!(
        anchor(XLSX, "cell import limit") > 0,
        "per-sheet cell cap"
    );
}

#[test]
fn sheets_documented_oom_path_is_pinned() {
    assert!(
        anchor(ROUTES, r"upload_policy::body_limit") > 0,
        "route body limit still wired"
    );
    assert!(anchor(ADMISSION, "413/507/429") > 0);
    assert!(anchor(ADMISSION, "small_ceiling_maps_peak_estimate_to_507") > 0);
}

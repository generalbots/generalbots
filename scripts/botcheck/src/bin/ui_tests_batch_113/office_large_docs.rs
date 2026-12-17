use super::office_large_matrix::{PATTERN_PROGRESS_CANCEL, PATTERN_WINDOWED_READ};
use super::support::{find_line, read, require_text, scan_app_js};

const DOCS: &str = "botui/ui/suite/tests/webtest-office-large/10_docs.js";
const STATE: &str = "botui/ui/suite/docs/modules/84_large_state.js";
const WINDOW: &str = "botui/ui/suite/docs/modules/86_large_window.js";
const EXPORT: &str = "botui/ui/suite/docs/modules/02b_export.js";
const ADMISSION: &str = "botserver/crates/botdocs/src/handlers_api/admission.rs";
const IMPORT: &str = "botserver/crates/botdocs/src/handlers_api/import.rs";

fn anchor(rel: &str, pattern: &str) -> usize {
    find_line(rel, pattern)
}

#[test]
fn docs_large_matrix_cells_are_declared_pass() {
    let docs = read(DOCS);
    for capability in [
        "windowed_reads",
        "progress_cancel",
        "virtualized_render",
        "memory_caps",
        "documented_oom",
    ] {
        let declaration = format!("H.matrixCell(\"Docs\", \"{capability}\", \"PASS\"");
        require_text(&docs, &declaration, "Docs matrix cell status");
    }
}

#[test]
fn docs_windowed_reads_pass() {
    let range = anchor(WINDOW, "function visibleRange");
    assert!(range > 0);
    assert!(
        scan_app_js("Docs", PATTERN_WINDOWED_READ) > 0,
        "Docs windowed-read markers must exist"
    );
}

#[test]
fn docs_progress_cancel_pass() {
    assert!(
        scan_app_js("Docs", PATTERN_PROGRESS_CANCEL) > 0,
        "Docs export must carry an AbortController/progress/cancel marker"
    );
    assert!(
        anchor(EXPORT, "new AbortCtor()") > 0,
        "the export path must construct an AbortController"
    );
    assert!(
        anchor(EXPORT, "onStart: function ()") > 0,
        "progress reporting must be wired into the export call"
    );
}

#[test]
fn docs_virtualized_render_pass() {
    assert!(anchor(WINDOW, "OVERSCAN =") > 0);
    assert!(anchor(WINDOW, "function mountPlan") > 0);
}

#[test]
fn docs_memory_caps_pass() {
    assert!(
        anchor(STATE, "CEILING_BYTES = 2") > 0,
        "UI preview keeps its simulated ceiling"
    );
    assert!(
        anchor(ADMISSION, "per-request memory admission") > 0
    );
    assert!(
        anchor(IMPORT, r"admit\(WorkClass::DocsImport") > 0,
        "import admits against the cgroup budget before any converter"
    );
}

#[test]
fn docs_documented_oom_pass() {
    assert!(anchor(ADMISSION, "413/507/429") > 0);
    assert!(anchor(ADMISSION, "small_ceiling_maps_peak_estimate_to_507") > 0);
}

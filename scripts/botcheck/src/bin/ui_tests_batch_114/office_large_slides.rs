//! Rust port of botui/ui/suite/tests/webtest-office-large/12_slides.js.
//! Static matrix probes for the Slides capabilities plus their evidence anchors.

use super::support::{
    find_line, scan_app_js, PROGRESS_CANCEL, SERVER_WINDOW, VIRTUALIZATION,
};

const INIT: &str = "botui/ui/suite/slides/modules/99_init.js";
const GUARD: &str = "botui/ui/suite/slides/modules/98_open_guard.js";
const ADMISSION: &str = "botserver/crates/botslides/src/handlers/admission.rs";
const PPTX_IMPORT: &str = "botserver/crates/botslides/src/pptx/import.rs";
const MEMORY_ERROR: &str =
    "botserver/crates/botcore/src/shared/memory_admission/error.rs";

fn anchor(rel: &str, pattern: &str) -> usize {
    find_line(rel, pattern)
}

#[test]
fn slides_windowed_reads_is_a_documented_gap() {
    assert!(anchor(INIT, r"fetch\('/api/slides/") > 0);
    assert!(anchor(GUARD, "presentation-view") > 0);
    assert_eq!(
        scan_app_js("Slides", SERVER_WINDOW),
        0,
        "no windowed/range deck read in slides JS"
    );
}

#[test]
fn slides_progress_cancel_markers_now_exist_on_deck_open() {
    // The pending JS guard asserted scan_app_js("Slides", progressCancel) == 0.
    // Current shipped Slides modules include the deck-open progress bar and
    // AbortController cancellation (99_init.js) plus presenter note request
    // cancellation, so that GAP assertion is stale against this tree. Keep the
    // original "Opening deck" anchor and pin the current non-zero capability.
    assert!(anchor(INIT, "Opening deck") > 0);
    let markers = scan_app_js("Slides", PROGRESS_CANCEL);
    assert!(
        markers > 0,
        "Slides deck-open progress/cancel markers disappeared from shipped modules"
    );
}

#[test]
fn slides_virtualized_render_is_shipped() {
    assert!(
        scan_app_js("Slides", VIRTUALIZATION) > 0,
        "thumbnail rail/sorter use a viewport window plus overscan"
    );
    assert!(anchor(GUARD, "slide-thumbnails") > 0);
}

#[test]
fn slides_memory_caps_are_pinned_in_rust_import_guard() {
    assert!(
        anchor(ADMISSION, "per-request memory admission and import budget") > 0
    );
    assert!(anchor(PPTX_IMPORT, "import_budget") > 0);
}

#[test]
fn slides_documented_oom_path_is_pinned() {
    assert!(anchor(MEMORY_ERROR, "HTTP 507") > 0);
    assert!(anchor(ADMISSION, "fn reject") > 0);
}

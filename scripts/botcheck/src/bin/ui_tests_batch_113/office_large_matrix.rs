use super::support::{app_root, exists, scan_app_js};

pub const PATTERN_WINDOWED_READ: &str =
    r"windowed|/load\?|range=|start_row|blocksInRange|visibleRange";
pub const PATTERN_PROGRESS_CANCEL: &str =
    r"AbortController|progress-?bar|aria-valuenow|cancelImport|abortImport|abort-controller";
pub const PATTERN_VIRTUALIZATION: &str =
    r"virtual-grid|visibleRowRange|renderWindow|mountPlan|OVERSCAN";
pub const PATTERN_SERVER_WINDOW: &str =
    r"/load\?range|loadRange|start_row=|end_row=|&range=|&offset=";
pub const PATTERN_MEMORY_BUDGET: &str =
    r"peak[_-]?rss|admission|cgroup|byte[_-]?budget|MAX_REQUEST_BYTES|Insufficient Storage";
pub const PATTERN_OOM_PATH: &str =
    r"\bOOM\b|out of memory|507|Insufficient Storage|MemoryError";

const CAPABILITIES: [(&str, &str); 5] = [
    ("windowed_reads", "Windowed / paged reads"),
    ("progress_cancel", "Progress + cancel"),
    ("virtualized_render", "Virtualized rendering"),
    ("memory_caps", "Memory caps / byte budgets"),
    ("documented_oom", "Documented OOM path"),
];

const APPS: [(&str, &str); 3] = [
    ("Docs", "botui/ui/suite/docs/modules"),
    ("Sheets", "botui/ui/suite/sheet"),
    ("Slides", "botui/ui/suite/slides/modules"),
];

#[test]
fn office_large_matrix_declares_capabilities_apps_and_patterns() {
    let expected_capabilities = [
        ("windowed_reads", "Windowed / paged reads"),
        ("progress_cancel", "Progress + cancel"),
        ("virtualized_render", "Virtualized rendering"),
        ("memory_caps", "Memory caps / byte budgets"),
        ("documented_oom", "Documented OOM path"),
    ];
    assert_eq!(
        CAPABILITIES, expected_capabilities,
        "matrix capability declarations"
    );
    let expected_apps = [
        ("Docs", "botui/ui/suite/docs/modules"),
        ("Sheets", "botui/ui/suite/sheet"),
        ("Slides", "botui/ui/suite/slides/modules"),
    ];
    assert_eq!(APPS, expected_apps, "matrix app declarations");
    for (id, root) in APPS {
        assert!(exists(root), "large-module root must ship: {root}");
        assert!(
            app_root(id) == Some(root),
            "Rust port keeps the large-module root for {id}"
        );
    }
    assert_eq!(
        PATTERN_WINDOWED_READ,
        r"windowed|/load\?|range=|start_row|blocksInRange|visibleRange",
        "pinned windowed-read scan pattern"
    );
    assert_eq!(
        PATTERN_PROGRESS_CANCEL,
        r"AbortController|progress-?bar|aria-valuenow|cancelImport|abortImport|abort-controller",
        "pinned progress-cancel scan pattern"
    );
    assert_eq!(
        PATTERN_VIRTUALIZATION,
        r"virtual-grid|visibleRowRange|renderWindow|mountPlan|OVERSCAN",
        "pinned virtualization scan pattern"
    );
    assert_eq!(
        PATTERN_SERVER_WINDOW,
        r"/load\?range|loadRange|start_row=|end_row=|&range=|&offset=",
        "pinned server-window scan pattern"
    );
    assert_eq!(
        PATTERN_MEMORY_BUDGET,
        r"peak[_-]?rss|admission|cgroup|byte[_-]?budget|MAX_REQUEST_BYTES|Insufficient Storage",
        "pinned memory-budget scan pattern"
    );
    assert_eq!(
        PATTERN_OOM_PATH,
        r"\bOOM\b|out of memory|507|Insufficient Storage|MemoryError",
        "pinned OOM-path scan pattern"
    );
}

#[test]
fn office_large_matrix_scan_helpers_match_source_patterns() {
    assert!(
        scan_app_js("Docs", PATTERN_WINDOWED_READ) > 0,
        "Docs windowed-read markers must exist"
    );
    assert_eq!(
        scan_app_js("Unknown", PATTERN_WINDOWED_READ),
        0,
        "unknown app returns an empty scan"
    );
    assert!(PATTERN_PROGRESS_CANCEL.contains("AbortController"));
    assert!(PATTERN_VIRTUALIZATION.contains("mountPlan"));
    assert!(PATTERN_SERVER_WINDOW.contains("start_row="));
    assert!(PATTERN_MEMORY_BUDGET.contains("admission"));
    assert!(PATTERN_OOM_PATH.contains("507"));
}

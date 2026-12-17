use super::support::{app_root, exists, require_text, scan_app_js};

const MATRIX: &str = "botui/ui/suite/tests/webtest-office-large/01_matrix.js";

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
    let matrix = read(MATRIX);
    for (id, label) in CAPABILITIES {
        let line = format!("  {{ id: \"{id}\", label: \"{label}\" }}");
        require_text(&matrix, &line, "matrix capability declaration");
    }
    for (id, root) in APPS {
        let line = format!("  {{ id: \"{id}\", largeModules: \"{root}\" }}");
        require_text(&matrix, &line, "matrix app declaration");
        assert!(exists(root), "large-module root must ship: {root}");
        assert!(
            app_root(id) == Some(root),
            "Rust port keeps the large-module root for {id}"
        );
    }
    for line in [
        r#"  windowedRead: "windowed|/load\\?|range=|start_row|blocksInRange|visibleRange","#,
        r#"  progressCancel: "AbortController|progress-?bar|aria-valuenow|cancelImport|abortImport|abort-controller","#,
        r#"  virtualization: "virtual-grid|visibleRowRange|renderWindow|mountPlan|OVERSCAN","#,
        r#"  serverWindow: "/load\\?range|loadRange|start_row=|end_row=|&range=|&offset=","#,
        r#"  memoryBudget: "peak[_-]?rss|admission|cgroup|byte[_-]?budget|MAX_REQUEST_BYTES|Insufficient Storage","#,
        r#"  oomPath: "\\bOOM\\b|out of memory|507|Insufficient Storage|MemoryError""#,
    ] {
        require_text(&matrix, line, "matrix scan pattern declaration");
    }
    for needle in [
        "CAPABILITIES: CAPABILITIES,",
        "APPS: APPS,",
        "PATTERNS: PATTERNS,",
        "scanAppJs: function (H, appId, pattern) {",
    ] {
        require_text(&matrix, needle, "matrix export contract");
    }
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

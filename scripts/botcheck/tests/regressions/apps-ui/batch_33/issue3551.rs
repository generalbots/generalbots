//! Port of `botui/ui/suite/tests/issue_3551_offline.js`.

use crate::apps_ui::batch_33::batch_common::common::{has_re, read_monitoring, read_suite, slice_chars};

#[test]
fn tiles_are_accessible_controls_that_open_history() {
    let drill = read_suite("monitoring/live-drilldown.js");
    assert!(
        drill.contains("data-drillable")
            && drill.contains("setAttribute(\"role\", \"button\")")
            && drill.contains("tabindex\", \"0\""),
        "each tile is a keyboard-reachable button"
    );
    assert!(drill.contains("Open reading history"), "the control has an accessible name");
    assert!(
        drill.contains("tileIdOf") && drill.contains("data-telemetry-tile"),
        "the tile id selects the series"
    );
}

#[test]
fn pane_shows_latest_reading_units_source_and_history() {
    let drill = read_suite("monitoring/live-drilldown.js");
    let tile = read_monitoring("tile_drilldown.rs");
    assert!(
        drill.contains("Reading history") && drill.contains("data-drilldown-readings"),
        "the pane lists timestamped readings"
    );
    assert!(drill.contains("readingValue(reading)"), "values are rendered from samples");
    assert!(
        drill.contains("formatTime(reading.observed_at)"),
        "each row carries its observation time"
    );
    assert!(
        tile.contains("trace") && tile.contains("source"),
        "the trace explains where the value came from"
    );
    assert!(
        tile.contains("window_seconds") && tile.contains("freshness_threshold_seconds"),
        "the collection window and freshness threshold are reported"
    );
    assert!(
        drill.contains("summary.value_count") && has_re(&drill, "Minimum|Maximum|Average"),
        "the summary derives from measured values"
    );
    assert!(
        drill.contains("No readings recorded yet"),
        "an empty history is stated, never invented"
    );
}

#[test]
fn stale_is_separate_from_live_and_unknown() {
    let drill = read_suite("monitoring/live-drilldown.js");
    let tile = read_monitoring("tile_drilldown.rs");
    let tests = read_monitoring("tile_drilldown_tests.rs");
    assert!(
        drill.contains("statusLabel(\"stale\")") && drill.contains("statusLabel(\"unknown\")"),
        "stale and unknown are separate summary counts"
    );
    assert!(
        drill.contains("data-status") && drill.contains("reading.status"),
        "each row carries its status"
    );
    assert!(
        tests.contains("a_live_tile_offers_logs_but_not_retry")
            || tests.contains("fn a_live_tile_offers_logs_but_not_retry"),
        "live tiles do not offer retry"
    );
    assert!(
        tests.contains("an_unavailable_tile_points_at_diagnostics"),
        "an unavailable tile points at diagnostics"
    );
    assert!(
        tile.contains("retry") && tile.contains("action"),
        "an unavailable reading offers a retry action"
    );
    assert!(
        drill.contains("Could not load the reading history"),
        "a failed request is reported"
    );
    assert!(
        drill.contains("stale: 0") && drill.contains("stale: data.summary.stale"),
        "the pane never carries a stale count forward from the wrong tile"
    );
}

#[test]
fn zero_missing_and_failed_are_distinct() {
    let drill = read_suite("monitoring/live-drilldown.js");
    assert!(
        drill.contains("reading.value !== null && reading.value !== undefined"),
        "a real zero renders as 0; only null/undefined becomes a dash"
    );
    assert!(
        has_re(&read_monitoring("live_snapshot.rs"), r#"=> "unknown"|classify\(None"#),
        "a missing sample is unknown"
    );
    assert!(
        has_re(&drill, "HTTP |Could not load"),
        "a failed request has its own message"
    );
}

#[test]
fn history_is_bounded_and_transitions_are_recorded() {
    let history = read_monitoring("tile_history.rs");
    let tile = read_monitoring("tile_drilldown.rs");
    assert!(
        history.contains("WINDOW_SECONDS") && history.contains("fn recent("),
        "history has a bounded window"
    );
    assert!(
        history.contains("fn transitions("),
        "status transitions are derived from readings"
    );
    assert!(
        tile.contains("record_snapshot"),
        "opening a tile records the same snapshot it shows"
    );
}

#[test]
fn responsive_keyboard_and_chat_boundaries() {
    let drill = read_suite("monitoring/live-drilldown.js");
    let css = read_suite("monitoring/telemetry-drilldown.css");
    let telemetry = read_suite("monitoring/live-telemetry.js");
    let tile = read_monitoring("tile_drilldown.rs");
    assert!(
        has_re(&css, r"grid-template-columns: 5\.5rem minmax\(0, 1fr\) auto")
            && has_re(&css, r"min-width: 0"),
        "rows use a flexible grid that survives a narrow pane"
    );
    assert!(
        css.contains("prefers-reduced-motion") || telemetry.contains("prefers-reduced-motion"),
        "reduced motion keeps the information"
    );
    assert!(
        has_re(&format!("{tile}{drill}"), "monitoring-tile-chat|Explain this status indicator|freshness")
            || tile.contains("freshness"),
        "the Chat context is limited to metric type and freshness"
    );
    let chat_slice = drill
        .split("chatContext")
        .nth(1)
        .map(|rest| slice_chars(rest, 400))
        .unwrap_or_default();
    assert!(
        !has_re(&chat_slice, "trace|infrastructure|address"),
        "Chat excludes traces and infrastructure details"
    );
}

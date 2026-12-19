use super::large_model::{
    baseline_estimate, baseline_rows, default_state, degrade_editable, degrade_evaluate,
    degrade_start, enable_anyway, Estimate, BASELINE_COLUMNS, BASELINE_LOCAL, DEFERRED_NOTE,
};
use super::support::{count_matches, find_index, require_text, suite};

#[test]
fn degradation_source_contract_and_threshold() {
    let source = suite("docs/modules/88_large_degradation.js");
    require_text(&source, "D.evaluate = evaluate", "degradation evaluate exported");
    require_text(&source, "D.start = start", "degradation start exported");
    require_text(&source, "D.enableAnyway = enableAnyway", "override exported");
    require_text(&source, "D.editable = editable", "editable gate exported");
    require_text(
        &source,
        "Editing will be slow — opened in read-only preview",
        "degraded banner fallback",
    );
    let small = degrade_evaluate(5.0, Some(10.0));
    assert!(!small.read_only);
    assert_eq!(small.banner_key, "docs-large-edit-ready");
    assert_eq!(small.action_key, None);
    let large = degrade_evaluate(20.0, Some(10.0));
    assert!(large.read_only);
    assert_eq!(large.banner_key, "docs-large-degraded-banner");
    assert_eq!(large.action_key, Some("docs-large-enable-anyway"));
    assert_eq!(
        large.banner_fallback,
        "Editing will be slow — opened in read-only preview"
    );
    assert_eq!(degrade_evaluate(20.0, None).threshold_mb, 10.0);
}

#[test]
fn degradation_gates_editing_until_explicit_override() {
    let mut state = default_state();
    let verdict = degrade_start(20.0, Some(10.0), &mut state);
    assert!(!state.editing_enabled);
    assert!(!degrade_editable(&verdict, &state));
    assert!(enable_anyway(&mut state));
    assert!(degrade_editable(&verdict, &state));
    let ready = degrade_start(5.0, Some(10.0), &mut state);
    assert!(state.editing_enabled);
    assert!(degrade_editable(&ready, &state));
}

#[test]
fn baseline_rows_are_deterministic_formulas() {
    let five = baseline_estimate(5);
    let want_five = Estimate {
        size: "5 MB".to_string(),
        blocks: 5120,
        heap: "30 MB".to_string(),
        ttfp: "1.0 s".to_string(),
        keystroke: "8 ms".to_string(),
        autosave: "60 ms".to_string(),
        wire: "5242880 B".to_string(),
    };
    assert_eq!(five, want_five);
    let twenty = baseline_estimate(20);
    let want_twenty = Estimate {
        size: "20 MB".to_string(),
        blocks: 20480,
        heap: "120 MB".to_string(),
        ttfp: "2.8 s".to_string(),
        keystroke: "14 ms".to_string(),
        autosave: "180 ms".to_string(),
        wire: "20971520 B".to_string(),
    };
    assert_eq!(twenty, want_twenty);
    let rows = baseline_rows();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[1].size, "10 MB");
    assert_eq!(
        BASELINE_LOCAL,
        "LOCAL ESTIMATE — not measured browser/server numbers"
    );
}

#[test]
fn baseline_render_builds_scoped_i18n_table() {
    let source = suite("docs/modules/89_large_baseline.js");
    require_text(
        &source,
        "NS.el(\"h4\", \"gb-large-baseline-title\")",
        "title element class",
    );
    require_text(
        &source,
        "\"docs-large-baseline-title\", \"Baseline (local estimate)\"",
        "title catalog key and fallback",
    );
    require_text(
        &source,
        "note.setAttribute(\"data-i18n\", \"docs-large-baseline-local\");",
        "note uses catalog key",
    );
    require_text(&source, "note.textContent = localLabel();", "note matches helper");
    require_text(&source, "NS.el(\"table\", \"gb-large-baseline-table\")", "table element");
    require_text(&source, "th.setAttribute(\"scope\", \"col\");", "headers scoped");
    require_text(&source, "B.COLUMNS.forEach(function (column) {", "columns rendered");
    require_text(&source, "rows().forEach(function (row) {", "rows rendered");
    require_text(
        &source,
        "[row.size, row.heap, row.ttfp, row.keystroke, row.autosave, row.wire].forEach(function (value) {",
        "six cells per row",
    );
    require_text(&source, "NS.el(\"p\", \"gb-large-deferred\")", "deferred note element");
    require_text(&source, "deferred.textContent = NS.deferredNote();", "deferred note copy");

    let title = find_index(&source, "host.appendChild(title);", "title appended");
    let note = find_index(&source, "host.appendChild(note);", "note appended");
    let table = find_index(&source, "host.appendChild(table);", "table appended");
    let deferred = find_index(&source, "host.appendChild(deferred);", "deferred appended");
    assert!(title < note && note < table && table < deferred);
    assert_eq!(count_matches(&source, "host.appendChild("), 4);

    let mut previous = 0usize;
    for key in BASELINE_COLUMNS {
        let at = find_index(&source, &format!("\"{key}\""), "baseline column key");
        assert!(at >= previous, "column keys appear in declared order");
        previous = at;
    }
    assert_eq!(BASELINE_COLUMNS.len(), 6);
    let rows = baseline_rows();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[2].size, "20 MB");
    assert_eq!(rows[0].size, "5 MB");
    assert!(DEFERRED_NOTE.starts_with("Deferred:"));
}

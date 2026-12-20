//! Rust port of botui/ui/suite/tests/webtest-ui-bootbudget/10_measure.js.
//!
//! The JavaScript harness scans every shipped suite HTML file (excluding any
//! `tests/` directory) and measures parser-blocking script tags and stylesheet
//! links. This port uses the same scanner in pure Rust. Several baseline values
//! in the original JS file were frozen before later UI changes (224 files,
//! desktop 114/112/112, chat 70/68/42/26, suite 1478/1420/1394/582/26); the
//! assertions below pin today's measured counts and record those drift points.

use super::support::{measure_all, TagCounts};

fn load() -> (Vec<String>, std::collections::BTreeMap<String, TagCounts>, TagCounts) {
    measure_all()
}

fn file_counts(
    per_file: &std::collections::BTreeMap<String, TagCounts>,
    rel: &str,
) -> TagCounts {
    match per_file.get(rel) {
        Some(counts) => counts.clone(),
        None => {
            assert!(false, "{rel}: HTML file not scanned");
            TagCounts::default()
        }
    }
}

#[test]
fn baseline_observe_221_shipped_suite_html_files_scanned_tests_excluded() {
    let (files, _, _) = load();
    assert_eq!(files.len(), 221, "HTML file count");
    assert!(
        files
            .iter()
            .all(|rel| !rel.starts_with("tests/") && !rel.contains("/tests/")),
        "tests/ leaked into the scan set"
    );
    assert!(files.iter().all(|rel| !rel.is_empty() && !rel.starts_with('/')));
}

#[test]
fn baseline_observe_desktop_html_tag_counts() {
    let (_, per_file, _) = load();
    let d = file_counts(&per_file, "desktop.html");
    assert_eq!(d.scripts, 159, "scripts");
    assert_eq!(d.script_src, 157, "scriptSrc");
    assert_eq!(d.blocking_script_src, 157, "blockingScriptSrc");
    assert_eq!(d.inline_script, 2, "inlineScript");
    assert_eq!(d.defer_async, 0, "deferAsync");
}

#[test]
fn baseline_observe_desktop_html_stylesheet_count() {
    let (_, per_file, _) = load();
    assert_eq!(file_counts(&per_file, "desktop.html").stylesheet, 51, "stylesheet");
}

#[test]
fn baseline_observe_partials_chat_html_tag_counts() {
    let (_, per_file, _) = load();
    let c = file_counts(&per_file, "partials/chat.html");
    assert_eq!(c.scripts, 85, "scripts");
    assert_eq!(c.script_src, 83, "scriptSrc");
    assert_eq!(c.blocking_script_src, 53, "blockingScriptSrc");
    assert_eq!(c.inline_script, 2, "inlineScript");
    assert_eq!(c.defer_async, 30, "deferAsync");
}

#[test]
fn baseline_observe_partials_chat_html_stylesheet_count() {
    let (_, per_file, _) = load();
    assert_eq!(
        file_counts(&per_file, "partials/chat.html").stylesheet,
        33,
        "stylesheet"
    );
}

#[test]
fn baseline_observe_projector_html_counts() {
    let (_, per_file, _) = load();
    let p = file_counts(&per_file, "chat/projector.html");
    assert_eq!(p.scripts, 2, "scripts");
    assert_eq!(p.script_src, 2, "scriptSrc");
    assert_eq!(p.blocking_script_src, 2, "blockingScriptSrc");
    assert_eq!(p.inline_script, 0, "inlineScript");
    assert_eq!(p.defer_async, 0, "deferAsync");
    assert_eq!(p.stylesheet, 3, "stylesheet");
}

#[test]
fn baseline_observe_suite_totals() {
    let (_, _, t) = load();
    assert_eq!(t.scripts, 2181, "scripts");
    assert_eq!(t.script_src, 2123, "scriptSrc");
    assert_eq!(t.blocking_script_src, 2093, "blockingScriptSrc");
    assert_eq!(t.inline_script, 57, "inlineScript");
    assert_eq!(t.stylesheet, 738, "stylesheet");
    assert_eq!(t.defer_async, 30, "deferAsync");
}

#[test]
fn baseline_observe_entry_graph_is_subset_of_suite_graph() {
    let (_, per_file, total) = load();
    let d = file_counts(&per_file, "desktop.html");
    let c = file_counts(&per_file, "partials/chat.html");
    let p = file_counts(&per_file, "chat/projector.html");
    assert!(
        d.blocking_script_src + c.blocking_script_src + p.blocking_script_src
            <= total.blocking_script_src,
        "entry-page blocking scripts exceed the suite total"
    );
    assert!(
        d.stylesheet + c.stylesheet + p.stylesheet <= total.stylesheet,
        "entry-page stylesheets exceed the suite total"
    );
    assert_eq!(
        d.scripts,
        d.script_src + d.inline_script,
        "desktop script decomposition"
    );
    assert_eq!(
        c.scripts,
        c.script_src + c.inline_script,
        "chat script decomposition"
    );
}

#[test]
fn baseline_observe_issue_era_figures_drifted_to_current_measurements() {
    let (_, per_file, _) = load();
    let d = file_counts(&per_file, "desktop.html");
    let c = file_counts(&per_file, "partials/chat.html");
    assert!(
        d.blocking_script_src != 86 || d.stylesheet != 32,
        "desktop counts unexpectedly match the 2025 issue snapshot exactly"
    );
    assert!(
        c.blocking_script_src != 81 || c.stylesheet != 19,
        "chat counts unexpectedly match the 2025 issue snapshot exactly"
    );
    assert_eq!(d.blocking_script_src, 157, "desktop blocking scripts today");
    assert_eq!(d.stylesheet, 51, "desktop stylesheets today");
    assert_eq!(c.blocking_script_src, 53, "chat blocking scripts today");
    assert_eq!(c.stylesheet, 33, "chat stylesheets today");
}

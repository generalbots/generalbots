//! Offline Rust botcheck regression for issue #4317: Analytics period changes,
//! late responses, failure/empty distinction, retry, and per-window periods.
//!
//! These checks read the shipped sources and assert the concrete contracts
//! without spawning Node, Python, Cargo sub-builds or a browser.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

#[test]
fn analytics_period_requests_reject_earlier_responses_and_keep_failure_distinct() {
    let periods = read("botui/ui/suite/analytics/analytics-periods.js");

    contains(&periods, "range === rangeOf(root) && chartType === typeOf(panel)", "stale response checks range and chart type");
    contains(&periods, "stateOf(panel).xhr === xhr", "stale response checks the newest request");
    contains(&periods, "event.detail.shouldSwap = false;", "late response blocks swap");
    contains(&periods, "event.preventDefault();", "late response cancels swap");
    contains(&periods, "state.displayed = request.range;", "success records the displayed range");
    contains(&periods, "state.failed = false;", "success clears failed state");
    contains(&periods, "state.empty = isEmptyResponse(request.panel);", "empty success is tracked");
    contains(&periods, "analytics-period-empty", "empty result has its own status");
    contains(&periods, "const failed = event.detail?.failed === true ||", "afterRequest honors htmx failure");
    contains(&periods, "htmx:responseError", "HTTP response errors mark failure");
    contains(&periods, "htmx:swapError", "swap errors mark failure");
    contains(&periods, "htmx:sendError", "network errors mark failure");
    contains(&periods, "htmx:timeout", "timeouts mark failure");
    contains(&periods, "htmx:onLoadError", "load errors mark failure");
    contains(&periods, "panel.removeAttribute(\"aria-busy\");", "failure clears busy state");
    contains(&periods, "retry.hidden = !state.failed;", "failure exposes retry and success hides it");
    contains(&periods, "if (!state.displayed) panel.querySelector(\".chart-loading\")?.remove();", "initial failure replaces loading");
    contains(&periods, "refreshPanel(panel);", "retry refreshes the affected panel");
    contains(&periods, "document.querySelectorAll(ROOT).forEach", "period state is scoped per dashboard root");
    contains(&periods, "if (typeof window.updateTimeRange !== \"function\")", "period helper does not clobber another app");
    contains(&periods, "window.GBAnalyticsPeriods = { update, rangeOf, mount, isStale };", "period controller exposes scoped update and stale check");
    contains(&periods, "document.readyState === \"loading\"", "controller waits for the document before mounting");
}

#[test]
fn analytics_history_and_brush_keep_period_scope_and_ignore_late_failures() {
    let history = read("botui/ui/suite/analytics/analytics-brush-history.js");
    let brush = read("botui/ui/suite/analytics/analytics-brush.js");

    contains(&history, "if (periods && typeof periods.update === \"function\") periods.update(filter, root);", "history restores the period on the owning window");
    contains(&history, "else if (typeof window.updateTimeRange === \"function\") window.updateTimeRange(filter, root);", "history keeps the legacy fallback");
    contains(&brush, "window.GBAnalyticsPeriods.isStale(event.detail && event.detail.xhr)", "brush ignores late failed requests");
    contains(&brush, "[\"htmx:responseError\", \"htmx:sendError\", \"htmx:timeout\"]", "brush still marks current failures stale");
}

#[test]
fn analytics_period_status_keys_exist_in_every_locale() {
    let keys = [
        "analytics-period-label",
        "analytics-period-showing",
        "analytics-period-failed-previous",
        "analytics-period-failed",
        "analytics-period-empty",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/analytics.ftl"));
        for key in keys {
            let prefix = format!("{key} = ");
            assert!(
                catalog.lines().any(|line| line.starts_with(&prefix) && line.len() > prefix.len()),
                "{locale} carries {key}"
            );
        }
    }
}

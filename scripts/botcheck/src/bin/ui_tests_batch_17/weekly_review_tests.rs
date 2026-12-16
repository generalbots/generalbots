//! Port of `3374_weekly_review_test.js`.

use super::weekly_review::WeeklyReview;
use super::weekly_review_fixture::items_fixture;
use super::{interpolate, read_repo};
use serde_json::json;

#[test]
fn renders_every_actionable_fact() {
    let mut review = WeeklyReview::new();
    review.load(
        Ok(json!({
            "items": items_fixture(),
            "counts": { "overdue_check_in": 1 }
        })),
        false,
    );
    let html = review.list_html.clone();
    assert!(review.loaded);
    assert!(html.contains("Qualified leads"));
    assert!(html.contains("Grow revenue"));
    assert!(html.contains("Baseline") && html.contains("Current") && html.contains("Target"));
    assert!(html.contains("▲ +3"));
    assert!(html.contains("Last evidence") && html.contains("2026-12-10"));
    assert!(html.contains("Overdue check-in"));
    assert!(html.contains("Outcome to review"));
    assert!(html.contains("Review outcome"));
    assert!(html.contains("Task approval"));
    assert!(html.contains("Open task"));
    assert!(html.contains("Ada"));
    assert!(html.contains("No data"));
    assert!(html.contains("0 days"));
    assert!(!html.contains("next_action"));
}

#[test]
fn filters_scroll_reload_and_failure_states() {
    let mut review = WeeklyReview::new();
    review.load(Ok(json!({ "items": items_fixture(), "counts": {} })), false);
    review.filters.owner = "owner-2".to_string();
    review.render();
    let filtered = review.list_html.clone();
    assert!(filtered.contains("Churn"));
    assert!(!filtered.contains("Qualified leads"));
    review.filters.owner.clear();

    review.scroll = 42;
    review.render();
    assert_eq!(review.list_scroll_top, 42);

    review.filters.period = "q4-2026".to_string();
    review.load(Ok(json!({ "items": items_fixture(), "counts": {} })), true);
    assert_eq!(review.filters.period, "q4-2026");
    assert!(review.status_text.contains("updated"));

    let mut failed = WeeklyReview::new();
    failed.load(Err(503), false);
    assert!(failed.failed);
    assert!(failed.status_text.contains("could not be loaded"));
    assert!(failed.list_html.contains("could not be loaded"));

    let source = read_repo("botui/ui/suite/goals/modules/17_weekly_review.js");
    assert!(!source.is_empty());
    assert!(source.contains("/api/goals/review"));
    assert!(source.contains("goals-review-category-overdue"));
    assert!(source.contains("goals-review-category-missing"));
}

// Keep the interpolation helper exercised on the translation path used by the
// test fixture harness.
#[test]
fn harness_translation_substitutes_placeholders() {
    let text = interpolate("Hierarchy loaded: { $count } objectives.", &[("count", "2".to_string())]);
    assert_eq!(text, "Hierarchy loaded: 2 objectives.");
}

//! Offline tests for the effective dashboard aggregate (#4219).

use super::*;

fn view(status: ObjectiveStatus, score: f32) -> ObjectiveGradeView {
    ObjectiveGradeView {
        derived_score: score,
        score,
        score_source: ScoreSource::Derived,
        status,
        status_source: StatusSource::Derived,
        pace: None,
        grade: None,
        suggestion: None,
        key_results: 1,
    }
}

#[test]
fn tile_counts_and_average_derive_from_effective_views() {
    let views = vec![
        view(ObjectiveStatus::OnTrack, 0.4),
        view(ObjectiveStatus::AtRisk, 0.4),
        view(ObjectiveStatus::Completed, 1.0),
        view(ObjectiveStatus::Cancelled, 0.0),
    ];
    let (total, completed, at_risk, average) = summarize_views(&views);
    assert_eq!(total, 4);
    assert_eq!(completed, 1);
    assert_eq!(at_risk, 1);
    assert_eq!(average, 0.45);

    let (empty_total, _, _, empty_average) = summarize_views(&[]);
    assert_eq!(empty_total, 0);
    assert_eq!(empty_average, 0.0);
}

#[test]
fn tile_average_uses_the_published_effective_score() {
    let mut tracked = view(ObjectiveStatus::OnTrack, 0.2);
    tracked.derived_score = 0.2;
    tracked.score = 0.8;
    tracked.score_source = ScoreSource::Manual;
    let mut completed = view(ObjectiveStatus::Completed, 1.0);
    completed.derived_score = 0.4;
    completed.score = 0.6;
    completed.status_source = StatusSource::Manual;

    let (total, completed_count, at_risk, average) =
        summarize_views(&[tracked, completed]);
    assert_eq!(total, 2);
    assert_eq!(completed_count, 1);
    assert_eq!(at_risk, 0);
    assert_eq!(average, 0.7);
}

#[test]
fn dashboard_derives_every_clock_dependent_value_from_one_wall_clock() {
    let source = include_str!("dashboard.rs");
    assert_eq!(
        source.matches("Utc::now()").count(),
        1,
        "dashboard must read the wall clock once"
    );
    assert!(source.contains("let today = now.date_naive();"));
    assert!(
        !source.contains("let today = Utc::now()"),
        "a second today would let tiles and stale counts disagree at midnight"
    );
}

#[test]
fn initial_dashboard_load_waits_for_the_period_scope_to_be_initialized() {
    let boot = include_str!("../../../../../botui/ui/suite/goals/modules/06_boot.js");
    let selector_init = boot.find("initPeriodSelector();").expect("period selector initialization");
    let eager_load = boot.rfind("\n  loadGoalsStats();\n");
    assert!(eager_load.is_none(), "boot must not fetch before the shared filter initializes");
    assert!(selector_init < boot.find("document.body.addEventListener").unwrap());
    let hierarchy = include_str!("../../../../../botui/ui/suite/goals/modules/14c_hierarchy_boot.js");
    let (_, initialized) = hierarchy.split_once("select.value = current")
        .expect("the shared period filter selects the initial scope");
    let (before_change, _) = initialized.split_once("select.addEventListener(\"change\"")
        .expect("period change handler");
    assert_eq!(before_change.matches("window.loadGoalsStats();").count(), 1,
        "the shared period filter reads once after setting scope, before any change");
}

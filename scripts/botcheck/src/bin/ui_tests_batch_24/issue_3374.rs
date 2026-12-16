use super::common::{find_root, must_all, read_suite};
use super::issue_3374_sim::*;

#[test]
fn rows_name_primary_actions_and_own_run_task_buttons() {
    let mut sim = ReviewSim::new(false);
    sim.load(false);
    let html = &sim.list_html;
    for action in ["review_outcome", "fix_run", "check_in", "open_task", "review"] {
        assert!(
            html.contains(&format!("data-review-do=\"{action}\"")),
            "{action} row missing"
        );
    }
    for label in ["Review outcome", "Fix run", "Open task", "Open result"] {
        assert!(html.contains(&format!(">{label}<")), "{label} label missing");
    }
    assert_eq!(html.matches("data-review-run=").count(), 2);
    assert_eq!(html.matches("data-review-task=").count(), 1);
}

#[test]
fn period_owner_team_filters_narrow_in_place_and_clear_back() {
    let mut sim = ReviewSim::new(false);
    sim.load(false);
    assert!(sim.period_bound);
    assert!(sim.team_html.contains("Growth"));
    assert!(sim.team_html.contains("Support"));
    assert!(!sim.team_html.contains(">dept-9<"));

    sim.set_filter(0, "q1-2027");
    assert!(sim.list_html.contains("Build time"));
    assert!(!sim.list_html.contains("Pipeline coverage"));
    sim.set_filter(0, "");
    sim.set_filter(1, "owner-2");
    assert!(sim.list_html.contains("Escalations"));
    assert!(!sim.list_html.contains("Pipeline coverage"));
    sim.set_filter(1, "");
    sim.set_filter(2, "team-1");
    assert!(sim.list_html.contains("Handoff"));
    assert!(!sim.list_html.contains("Retention"));
    sim.set_filter(2, "dept-9");
    assert!(sim.list_html.contains("Retention"));
    assert!(!sim.list_html.contains("Build time"));
    sim.set_filter(2, "");
    sim.set_filter(1, "owner-1");
    sim.set_filter(0, "q4-2026");
    assert!(sim.list_html.contains("Pipeline coverage"));
    assert!(!sim.list_html.contains("Build time"));
    assert!(!sim.list_html.contains("Retention"));
    sim.set_filter(1, "");
    sim.set_filter(0, "");
    assert_eq!(sim.rows.len(), 5);
}

#[test]
fn over_narrow_filter_and_empty_payload_say_different_things() {
    let mut sim = ReviewSim::new(false);
    sim.load(false);
    sim.set_filter(1, "owner-2");
    sim.set_filter(0, "q1-2027");
    assert!(sim.list_html.contains("No item matches these filters."));

    let mut empty = ReviewSim::new(false);
    empty.items = Vec::new();
    empty.loaded = true;
    empty.render();
    assert!(empty.list_html.contains("Nothing needs review this week."));
    assert!(!empty.list_html.contains("No item matches these filters."));
}

#[test]
fn filter_survives_reload_after_save_and_update_is_announced() {
    let mut sim = ReviewSim::new(false);
    sim.load(false);
    sim.set_filter(0, "q1-2027");
    sim.load(true);
    assert_eq!(sim.filters[0], "q1-2027");
    assert!(sim.period_html.contains("value=\"q1-2027\" selected"));
    assert_eq!(sim.rows.len(), 1);
    assert!(sim.status_text.contains("Weekly review updated."));
}

#[test]
fn row_routes_review_outcome_fix_run_check_in_open_task_review() {
    let mut sim = ReviewSim::new(false);
    stub_actions(&mut sim);
    sim.load(false);
    sim.open_item("kr-101");
    assert_eq!(sim.outcome.as_deref(), Some("kr-101"));
    assert_eq!(sim.check_in, None);
    sim.open_item("kr-103");
    assert_eq!(
        sim.run,
        Some(("kr-103".into(), "Build time".into()))
    );
    sim.open_item("kr-102");
    assert_eq!(sim.check_in.as_deref(), Some("kr-102"));
    sim.open_item("kr-104");
    assert_eq!(
        sim.link,
        Some(("tasks".into(), "task-104".into()))
    );
    sim.check_in = None;
    sim.open_item("kr-105");
    assert_eq!(sim.check_in.as_deref(), Some("kr-105"));
    let before = (
        sim.outcome.clone(),
        sim.run.clone(),
        sim.check_in.clone(),
        sim.link.clone(),
    );
    sim.open_item("kr-404");
    let after = (
        sim.outcome.clone(),
        sim.run.clone(),
        sim.check_in.clone(),
        sim.link.clone(),
    );
    assert_eq!(before, after);
}

#[test]
fn run_and_task_buttons_deep_link_with_row_identifiers() {
    let mut sim = ReviewSim::new(false);
    stub_actions(&mut sim);
    sim.load(false);
    sim.click_run("run-101");
    assert_eq!(
        sim.run,
        Some(("kr-101".into(), "Pipeline coverage".into()))
    );
    sim.click_task("task-102");
    assert_eq!(
        sim.link,
        Some(("tasks".into(), "task-102".into()))
    );
    sim.click_run("run-404");
    assert_eq!(
        sim.run,
        Some(("kr-101".into(), "Pipeline coverage".into()))
    );
}

#[test]
fn without_outcome_or_runs_falls_back_to_check_in() {
    let mut sim = ReviewSim::new(false);
    sim.load(false);
    sim.has_checkin = true;
    sim.open_item("kr-101");
    assert_eq!(sim.check_in.as_deref(), Some("kr-101"));
    sim.open_item("kr-103");
    assert_eq!(sim.check_in.as_deref(), Some("kr-103"));
    sim.check_in = None;
    sim.click_run("run-101");
    assert_eq!(sim.check_in, None);
}

#[test]
fn arrows_move_roving_tab_stop_and_enter_space_run_row() {
    let mut sim = ReviewSim::new(false);
    stub_actions(&mut sim);
    sim.load(false);
    assert_eq!(sim.rows[0].tab_index, 0);
    assert_eq!(
        sim.rows[1..].iter().map(|r| r.tab_index).collect::<Vec<_>>(),
        vec![-1, -1, -1, -1]
    );
    assert!(sim.keydown(0, "ArrowDown", false));
    assert_eq!(sim.rows[1].tab_index, 0);
    assert!(sim.rows[1].focused);
    assert_eq!(sim.rows[0].tab_index, -1);
    sim.keydown(1, "ArrowUp", false);
    assert!(sim.rows[0].focused);
    assert!(sim.keydown(1, "Enter", false));
    assert_eq!(sim.check_in.as_deref(), Some("kr-102"));
    assert!(sim.keydown(2, " ", false));
    assert_eq!(
        sim.run,
        Some(("kr-103".into(), "Build time".into()))
    );
    sim.check_in = None;
    assert!(!sim.keydown(1, "Enter", true));
    assert_eq!(sim.check_in, None);
}

#[test]
fn scroll_is_saved_before_action_and_restored_on_next_render() {
    let mut sim = ReviewSim::new(false);
    stub_actions(&mut sim);
    sim.load(false);
    sim.scroll_top = 88;
    sim.open_item("kr-102");
    assert_eq!(sim.scroll, 88);
    sim.scroll_top = 0;
    sim.render();
    assert_eq!(sim.scroll_top, 88);
}

#[test]
fn saved_check_in_reloads_only_while_review_view_is_current() {
    let mut sim = ReviewSim::new(false);
    sim.load(false);
    assert_eq!(sim.fetches, 1);
    sim.current_view = "dashboard".into();
    sim.on_saved();
    assert_eq!(sim.fetches, 1);
    sim.current_view = "review".into();
    sim.on_saved();
    assert_eq!(sim.fetches, 2);
    // goals:autotask-updated has the same handler.
    sim.on_saved();
    assert_eq!(sim.fetches, 3);
}

#[test]
fn failed_load_offers_retry_that_reloads_and_clears_error() {
    let mut sim = ReviewSim::new(true);
    sim.load(false);
    assert!(sim.failed);
    assert!(sim.status_text.contains("The review could not be loaded."));
    assert!(sim.status_retry);
    assert_eq!(sim.retry_text, "Retry");
    sim.fetch_fail = false;
    sim.load(false);
    assert!(sim.loaded);
    assert!(sim.list_html.contains("Pipeline coverage"));
    assert_eq!(sim.status_text, "");
    assert!(!sim.status_retry);
}

#[test]
fn review_panel_is_labelled_with_polite_live_status_and_wired_assets() {
    let root = find_root();
    let view_src = read_suite(&root, "goals/modules/17a_review_view.js");
    let goals_html = read_suite(&root, "goals/goals.html");
    let review_src = read_suite(&root, "goals/modules/17_weekly_review.js");
    for id in [
        "goals-review-period",
        "goals-review-owner",
        "goals-review-team",
    ] {
        assert!(view_src.contains(&format!("id=\"{id}\"")));
    }
    must_all(
        &view_src,
        &[
            "role=\"status\"",
            "aria-live=\"polite\"",
            "aria-atomic=\"true\"",
            "data-i18n=\"goals-review-period\"",
            "switchGoalsView(\"review\")",
        ],
        "review panel",
    );
    assert!(goals_html.contains("17_weekly_review.js"));
    assert!(goals_html.contains("goals-review.css"));
    must_all(
        &review_src,
        &[
            "function visibleItems()",
            "function primaryAction(item)",
            "function onKeydown(event)",
            "function saveScroll()",
            "function restoreScroll()",
            "reviewT(\"goals-review-error\", \"The review could not be loaded.\")",
        ],
        "weekly review module",
    );
    // Ensure module list still loads the state utils next to the review.
    assert!(!read_suite(&root, "goals/modules/01_state_utils.js").is_empty());
}

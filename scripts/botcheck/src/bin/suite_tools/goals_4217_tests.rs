//! Offline audit checks for the VP weekly review epic (#4217 / #4218-#4222).
//! These are source-level contracts so the regression stays runnable without a
//! server, database or JavaScript runtime.

use std::fs;
use std::path::PathBuf;

fn read_repo(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative)).unwrap_or_default()
}

#[test]
fn reduction_runs_carry_baseline_and_use_shared_scoring() {
    let run_store = read_repo("botserver/crates/botanalytics/src/goals/run_store.rs");
    assert!(run_store.contains("k.start_value::double precision AS start_value"));
    assert!(run_store.contains("k.scoring_type"));

    let run_state = read_repo("botserver/crates/botanalytics/src/goals/run_state.rs");
    assert!(run_state.contains("super::scoring::key_result_reached("));
    assert!(run_state.contains("self.start_value.unwrap_or(target)"));
    assert!(run_state.contains(".or(run.start_value)"));

    let run_write = read_repo("botserver/crates/botanalytics/src/goals/run_store_write.rs");
    assert!(run_write.contains("run.start_value.unwrap_or(target)"));

    let run_types = read_repo("botserver/src/main_module/routes/goal_runs/types.rs");
    assert!(run_types.contains("key_result_progress_percent(scoring_type, baseline, target, value)"));
    assert!(run_types.contains("completion_is_suspect("));
    assert!(run_types.contains("REVIEW_REASON_SUSPECT_COMPLETION"));

    let scoring = read_repo("botserver/crates/botanalytics/src/goals/scoring.rs");
    assert!(scoring.contains("pub fn key_result_reached("));
    assert!(scoring.contains("pub fn key_result_progress_percent("));
    assert!(scoring.contains("ScoringType::Inverse => interpolated("));
}

#[test]
fn reduction_scoring_cases_and_canonical_run_modes_are_covered() {
    let scoring_tests = read_repo("botserver/crates/botanalytics/src/goals/scoring_tests.rs");
    assert!(scoring_tests.contains("let values = [75.0, 45.0, 30.0, 25.0];"));
    assert!(scoring_tests.contains("let expected_reached = [false, false, true, true];"));
    assert!(scoring_tests.contains("key_result_reached(ScoringType::Binary, 0.0, 1.0, 0.0)"));
    assert!(scoring_tests.contains("key_result_reached(ScoringType::Linear, 0.0, 100.0, 99.999)"));

    let run_state_tests = read_repo("botserver/crates/botanalytics/src/goals/run_state_tests.rs");
    assert!(run_state_tests.contains("a_reduction_goal_keeps_running_until_the_measured_value_reaches_target"));
    assert!(run_state_tests.contains("assert_eq!(lock(&store.checkins).len(), 3"));

    let policy_tests = read_repo("botserver/crates/botanalytics/src/goals/run_policy_tests.rs");
    assert!(policy_tests.contains("persisted_run_modes_require_canonical_labels"));
    assert!(policy_tests.contains("for label in [\"\", \"REAL\", \"DEMO\", \" real \", \" DeMo \", \"demo \", \"future\", \"real-mode\"]"));
    assert!(policy_tests.contains("assert_eq!(RunMode::parse_label(label), None"));
    assert!(!policy_tests.contains('\0'));
}

#[test]
fn review_query_stays_scope_first_bounded_and_never_all_clear_when_partial() {
    let query = read_repo("botserver/crates/botanalytics/src/goals/review_query.rs");
    assert!(query.contains("VISIBILITY_PREDICATE"));
    assert!(query.contains("LIMIT $9"));
    assert!(query.contains("REVIEW_SCAN_LIMIT"));
    assert!(query.contains("load_filter_options("));
    assert!(query.contains("authorized_total"));
    assert!(query.contains("severity(&left.categories)"));

    let review = read_repo("botserver/crates/botanalytics/src/goals/review.rs");
    assert!(review.contains("\"cursor\""));
    assert!(review.contains("\"truncated\""));
    assert!(review.contains("\"complete\""));

    let ui = read_repo("botui/ui/suite/goals/modules/17_weekly_review.js");
    assert!(ui.contains("let reviewLoads = 0;"));
    assert!(ui.contains("if (sequence !== reviewLoads) return;"));
    assert!(ui.contains("loadWeeklyReview({ force: true });"));
    assert!(!ui.contains("if (review.hasMore || review.truncated || Number(review.total || 0) > review.items.length)"));
    assert!(ui.contains("reviewIsIncomplete"));
}

#[test]
fn dashboard_and_objective_reads_share_effective_grade_and_scope() {
    let list = read_repo("botserver/crates/botanalytics/src/goals/list_objectives.rs");
    assert!(list.contains("grade_views_for("));
    assert!(list.contains("status_filter_matches("));
    assert!(list.contains("MAX_LISTED_OBJECTIVES"));

    let dashboard = read_repo("botserver/crates/botanalytics/src/goals/dashboard.rs");
    assert!(dashboard.contains("grade_views_for("));
    assert!(dashboard.contains("summarize_views("));
    assert!(dashboard.contains("objective_visible_in_scope("));

    let model = read_repo("botui/ui/suite/goals/modules/14_hierarchy_model.js");
    assert!(model.contains("function dashboardQuery("));
    assert!(model.contains("owner_id="));
    let boot = read_repo("botui/ui/suite/goals/modules/06_boot.js");
    assert!(boot.contains("sequence !== statsLoads"));
}

#[test]
fn cadence_evaluator_is_shared_by_alerts_digest_and_review() {
    let alerts = read_repo("botserver/crates/botanalytics/src/goals/alerts.rs");
    assert!(alerts.contains("evaluate_cadence(&CadenceInput"));
    assert!(alerts.contains("AlertRuleKind::CheckInOverdue => evaluation.evidence_stale"));
    assert!(!alerts.contains("check_in_due && behind_pace"));

    let digest = read_repo("botserver/crates/botanalytics/src/goals/alerts_digest.rs");
    assert!(digest.contains("evaluate_cadence(&CadenceInput"));
    assert!(digest.contains("rule.objective_id.is_none()"));
    assert!(digest.contains("objectives_by_id.contains_key(&key_result.objective_id)"));

    let eval = read_repo("botserver/crates/botanalytics/src/goals/alerts_eval.rs");
    assert!(eval.contains("okr_objectives::archived_at.is_null()"));
    assert!(eval.contains("active_objectives.contains(&key_result.objective_id)"));

    let review = read_repo("botserver/crates/botanalytics/src/goals/review_query.rs");
    assert!(review.contains("evaluate_cadence(&CadenceInput"));
}

#[test]
fn briefing_and_followup_keep_decision_safety_contracts() {
    let briefing = read_repo("botserver/crates/botanalytics/src/goals/briefing.rs");
    assert!(briefing.contains("first_review"));
    assert!(briefing.contains("record_briefing_once"));
    assert!(briefing.contains("pg_advisory_xact_lock"));
    assert!(briefing.contains("recovery_proposal"));

    let followups = read_repo("botserver/crates/botanalytics/src/goals/followups.rs");
    assert!(followups.contains("preview_confirmation_required"));
    assert!(followups.contains("ON CONFLICT (id) DO NOTHING"));
    assert!(followups.contains("pg_advisory_xact_lock"));
    assert!(followups.contains("entity_links"));

    let rules = read_repo("botserver/crates/botanalytics/src/goals/followup_rules.rs");
    assert!(rules.contains("is_trusted_source"));
    assert!(rules.contains("reading.created_at > completed_at"));

    let ui = read_repo("botui/ui/suite/goals/modules/17c_review_followup.js");
    assert!(ui.contains("data-followup-preview"));
    assert!(ui.contains("data-followup-confirm"));
    assert!(ui.contains("data-followup-reassign"));
}

#[test]
fn departmental_assignment_dedupes_cross_app_work_and_queues_uncovered_hours() {
    let assign = read_repo("botserver/crates/botanalytics/src/goals/growth_plan/assign.rs");
    let availability = read_repo(
        "botserver/crates/botanalytics/src/goals/growth_plan/assign/availability.rs",
    );
    assert!(!assign.is_empty(), "assignment module is readable");
    assert!(!availability.is_empty(), "assignment availability module is readable");

    for needle in [
        "for work_id in [booking.task_id, booking.project_task_id].into_iter().flatten()",
        "aliases.push(format!(\"work:{user}:{week_key}:{work_id}\"));",
        "if booking.locked && !target_group.booking.locked",
        "let booked = booked_project + booked_task;",
        "let availability_known = person.working_hours.is_some();",
        "(working - booked - leave).max(0.0)",
        "bookings_deduplicated: raw_count.saturating_sub(kept_count)",
        "Some(\"availability_unknown\".to_string())",
        "Some(\"inactive\".to_string())",
        "Some(\"out_of_scope\".to_string())",
    ] {
        assert!(
            availability.contains(needle),
            "booking/capacity contract missing {needle:?}"
        );
    }
    assert!(
        !availability.contains("bookings_deduplicated: duplicates"),
        "duplicate count must be per person, not the global total"
    );

    for needle in [
        "item_in_rerun_scope(item, request)",
        "consume_capacity(&mut people, pinned.user_id, hours);",
        "let hours = round_hours(remaining.min(available));",
        "queue: \"manager_unassigned\".to_string()",
        "unknown_availability_and_insufficient_confirmed_capacity",
        "name, hours, item.item_key, available, skills_explanation",
        "Assignment owner: Tasks; due date: plan; completion does not credit revenue.",
        "item.owner_of_assignment = \"Tasks\".to_string();",
        "item.owner_of_due_date = \"Tasks\".to_string();",
        "item.owner_of_completion = \"Tasks\".to_string();",
        "item.completion_credits_revenue = false;",
    ] {
        assert!(assign.contains(needle), "assignment contract missing {needle:?}");
    }
    assert!(
        !assign.contains("let _ = fixed_owner;"),
        "accountable owner must not be discarded"
    );
    assert!(
        assign.contains("item.accountable_owner_id.is_none()"),
        "assigned work receives an accountable owner when missing"
    );
    assert!(
        assign.contains("preserved_department_ids: preserved_departments"),
        "rerun preserves other departments' assignments"
    );
}

#[test]
fn departmental_work_decomposition_links_department_result_and_project_activity() {
    let initiatives =
        read_repo("botserver/crates/botanalytics/src/goals/growth_plan/initiatives.rs");
    assert!(!initiatives.is_empty(), "initiatives module is readable");
    for needle in [
        "pub fn decompose_work_items(",
        "accountable_owner_id:",
        "expected_output: deliverable.expected_output.clone()",
        "acceptance_criteria: deliverable.acceptance_criteria.clone()",
        "required_skills: match initiative.kind.as_str()",
        "effort_hours:",
        "due_date:",
        "predecessor_keys:",
        "predecessor_task_ids:",
        "unit_id,",
        "key_result_key,",
        "project_activity_key:",
        "standalone_allowed: initiative.kind == \"simple_task\"",
        "linked_project_task_id:",
        "make_task_consent: false,",
        "autotask_consent: false,",
        "outreach_consent: false,",
    ] {
        assert!(
            initiatives.contains(needle),
            "work decomposition contract missing {needle:?}"
        );
    }
    assert!(
        initiatives.contains("initiative.kind == \"simple_task\""),
        "stand-alone actions must not require a project"
    );
}

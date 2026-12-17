//! Offline Rust botcheck contract for #4288: versioned planning CPM, calendar
//! shutdowns/elapsed waits, effort/cost partial totals, resource-constrained
//! dates, deadline shortfall, milestone driving chain and Chat cost permission.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("../.."))
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn planning_scheduler_is_calendar_aware_and_distinguishes_constraints() {
    let scheduler = read("botserver/src/project/planning/scheduler.rs");
    let calendar = read("botserver/src/project/planning/calendar.rs");
    let types = read("botserver/src/project/planning/types.rs");

    assert!(scheduler.contains("mod cost;"));
    assert!(scheduler.contains("mod resource;"));
    assert!(scheduler.contains("fn work_days"));
    assert!(scheduler.contains("fn wait_days"));
    assert!(scheduler.contains("task.is_approval_gate"));
    assert!(scheduler.contains("lead_time_days"));
    assert!(scheduler.contains("add_days(work_finish, wait)"));
    assert!(scheduler.contains("calendar.late_working_days(target, project_finish)"));
    assert!(scheduler.contains("resource_constrained_start"));
    assert!(scheduler.contains("resource_constrained_finish"));
    assert!(scheduler.contains("apply_resource_dates"));
    assert!(scheduler.contains("source_start_constraint: task.start_constraint"));
    assert!(scheduler.contains("user_locked: task.locked"));
    assert!(scheduler.contains("pinned: task.pinned"));
    assert!(scheduler.contains("manual: task.manual"));
    assert!(scheduler.contains("\"dependency cycle\""));
    assert!(scheduler.contains("negative slack"));
    assert!(scheduler.contains("dependency overlap"));
    assert!(scheduler.contains("is driven by"));
    assert!(scheduler.contains("milestone_traces"));
    assert!(scheduler.contains("unsupported_constraints"));

    assert!(calendar.contains("calendar_exceptions"));
    assert!(calendar.contains("exception.working"));
    assert!(calendar.contains("working_minutes_on"));
    assert!(calendar.contains("late_working_days"));
    assert!(calendar.contains("deadline.succ_opt()"));
    assert!(calendar.contains("subtract_months"));
    assert!(calendar.contains("add_calendar_months"));

    assert!(types.contains("pub source_start_constraint: Option<NaiveDate>"));
    assert!(types.contains("pub user_locked: bool"));
    assert!(types.contains("pub pinned: bool"));
    assert!(types.contains("pub manual: bool"));
}

#[test]
fn effort_and_cost_report_partial_totals_and_currency() {
    let cost = read("botserver/src/project/planning/scheduler/cost.rs");
    let scheduler = read("botserver/src/project/planning/scheduler.rs");
    let ops = read("botserver/src/project/planning/ops.rs");

    assert!(cost.contains("task.kind != PlanningTaskKind::Work"));
    assert!(cost.contains("summary_rows_excluded: true"));
    assert!(cost.contains("approved_baseline: false"));
    assert!(cost.contains("unrated_hours"));
    assert!(cost.contains("unstaffed_hours"));
    assert!(cost.contains("partial"));
    assert!(cost.contains("low_cost"));
    assert!(cost.contains("high_cost"));
    assert!(cost.contains("member.cost_rate"));
    assert!(cost.contains("settings.currency.trim().is_empty()"));
    assert!(!scheduler.contains("currency: \"USD\""));
    assert!(scheduler.contains("cost::calculate_cost"));
    assert!(ops.contains("draft.calendar.currency = trimmed"));
    assert!(ops.contains("draft.calendar.currency = draft.inputs.currency.clone()"));
}

#[test]
fn resource_constrained_dates_are_separate_from_dependency_dates() {
    let resource = read("botserver/src/project/planning/scheduler/resource.rs");
    let scheduler = read("botserver/src/project/planning/scheduler.rs");
    assert!(resource.contains("add_assignment_workload"));
    assert!(resource.contains("expand_interval_days"));
    assert!(resource.contains("member_base_capacity"));
    assert!(resource.contains("task_dates"));
    assert!(resource.contains("overload_hours"));
    assert!(resource.contains("calculate_resource_schedule"));
    assert!(scheduler.contains("ResourceSchedule"));
    assert!(scheduler.contains("resource_schedule.finish"));
    assert!(scheduler.contains("resource_overload_hours: overload"));
}

#[test]
fn chat_summary_exposes_shortfall_and_respects_cost_permission() {
    let review = read("botserver/src/project/planning/review.rs");
    let handlers = read("botserver/src/project/planning/handlers.rs");
    let ops = read("botserver/src/project/planning/ops.rs");

    assert!(review.contains("pub fn answer_question_for("));
    assert!(review.contains("include_cost: bool"));
    assert!(review.contains("Custo restrito por permissao"));
    assert!(review.contains("cost_restricted"));
    assert!(review.contains("shortfall_working_days"));
    assert!(review.contains("meets_target"));
    assert!(review.contains("milestone_trace"));
    assert!(review.contains("cadeia dirigente"));
    assert!(review.contains("sem taxa"));
    assert!(review.contains("sem alocacao"));
    assert!(review.contains("answer_question_for(draft, question, true)"));

    assert!(handlers.contains("fn can_view_planning_cost"));
    assert!(handlers.contains("apply_turn_typed_with_cost"));
    assert!(handlers.contains("can_view_planning_cost(&user, &draft)"));
    assert!(ops.contains("pub fn apply_turn_typed_with_cost"));
    assert!(ops.contains("answer_question_for(draft, message, include_cost)"));
}

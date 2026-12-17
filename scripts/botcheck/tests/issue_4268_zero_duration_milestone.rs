//! #4268 — zero-duration milestones are gates at the predecessor's finish
//! instant: no working day is added in Rust or the browser scheduler, marked
//! milestones with explicit positive duration keep it, rendering keeps a
//! visible diamond, and XML/MPP exchange preserves exact gate instants.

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
fn zero_duration_milestones_do_not_add_a_working_day() {
    let schedule = read("botserver/crates/botproject/src/analysis/schedule.rs");
    let constraints = read("botserver/crates/botproject/src/analysis/schedule/constraints.rs");
    let engine = read("botserver/crates/botproject/src/analysis/schedule/engine.rs");
    let js = read("botui/ui/suite/project/project-schedule.js");
    let rust_tests = read("botserver/crates/botproject/src/analysis/milestone_schedule_tests.rs");

    // Rust CPM: zero-day span, zero-span gate placement, positive marked
    // milestone duration preserved, forward/backward/float all use the same
    // helpers.
    assert!(schedule.contains("pub(super) fn duration_days(task: &ProjectTask) -> u32"));
    assert!(schedule.contains("if task.duration_days > 0"));
    assert!(schedule.contains("if task.is_milestone || matches!(task.task_type, TaskType::Milestone) {\n        return 0;\n    }"));
    assert!(schedule.contains("pub(super) fn finish_offset(duration: u32) -> i64"));
    assert!(schedule.contains("duration.saturating_sub(1)"));
    assert!(schedule.contains("pub(super) fn fs_start_offset(successor_duration: u32) -> i64"));
    assert!(schedule.contains("successor_duration > 0"));
    assert!(schedule.contains("fs_start_offset(succ_duration) + edge.lag"));
    assert!(schedule.contains("-(fs_start_offset(succ_duration) + edge.lag)"));
    assert!(schedule.contains("fs_start_offset(succ.duration) + edge.lag"));
    assert!(constraints.contains("finish_offset(duration)"));
    assert!(engine.contains("finish_offset(dates.duration)"));
    assert!(engine.contains("finish_offset(chosen.duration)"));
    assert!(engine.contains("total_float_days: total_float"));

    // Browser scheduler: same span/gate rules, working-time minutes inherited
    // for mid-shift gates, shifted tasks snap to the first working window.
    assert!(js.contains("function finishOffset(duration)"));
    assert!(js.contains("function fsStartOffset(successorDuration)"));
    assert!(js.contains("return duration > 0 ? 1 : 0;"));
    assert!(js.contains("if (isMilestone(task)) return 0;"));
    assert!(!js.contains("if (isMilestone(task)) return 1;"));
    assert!(js.contains("fsStartOffset(succDuration) + edge.lag"));
    assert!(js.contains("-(fsStartOffset(succDuration) + edge.lag)"));
    assert!(js.contains("-(fsStartOffset(succ.duration) + edge.lag)"));
    assert!(js.contains("function workingDayStartMinute(calendar, day)"));
    assert!(js.contains("function exactFinishAt(calendar, task, startDay, startMinute, options)"));
    assert!(js.contains("if (dates.duration === 0)"));
    assert!(js.contains("inheritedStartMinute = pred.finishMinute;"));

    // Regression fixtures cover the reported Friday gate, consecutive gates
    // with a Monday holiday, positive marked milestones, link types/lag, and
    // the backward pass float/critical indicators.
    for needle in [
        "zero_duration_milestone_adds_no_working_day_to_the_critical_path",
        "consecutive_zero_gates_and_a_monday_holiday_add_no_work",
        "explicit_positive_duration_on_a_marked_milestone_is_preserved",
        "zero_milestone_link_types_and_signed_lag_share_working_time",
        "zero_milestone_backward_pass_keeps_late_dates_and_float_aligned",
    ] {
        assert!(rust_tests.contains(needle), "missing Rust fixture {needle}");
    }
}

#[test]
fn milestone_exchange_and_rendering_keep_gate_instants_and_visible_diamond() {
    let create = read("botserver/crates/botproject/src/handlers/forbidden.rs");
    let update = read("botserver/crates/botproject/src/handlers/get_timeline.rs");
    let mpp = read("botserver/crates/botproject/src/import/mpp_plan.rs");
    let gantt = read("botui/ui/suite/project/project-gantt.js");
    let css = read("botui/ui/suite/project/project-layout.css");

    // API create/update: zero-duration milestones store zero working minutes
    // and the exact gate instant; positive marked durations are preserved.
    assert!(create.contains("let is_milestone = req.is_milestone.unwrap_or(false);"));
    assert!(create.contains("if is_milestone && duration_days == 0 {\n            0\n        } else {"));
    let milestone_flag = update
        .find("if let Some(is_milestone) = req.is_milestone")
        .unwrap_or_else(|| panic!("update_task must apply the milestone flag"));
    let recompute = update
        .find("if recompute_finish {")
        .unwrap_or_else(|| panic!("update_task recompute block"));
    assert!(
        milestone_flag < recompute,
        "milestone flag must be applied before finish recomputation"
    );
    assert!(update.contains("task.duration_working_minutes = Some(0);"));

    // MPP reader preserves exact task timestamps and explicit zero minutes
    // through save/reopen/export; XML already keeps them.
    assert!(mpp.contains("project_start_datetime: plan.properties.start,"));
    assert!(mpp.contains("None if is_milestone => Some(0),"));
    assert!(mpp.contains("start_datetime: source.start,"));
    assert!(mpp.contains("end_datetime: source.finish,"));

    // The Gantt renderer still draws a minimum-width diamond for milestones,
    // independent of the zero-day scheduling span.
    assert!(gantt.contains("class=\"gantt-milestone"));
    assert!(css.contains(".gantt-milestone {"));
    assert!(css.contains("border-left: 9px solid transparent;"));
    assert!(css.contains("border-right: 9px solid transparent;"));
}

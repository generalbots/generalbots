//! Offline Rust botcheck contract for #4276: task-mode/constraint scheduling,
//! forward/backward passes, negative float, blocker states, import/export and
//! the shared Task Inspector.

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
fn server_schedule_has_both_passes_constraints_actuals_and_traces() {
    let schedule = read("botserver/crates/botproject/src/analysis/schedule.rs");
    let engine = read("botserver/crates/botproject/src/analysis/schedule/engine.rs");
    let constraints = read("botserver/crates/botproject/src/analysis/schedule/constraints.rs");
    let blockers = read("botserver/crates/botproject/src/analysis/schedule/blockers.rs");
    let types = read("botserver/crates/botproject/src/types.rs");

    for needle in [
        "TaskConstraintType",
        "AsLateAsPossible",
        "StartNoEarlierThan",
        "FinishNoLaterThan",
        "MustStartOn",
        "MustFinishOn",
        "ScheduleDirection",
        "build_schedule_with_finish",
        "NEGATIVE_FLOAT",
        "DEPENDENCY_CYCLE",
    ] {
        let haystack = format!("{schedule}\n{engine}\n{constraints}");
        assert!(
            haystack.contains(needle) || types.contains(needle),
            "server scheduler missing {needle}"
        );
    }
    assert!(constraints.contains("pub(super) fn initial_dates"));
    assert!(constraints.contains("is_completed(task)"));
    assert!(constraints.contains("TaskMode::Manual"));
    assert!(constraints.contains("DEADLINE_MISSED"));
    assert!(constraints.contains("MANUAL_WITH_CONSTRAINT"));
    assert!(constraints.contains("MANUAL_WITH_LINK"));
    assert!(engine.contains("signed_working_gap"));
    assert!(engine.contains("total_float_days: total_float"));
    assert!(!engine.contains("total_float_days: total_float\n                    .max(0)"));
    assert!(blockers.contains("\"satisfied\""));
    assert!(blockers.contains("\"blocking\""));
    assert!(blockers.contains("predecessor-started"));
    assert!(blockers.contains("predecessor-not-finished"));
    assert!(schedule.contains("conflicts: schedule.conflicts"));
    assert!(schedule.contains("blockers: schedule.blockers"));
    assert!(!engine.contains(".unwrap()"));
    assert!(!engine.contains(".expect("));
}

#[test]
fn exchange_round_trips_mode_constraint_date_deadline_and_direction() {
    let export = read("botserver/crates/botproject/src/export.rs");
    let import_mod = read("botserver/crates/botproject/src/import/mod.rs");
    let xml = read("botserver/crates/botproject/src/import/import_ms_project_xml.rs");
    let json = read("botserver/crates/botproject/src/import/import_ms_project_mpp.rs");
    let handler = read("botserver/crates/botproject/src/handlers/forbidden.rs");
    let types = read("botserver/crates/botproject/src/types.rs");

    for needle in [
        "ScheduleFromStart",
        "ConstraintType",
        "ConstraintDate",
        "Deadline",
        "<Manual>",
        "task_mode",
        "constraint_type",
        "constraint_date",
    ] {
        assert!(export.contains(needle), "export missing {needle}");
    }
    assert!(import_mod.contains("schedule_from_start"));
    assert!(xml.contains("ScheduleDirection::Backward"));
    assert!(xml.contains("SCHEDULE_COMBINATION_UNSUPPORTED"));
    assert!(xml.contains("TaskConstraintType::MustStartOn"));
    assert!(json.contains("constraint_date"));
    assert!(json.contains("constraint_type"));
    assert!(handler.contains("project.settings.schedule_direction = direction"));
    assert!(types.contains("pub schedule_direction: Option<ScheduleDirection>"));
}

#[test]
fn browser_schedule_constraints_direction_blockers_and_negative_float() {
    let schedule = read("botui/ui/suite/project/project-schedule.js");
    let panel = read("botui/ui/suite/project/project-status-panel.js");
    let gantt = read("botui/ui/suite/project/project-gantt.js");
    let inspector = read("botui/ui/suite/project/project-task-inspector.js");
    let html = read("botui/ui/suite/project/project.html");
    let state = read("botui/ui/suite/project/project-state_a.js");

    for needle in [
        "function initialEarly(task)",
        "as_late_as_possible",
        "must_start_on",
        "must_finish_on",
        "start_no_later_than",
        "finish_no_later_than",
        "project_finish",
        "schedule_direction",
        "hasStarted(task)",
        "isCompleted(task)",
        "PROJECT_FINISH_CONFLICT",
        "NEGATIVE_FLOAT",
        "DEPENDENCY_CYCLE",
        "MANUAL_WITH_CONSTRAINT",
        "MANUAL_WITH_LINK",
        "blockers: blockers",
        "negativeFloat: totalFloat < 0",
        "totalFloat <= 0",
    ] {
        assert!(schedule.contains(needle), "browser scheduler missing {needle}");
    }
    assert!(panel.contains("function inspectTask("));
    assert!(panel.contains("drivingPredecessor"));
    assert!(panel.contains("downstreamMilestones"));
    assert!(panel.contains("calendarName"));
    assert!(panel.contains("remainingFloat"));
    assert!(inspector.contains("project-conflict-cycle"));
    assert!(gantt.contains("schedule_direction"));
    assert!(gantt.contains("project_finish"));
    assert!(inspector.contains("function showTaskInspector("));
    assert!(inspector.contains("function saveTaskScheduling("));
    assert!(inspector.contains("function previewTaskScheduleRules("));
    assert!(inspector.contains("project-schedule-rules-ack"));
    assert!(inspector.contains("ProjectStatusPanel"));
    assert!(html.contains("id=\"project-task-inspector-btn\""));
    assert!(html.contains("data-i18n=\"project-task-inspector\""));
    assert!(html.contains("id=\"project-schedule-direction\""));
    assert!(html.contains("project-task-inspector.js"));
    assert!(state.contains("window.taskScheduleMarkup(task)"));
    assert!(state.contains("showTaskInspector("));
    assert!(!schedule.contains(".unwrap("));
    assert!(!inspector.contains(".unwrap("));
}

#[test]
fn inspector_and_scheduling_labels_exist_in_every_locale() {
    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in [
            "project-schedule-direction",
            "project-schedule-direction-forward",
            "project-schedule-direction-backward",
            "project-task-inspector",
            "project-task-scheduling",
            "project-task-constraint",
            "project-task-constraint-date",
            "project-task-deadline",
            "project-task-scheduling-save",
            "project-schedule-rules-ack",
            "project-schedule-rules-confirm",
            "project-constraint-asap",
            "project-constraint-alap",
            "project-constraint-snet",
            "project-constraint-snlt",
            "project-constraint-fnet",
            "project-constraint-fnlt",
            "project-constraint-mso",
            "project-constraint-mfo",
            "project-dependency-state-upcoming",
            "project-dependency-state-satisfied",
            "project-dependency-state-blocking",
            "project-conflict-cycle",
            "project-conflict-negative-float",
            "project-inspector-driving-predecessor",
            "project-inspector-restriction",
            "project-inspector-calendar",
            "project-inspector-remaining-float",
            "project-inspector-downstream-milestones",
            "project-inspector-conflicts",
        ] {
            assert!(
                catalog.contains(&format!("{key} =")),
                "{locale} missing {key}"
            );
        }
    }
}

#[test]
fn rust_unit_fixtures_cover_truth_set_scenarios() {
    let tests = read("botserver/crates/botproject/src/analysis/schedule_tests.rs");
    for needle in [
        "predecessors_pull_forward_auto_successors_and_snet_stays",
        "manual_and_completed_dates_are_preserved",
        "negative_float_deadline_and_must_constraint_conflicts_are_reported",
        "backward_direction_schedules_from_the_project_finish",
        "blockers_distinguish_upcoming_satisfied_and_blocking_links",
        "cycle_conflict_has_a_trace_to_the_conflicting_tasks",
        "microsoft_project_truth_set_dates_float_and_critical_path",
    ] {
        assert!(tests.contains(needle), "missing unit fixture {needle}");
    }
    let export_tests = read("botserver/crates/botproject/src/export_tests.rs");
    assert!(export_tests.contains(
        "xml_and_json_round_trip_task_mode_constraints_deadline_and_direction"
    ));
}

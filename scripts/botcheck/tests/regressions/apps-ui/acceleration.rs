//! Offline Rust botcheck contract for #4293: earlier-delivery simulation
//! without hiring or changing the approved plan.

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
fn simulator_is_pure_bounded_and_reuses_schedule_calendar() {
    let api = read("botserver/crates/botproject/src/acceleration.rs");
    let engine = read("botserver/crates/botproject/src/acceleration/engine.rs");
    let months = read("botserver/crates/botproject/src/acceleration/months.rs");
    let planner = read("botserver/crates/botproject/src/acceleration/planner.rs");
    let types = read("botserver/crates/botproject/src/acceleration/types.rs");

    assert!(months.contains("pub fn subtract_calendar_months"));
    assert!(months.contains("date.day().min(last_day_of_month"));
    assert!(months.contains("pred_opt()"));
    assert!(months.contains("month-end rule"));

    assert!(api.contains("pub fn simulate_acceleration"));
    assert!(api.contains("tasks: &[ProjectTask]"));
    assert!(api.contains("resources: &[Resource]"));
    assert!(api.contains("assignments: &[ResourceAssignment]"));
    assert!(api.contains("AccelerationError::StaleRevision"));
    assert!(api.contains("request.base_revision"));
    assert!(api.contains("approval_required: true"));
    assert!(api.contains("proposed_change: false"));
    assert!(api.contains("why_not_earlier"));
    assert!(api.contains("controlling_activities"));
    assert!(api.contains("gap_working_days"));
    assert!(api.contains("gap_months"));
    assert!(api.contains("month_end_rule"));
    assert!(!api.contains("update_task("));
    assert!(!api.contains("update_project("));

    assert!(engine.contains("build_schedule_with_finish"));
    assert!(engine.contains("is_working_day"));
    assert!(engine.contains("working_duration_days"));
    assert!(engine.contains("resource_fraction"));
    assert!(engine.contains("extend_for_overload"));
    assert!(planner.contains("reallocate_staff"));
    assert!(planner.contains("resequence_independent_work"));
    assert!(planner.contains("serial_chain"));
    assert!(planner.contains("resource_overload"));
    assert!(planner.contains("Stale actuals"));
    assert!(planner.contains("Calendar shutdowns"));
    assert!(types.contains("baseline_slot"));
    assert!(types.contains("pinned_task_ids"));
    assert!(types.contains("rejected_candidate_ids"));
    assert!(types.contains("roster_increase"));
    assert!(types.contains("new_commitments"));
    assert!(types.contains("cost_delta"));
    assert!(types.contains("peak_load"));
    assert!(types.contains("goal_milestones"));
    assert!(types.contains("residual_risks"));
    assert!(types.contains("assumptions"));
    assert!(types.contains("task_updates"));
    assert!(types.contains("assignment_updates"));

    for source in [&api, &engine, &months, &planner, &types] {
        assert!(!source.contains(".unwrap("));
        assert!(!source.contains(".expect("));
        assert!(!source.contains("panic!("));
        assert!(!source.contains("#[allow"));
    }
}

#[test]
fn legal_alternatives_preserve_roster_scope_and_approval_gate() {
    let api = read("botserver/crates/botproject/src/acceleration.rs");
    let planner = read("botserver/crates/botproject/src/acceleration/planner.rs");
    let handler = read("botserver/crates/botproject/src/handlers/acceleration.rs");
    let service = read("botserver/crates/botproject/src/service/acceleration.rs");
    let lib = read("botserver/crates/botproject/src/lib.rs");

    assert!(api.contains("reallocate-staff"));
    assert!(api.contains("resequence-independent"));
    assert!(api.contains("combined-alternative"));
    assert!(api.contains("no overtime"));
    assert!(api.contains("no headcount increase"));
    assert!(api.contains("Actuals and completed work are preserved"));
    assert!(api.contains("approved scope are unchanged"));
    assert!(planner.contains("candidate.resource_type != ResourceType::Work"));
    assert!(planner.contains("max_units <= 0.0"));
    assert!(planner.contains("pinned.contains(&task.id)"));
    assert!(handler.contains("approved: bool"));
    assert!(handler.contains("explicit approval"));
    assert!(handler.contains("apply_acceleration_durable"));
    assert!(handler.contains("revision_conflict"));
    assert!(service.contains("baselines, actuals and approved scope are preserved"));
    assert!(service.contains("percent_complete >= 100"));
    assert!(service.contains("actual_start.is_some()"));
    assert!(service.contains("actual_finish.is_some()"));
    assert!(service.contains("actual_work.is_empty()"));
    assert!(lib.contains("\"/projects/:project_id/accelerate\""));
    assert!(lib.contains("\"/api/projects/:project_id/accelerate\""));
    assert!(lib.contains("\"/projects/:project_id/accelerate/approve\""));
    assert!(lib.contains("\"/api/projects/:project_id/accelerate/approve\""));
}

#[test]
fn frontend_panel_and_locale_catalogs_cover_acceleration() {
    let html = read("botui/ui/suite/project/project.html");
    let js = read("botui/ui/suite/project/project-acceleration.js");

    assert!(html.contains("id=\"project-accelerate-btn\""));
    assert!(html.contains("id=\"project-accelerate-months\""));
    assert!(html.contains("id=\"project-acceleration-panel\""));
    assert!(html.contains("project-acceleration.js"));
    assert!(js.contains("subtractCalendarMonths"));
    assert!(js.contains("previewMove"));
    assert!(js.contains("/accelerate"));
    assert!(js.contains("/accelerate/approve"));
    assert!(js.contains("Compare in Tracking Gantt"));
    assert!(js.contains("Why not earlier?"));
    assert!(js.contains("Reject all alternatives"));
    assert!(js.contains("Approve selected revision"));
    assert!(js.contains("pinned_task_ids"));
    assert!(js.contains("rejected_candidate_ids"));
    assert!(!js.contains(".unwrap("));

    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in [
            "project-accelerate-action",
            "project-accelerate-title",
            "project-accelerate-requested",
            "project-accelerate-baseline",
            "project-accelerate-why",
            "project-accelerate-approve",
            "project-accelerate-reject-all",
            "project-accelerate-roster",
            "project-accelerate-goals",
        ] {
            assert!(
                catalog.contains(&format!("{key} =")),
                "{locale} missing {key}"
            );
        }
    }
}

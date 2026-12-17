//! Offline Rust botcheck contract for #4291: review the generated Project
//! plan draft, bind approval to its revision/project/source/availability, and
//! publish project, tasks, links and assignments idempotently exactly once.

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
fn publish_is_durable_idempotent_and_checks_revision_bindings() {
    let publish = read("botserver/src/project/planning/publish.rs");
    let build = read("botserver/src/project/planning/publish_build.rs");
    let durable = read("botserver/crates/botproject/src/service/durable.rs");

    assert!(publish.contains("import_data_durable"));
    assert!(build.contains("import_data_durable"));
    assert!(!publish.contains("import_data("));
    assert!(!publish.contains("delete_task("));
    assert!(publish.contains("source_revision_changed"));
    assert!(publish.contains("availability_snapshot_id"));
    assert!(publish.contains("availability_snapshot_changed"));
    assert!(publish.contains("active_project_changed"));
    assert!(publish.contains("validate_wbs"));
    assert!(publish.contains("capacity_changed"));
    assert!(publish.contains("stale_roster"));
    assert!(publish.contains("PublishAuthority"));
    assert!(publish.contains("can_send_external"));
    assert!(build.contains("import_key = Some(operation_key)"));
    assert!(publish.contains("source_plan_id"));
    assert!(build.contains("source_plan_id"));
    assert!(build.contains("no gate accepted, KPI changed or approved target replaced"));
    assert!(!publish.contains(".unwrap()"));
    assert!(!publish.contains(".expect("));
    assert!(!build.contains(".unwrap()"));
    assert!(!build.contains(".expect("));

    assert!(durable.contains("old_task_ids"));
    assert!(durable.contains("maps.1.retain(|_, task| task.project_id != project_id)"));
    assert!(durable.contains("maps.2.retain(|_, resource| resource.project_id != project_id)"));
    assert!(durable.contains("import_key.as_deref() == Some(key)"));
}

#[test]
fn publish_handlers_scope_receipts_and_separate_external_authorization() {
    let handlers = read("botserver/src/project/planning/handlers.rs");
    let preview = read("botserver/src/project/planning/publish_preview.rs");
    let ops = read("botserver/src/project/planning/ops.rs");

    assert!(handlers.contains("idempotency_key_reused"));
    assert!(handlers.contains("PublishError::Storage"));
    assert!(handlers.contains("Permission::SendMessages"));
    assert!(handlers.contains("external_communications"));
    assert!(handlers.contains("publish-preview"));
    assert!(handlers.contains("preview_planning_publish"));
    assert!(handlers.contains("retry_publish_downstream"));
    assert!(handlers.contains("already_published"));
    assert!(preview.contains("goals_links"));
    assert!(preview.contains("notifications"));
    assert!(preview.contains("conflicts"));
    assert!(preview.contains("gate_accepted"));
    assert!(preview.contains("kpi_changed"));
    assert!(preview.contains("approved_target_replaced"));
    assert!(ops.contains("pinned_task_ids"));
    assert!(ops.contains("rerun_task_ids"));
}

#[test]
fn review_screen_has_gantt_resource_usage_and_approval_binding() {
    let html = read("botui/ui/suite/project/project.html");
    let view = read("botui/ui/suite/project/project-planning-review.js");
    let api = read("botui/ui/suite/project/project-planning-review-api.js");
    let events = read("botui/ui/suite/project/project-planning-review-events.js");
    let render = read("botui/ui/suite/project/project-planning-review-render.js");
    let css = read("botui/ui/suite/project/project-planning-review.css");

    assert!(html.contains("id=\"project-planning-review-btn\""));
    assert!(html.contains("id=\"project-planning-review\""));
    assert!(html.contains("/suite/project/project-planning-review.js"));
    assert!(html.contains("/suite/project/project-planning-review.css"));

    for source in [&view, &api, &events, &render] {
        assert!(source.contains("ProjectPlanning"));
        assert!(!source.contains("localStorage"));
        assert!(source.lines().count() <= 450, "planning review script is over 450 lines");
    }
    assert!(api.contains("/publish-preview"));
    assert!(view.contains("idempotency_key"));
    assert!(view.contains("availability_snapshot_id"));
    assert!(view.contains("source_revision"));
    assert!(view.contains("selected_goal_milestones"));
    assert!(view.contains("notify_recipients"));
    assert!(view.contains("confirm_external_communication"));
    assert!(view.contains("rerun_task_ids"));
    assert!(view.contains("reviewedChanged"));
    assert!(render.contains("project-planning-gantt"));
    assert!(render.contains("project-planning-resource-usage"));
    assert!(render.contains("project-planning-change-summary"));
    assert!(render.contains("project-planning-approve-publish"));
    assert!(render.contains("project-planning-confirm-review"));
    assert!(render.contains("project-planning-export"));
    assert!(render.contains("data-planning-edit"));
    assert!(render.contains("data-planning-goal-check"));
    assert!(render.contains("export_capabilities"));
    assert!(css.contains("--id-"));
    assert!(!css.contains("color: #"));
}

#[test]
fn all_locales_carry_the_planning_review_strings() {
    let required = [
        "project-planning-open",
        "project-planning-title",
        "project-planning-gantt",
        "project-planning-resource-usage",
        "project-planning-change-summary",
        "project-planning-approve-publish",
        "project-planning-binding",
        "project-planning-conflicts",
        "project-planning-confirm-external",
        "project-planning-retry-downstream",
        "project-planning-export",
    ];
    for locale in [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ] {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in required {
            assert!(catalog.contains(&format!("{key} =")), "{locale} missing {key}");
        }
    }
    let pt = read("botlib/locales/pt-BR/ui-apps-runtime.ftl");
    assert!(pt.contains("project-planning-approve-publish = Aprovar e publicar"));
}

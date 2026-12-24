//! Offline Rust botcheck contract for #4287: plain-language Project planning
//! intake, typed draft routing, localized suggestions/UI and read-only/manual
//! paths. No JS/Node test files are created for this issue.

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
fn brief_extracts_portuguese_and_english_planning_inputs() {
    let brief = read("botserver/src/project/planning/brief.rs");

    assert!(brief.contains("pub fn parse_brief(text: &str) -> BriefAnalysis"));
    assert!(brief.contains("\"trinta e seis\""));
    assert!(brief.contains("\"thirty-six\""));
    assert!(brief.contains("extract_start_and_finish"));
    assert!(brief.contains("target_finish,"));
    assert!(brief.contains("headcount_ceiling: headcount"));
    assert!(brief.contains("horizon_months,"));
    assert!(brief.contains("site_calendar"));
    assert!(brief.contains("budget"));
    assert!(brief.contains("roster_supplied"));

    assert!(brief.contains("\"quem esta sobrecarregado\""));
    assert!(brief.contains("\"who is overloaded\""));
    assert!(brief.contains("\"explique o atraso\""));
    assert!(brief.contains("\"explain the delay\""));
    assert!(brief.contains("\"compare the revised deadline\""));
    assert!(brief.contains("\"compare o prazo revisado\""));
    assert!(brief.contains("\"aloque\""));
    assert!(brief.contains("\"alocar\""));
    assert!(brief.contains("pub fn parse_operation_name"));
    assert!(brief.contains("pub fn operation_name"));
    assert!(brief.contains("ReadOnlyQuestion"));
    assert!(brief.contains("AllocateRoster"));
    assert!(brief.contains("SimulateEarlier"));
    assert!(brief.contains("pub fn missing_questions"));

    let questions = brief.split("pub fn missing_questions").nth(1).unwrap_or("");
    assert!(!questions.contains("field: \"roster\""), "roster is an assumption, not an outcome-changing question");
    assert!(questions.contains("changes_outcome: true"));
    assert!(brief.contains("default_relative_start"));
    assert!(brief.contains("operation_name"));
    let ops = read("botserver/src/project/planning/ops.rs");
    assert!(ops.contains("meses relativos a aprovacao"));
    assert!(ops.contains("atribuicoes nominais indisponiveis"));
}

#[test]
fn planning_handlers_keep_questions_read_only_and_preserve_manual_brief() {
    let handlers = read("botserver/src/project/planning/handlers.rs");
    assert!(handlers.contains("fn require_writer"));
    assert!(handlers.contains("fn manual_path_error"));
    assert!(handlers.contains("\"manual_path\": true"));
    assert!(handlers.contains("\"brief\": brief"));
    assert!(handlers.contains("viewer_read_only"));
    assert!(handlers.contains("automation_disabled"));
    assert!(handlers.contains("project_binding_mismatch"));
    assert!(handlers.contains("read_only"));
    assert!(handlers.contains("draft_id is required for read-only planning questions"));
    assert!(handlers.contains("pub draft_id: Uuid"));
    assert!(handlers.contains("apply_turn_typed"));
    assert!(handlers.contains("if answer.as_ref().is_some_and(|value| value.read_only)"));
    assert!(handlers.contains("validate_active_project"));
    assert!(handlers.contains("\"/api/project-planning/turn\""));
    assert!(handlers.contains("\"/api/project-planning/drafts/:draft_id/question\""));
    assert!(handlers.contains("\"/api/project-planning/drafts/:draft_id\""));
    assert!(!handlers.contains(".unwrap()"));
    assert!(!handlers.contains(".expect("));
    assert!(!handlers.contains("#[allow("));

    let types = read("botserver/src/project/planning/types.rs");
    assert!(types.contains("pub operation: Option<String>"));
    assert!(types.contains("pub active_project_id: Option<Uuid>"));
    assert!(types.contains("pub project_id: Option<Uuid>"));
    assert!(types.contains("pub site_calendar: Option<String>"));

    let ops = read("botserver/src/project/planning/ops.rs");
    assert!(ops.contains("pub fn apply_turn_typed"));
    assert!(ops.contains("parse_operation_name"));
    assert!(ops.contains("request.site_calendar"));
    assert!(!ops.contains(".unwrap()"));
    assert!(!ops.contains(".expect("));

    let review = read("botserver/src/project/planning/review.rs");
    assert!(review.contains("read_only"));
    assert!(review.contains("shortfall_working_days"));
    assert!(review.contains("revised deadline"));
    assert!(review.contains("atras"));
}

#[test]
fn command_catalog_routes_planning_to_a_typed_draft_and_deep_link() {
    let catalog = read("botserver/src/apps/commands/deep_link_params_for_app.rs");
    let ops = read("botserver/src/apps/commands/app_commands_extra/table/project_planning_ops.rs");
    assert!(ops.contains("\"project.planning.draft\""));
    assert!(ops.contains("\"project.planning.question\""));
    assert!(ops.contains("Some(\"app://project?draft_id={draft_id?}\")"));
    assert!(ops.contains("Some(\"app://project?draft_id={draft_id}\")"));
    assert!(ops.contains("Never changes the draft revision"));
    assert!(catalog.contains("PROJECT_DRAFT_ID_PARAM"));
    assert!(catalog.contains("key: \"draft_id\""));
    assert!(catalog.contains("(\"project\", &[PROJECT_DRAFT_ID_PARAM])"));
    let ops_comment = ops
        .replace("///", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        ops_comment.contains("never emit a click per task"),
        "planning ops comment must forbid per-task click plans"
    );
    assert!(catalog.contains("project.planning.draft (one structured operation"));

    let endpoints = read(
        "botserver/src/apps/commands/verb_endpoints/table/project_planning_endpoints.rs",
    );
    assert!(endpoints.contains("bind("));
    assert!(endpoints.contains("\"project.planning.draft\""));
    assert!(endpoints.contains("\"/api/project-planning/turn\""));
    assert!(endpoints.contains("(\"project_id\", \"active_project_id\")"));
    assert!(endpoints.contains("\"project.planning.question\""));
    assert!(endpoints.contains("\"/api/project-planning/drafts/:draft_id/question\""));

    let table = read("botserver/src/apps/commands/app_commands_extra/table.rs");
    assert!(table.contains("mod project_planning_ops;"));
    assert!(table.contains("project_planning_ops::PROJECT_PLANNING_OPS"));

    let endpoint_table = read("botserver/src/apps/commands/verb_endpoints/table.rs");
    assert!(endpoint_table.contains("mod project_planning_endpoints;"));
    assert!(endpoint_table.contains("project_planning_endpoints::PROJECT_PLANNING_ENDPOINTS"));

    let prefix = read("botserver/src/core/bot/endpoint_prefix_map.rs");
    assert!(prefix.contains("(\"/api/project-planning\", \"project\")"));

    let inventory = read("botserver/src/core/bot/endpoint_inventory_minutes/project_planning_routes.rs");
    assert!(inventory.contains("/api/project-planning/turn"));
    assert!(inventory.contains("/api/project-planning/drafts/:draft_id/question"));
    assert!(inventory.contains("/api/project-planning/drafts/:draft_id/publish-preview"));
    let inventory_mod = read("botserver/src/core/bot/endpoint_inventory_minutes/mod.rs");
    assert!(inventory_mod.contains("mod project_planning_routes;"));
}

#[test]
fn automation_instructions_teach_typed_intake_questions_and_manual_path() {
    let instructions =
        read("botserver/src/main_module/ui_plan/ui_automation_instructions.rs");
    assert!(instructions.contains("fn project_planning_notes()"));
    assert!(instructions.contains("### Project planning drafts (web and chat)"));
    assert!(instructions.contains("{project_planning_notes}"));
    assert!(instructions.contains("project_planning_notes = project_planning_notes.join"));
    assert!(instructions.contains("project.planning.draft"));
    assert!(instructions.contains("project.planning.question"));
    assert!(instructions.contains("never emit a click per task"));
    assert!(instructions.contains("app://project?draft_id=<id>"));
    assert!(instructions.contains("Ask only for missing information that changes the outcome"));
    assert!(instructions.contains("relative months"));
    assert!(instructions.contains("named assignments unavailable"));
    assert!(instructions.contains("viewer permissions"));
    assert!(instructions.contains("automation is disabled"));
    assert!(instructions.contains("Intake must commit no Project rows, assignments or notifications"));
    assert!(instructions.contains("Never claim an edited Microsoft Project (.mpp) file was saved"));
    assert!(instructions.contains("while native MPP write is disabled"));
    assert!(instructions.contains("editable internal plan"));
    assert!(instructions.contains("Project XML (.xml) copy"));
    assert!(instructions.contains("regenerated Project XML copy"));
}

#[test]
fn project_agent_export_wording_is_capability_driven_and_honest() {
    let ops = read("botserver/src/project/planning/ops.rs");
    let mpp = read("botserver/crates/botproject/src/export/mpp.rs");
    let instructions =
        read("botserver/src/main_module/ui_plan/ui_automation_instructions.rs");

    assert!(ops.contains("mpp_label:"));
    assert!(ops.contains("Project XML (.xml) export is supported"));
    assert!(ops.contains("native Microsoft Project (.mpp) write is not supported yet"));
    assert!(!ops.contains("edited .mpp was saved"));
    assert!(mpp.contains("pub fn export_action_wording_for"));
    assert!(mpp.contains("pub fn export_action_wording()"));
    assert!(mpp.contains("Native Microsoft Project (.mpp) write is disabled"));
    assert!(mpp.contains("no edited .mpp file was saved"));
    assert!(mpp.contains("Project XML (.xml) copy"));
    assert!(mpp.contains("regenerated Project XML copy"));
    assert!(mpp.contains("agent_wording"));
    assert!(instructions.contains("Never claim an edited Microsoft Project (.mpp) file was saved"));
    assert!(instructions.contains("while native MPP write is disabled"));
    assert!(instructions.contains("editable internal plan"));
    assert!(instructions.contains("Project XML (.xml) copy"));
    assert!(instructions.contains("regenerated Project XML copy"));
}

#[test]
fn project_ui_has_accessible_ai_button_examples_and_editable_draft_fields() {
    let html = read("botui/ui/suite/project/project.html");
    assert!(html.contains("id=\"project-ai-schedule-btn\""));
    assert!(html.contains("data-i18n=\"project-intake-open\""));
    assert!(html.contains("id=\"project-ai-schedule-btn-sidebar\""));
    assert!(html.contains("id=\"project-intake-root\""));
    assert!(html.contains("project-intake-render.js"));
    assert!(html.contains("project-planning.js"));

    let render = read("botui/ui/suite/project/project-intake-render.js");
    assert!(render.contains("project-intake-example-schedule-prompt"));
    assert!(render.contains("project-intake-example-allocate-prompt"));
    assert!(render.contains("project-intake-example-delay-prompt"));
    assert!(render.contains("project-intake-example-compare-prompt"));
    assert!(render.contains("<textarea id=\"project-intake-brief\""));
    assert!(render.contains("id=\"pp-name\""));
    assert!(render.contains("id=\"pp-start\""));
    assert!(render.contains("id=\"pp-target\""));
    assert!(render.contains("id=\"pp-horizon\""));
    assert!(render.contains("id=\"pp-headcount\""));
    assert!(render.contains("id=\"pp-budget\""));
    assert!(render.contains("id=\"pp-currency\""));
    assert!(render.contains("id=\"pp-calendar\""));
    assert!(render.contains("project-intake-roster-missing"));
    assert!(render.contains("project-intake-missing-title"));
    assert!(render.contains("project-intake-assumptions"));
    assert!(render.contains("project-intake-question-label"));
    assert!(render.contains("project-intake-cancelled"));
    assert!(render.contains("project-intake-example-schedule-prompt"));
    assert!(render.contains("project-intake-suggestions-label"));
    assert!(render.contains("project-intake-resume"));
    assert!(render.contains("onclick=\"projectPlanningSubmit()\""));
    assert!(render.contains("role=\"status\""));
    assert!(render.contains("aria-live=\"polite\""));

    let controller = read("botui/ui/suite/project/project-planning.js");
    assert!(controller.contains("function example(button)"));
    assert!(controller.contains("briefEl.value = t(key, R.exampleFallback(key))"));
    assert!(controller.contains("/api/project-planning/turn"));
    assert!(controller.contains("/api/project-planning/drafts/"));
    assert!(controller.contains("/question"));
    assert!(controller.contains("/cancel"));
    assert!(controller.contains("/api/ui/project/new"));
    assert!(controller.contains("project-intake-error-manual"));
    assert!(controller.contains("project-intake-question-readonly"));
    assert!(controller.contains("project-intake-viewer"));
    assert!(controller.contains("project-intake-disabled"));
    assert!(controller.contains("project-intake-unavailable"));
    assert!(controller.contains("project-intake-conflict"));
    assert!(controller.contains("draftIdParam"));
    assert!(controller.contains("projectPlanningResume"));

    let chat = read("botui/ui/suite/js/entity-chat.js");
    for key in [
        "project-intake-suggest-schedule",
        "project-intake-suggest-allocate",
        "project-intake-suggest-delay",
        "project-intake-suggest-deadline",
        "project-intake-suggest-overloaded",
    ] {
        assert!(chat.contains(key), "entity-chat project suggestions missing {key}");
    }
    assert!(!chat.contains("\"Explain the impact of this delay\""));
}

#[test]
fn all_locale_catalogs_define_every_intake_key() {
    let required = [
        "project-intake-open",
        "project-intake-short",
        "project-intake-title",
        "project-intake-hint",
        "project-intake-suggestions-label",
        "project-intake-example-schedule",
        "project-intake-example-schedule-prompt",
        "project-intake-example-allocate",
        "project-intake-example-allocate-prompt",
        "project-intake-example-delay",
        "project-intake-example-delay-prompt",
        "project-intake-example-compare",
        "project-intake-example-compare-prompt",
        "project-intake-brief-label",
        "project-intake-brief-placeholder",
        "project-intake-submit",
        "project-intake-manual",
        "project-intake-drafts",
        "project-intake-resume",
        "project-intake-no-drafts",
        "project-intake-nothing-committed",
        "project-intake-constraints",
        "project-intake-name",
        "project-intake-start-date",
        "project-intake-target-finish",
        "project-intake-horizon",
        "project-intake-headcount",
        "project-intake-budget",
        "project-intake-currency",
        "project-intake-calendar",
        "project-intake-calendar-none",
        "project-intake-calendar-site",
        "project-intake-save-constraints",
        "project-intake-roster",
        "project-intake-roster-count",
        "project-intake-roster-missing",
        "project-intake-missing-title",
        "project-intake-no-missing",
        "project-intake-assumptions",
        "project-intake-tasks",
        "project-intake-followup",
        "project-intake-followup-placeholder",
        "project-intake-send",
        "project-intake-cancel",
        "project-intake-question-label",
        "project-intake-question-placeholder",
        "project-intake-ask",
        "project-intake-status",
        "project-intake-cancelled",
        "project-intake-loading",
        "project-intake-saving",
        "project-intake-asking",
        "project-intake-error",
        "project-intake-unavailable",
        "project-intake-disabled",
        "project-intake-viewer",
        "project-intake-conflict",
        "project-intake-question-readonly",
        "project-intake-suggest-schedule",
        "project-intake-suggest-allocate",
        "project-intake-suggest-delay",
        "project-intake-suggest-deadline",
        "project-intake-suggest-overloaded",
        "project-intake-suggest-missing",
    ];
    let locales = [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ];
    for locale in locales {
        let catalog = read(&format!("botlib/locales/{locale}/ui-apps-runtime.ftl"));
        for key in required {
            assert!(
                catalog.lines().any(|line| line.starts_with(&format!("{key} ="))),
                "{locale} missing {key}"
            );
        }
    }
    let pt = read("botlib/locales/pt-BR/ui-apps-runtime.ftl");
    assert!(pt.contains("project-intake-open = Montar cronograma com IA"));
    assert!(pt.contains("project-intake-example-schedule-prompt = Monte um cronograma de desenvolvimento de um avião comercial com 200 engenheiros em 36 meses."));
}

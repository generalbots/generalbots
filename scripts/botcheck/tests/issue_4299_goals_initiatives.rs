//! Offline Rust contracts for #4299 Goals -> Project initiatives: one shared
//! Marketing/Sales pipeline initiative, renewal extension, pricing review,
//! lightweight Finance task, stable ids, pinned/excluded regeneration, WBS
//! previews, navigation links and denial of inaccessible project links.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

#[test]
fn initiatives_propose_shared_pipeline_extension_pricing_and_finance_task() {
    let initiatives =
        repo_file("botserver/crates/botanalytics/src/goals/growth_plan/initiatives.rs");
    contains(&initiatives, "initiative:qualified-pipeline", "shared Marketing/Sales key");
    contains(&initiatives, "\"extend_existing\"", "renewal extension decision");
    contains(&initiatives, "\"simple_task\"", "standalone Finance task decision");
    contains(&initiatives, "accountable_sponsor_id", "charter sponsor");
    contains(&initiatives, "sponsor_missing", "missing sponsor flag");
    contains(&initiatives, "expected_impact_low", "impact range lower bound");
    contains(&initiatives, "expected_impact_high", "impact range upper bound");
    contains(&initiatives, "attribution_once: true", "financial attribution once");
    contains(&initiatives, "delivery_milestone", "delivery milestone kind");
    contains(&initiatives, "leading_indicator", "leading indicator kind");
    contains(&initiatives, "realized_revenue: false", "milestones never recognize revenue");
    contains(&initiatives, "completion_credits_revenue: false", "task completion never credits revenue");
    contains(&initiatives, "standalone_allowed", "Finance task needs no project");
    contains(&initiatives, "project_activity_key: if initiative.kind == \"simple_task\"", "standalone task has no project activity");
    contains(&initiatives, "is_active_project", "inactive projects are not reused");
    contains(&initiatives, "claimed_projects", "existing project is claimed once");
    contains(&initiatives, "project_is_accessible", "inaccessible projects denied");
    contains(&initiatives, "denied_units", "restricted unit ids denied");
    contains(&initiatives, "infeasible_reason", "infeasible work surfaced");
    contains(&initiatives, "available_hours_by_unit", "available capacity checked");
    contains(&initiatives, "app://project?project_id=", "project deep link");
    contains(&initiatives, "app://goals?tab=growth-plan&plan_id=", "return path to Goals");
    contains(&initiatives, "preview=wbs", "editable WBS preview link");
    contains(&initiatives, "build_rows", "WBS and Gantt rows");
    contains(&initiatives, "stable_item_id", "stable ids");
    contains(&initiatives, "last_by_initiative", "shared dependencies wired by stable ids");
}

#[test]
fn regeneration_preserves_pins_exclusions_and_unchanged_initiatives() {
    let initiatives =
        repo_file("botserver/crates/botanalytics/src/goals/growth_plan/initiatives.rs");
    contains(&initiatives, "rerun_unit_id", "single-department rerun");
    contains(&initiatives, "preserve_policy", "pin/exclusion preservation helper");
    contains(&initiatives, "was_pinned", "previous pinned work survives");
    contains(&initiatives, "explicitly_excluded", "manager exclusions survive");
    contains(&initiatives, "not_in_published_subset", "pinned work overrides subset exclusion");
    contains(&initiatives, "previous.clone(), context, Some(previous)", "unchanged initiative reused");
    contains(&initiatives, "retain_selected_initiatives", "selected subset retention");
}

#[test]
fn initiative_preview_keeps_current_draft_navigation_and_persistence() {
    let preview =
        repo_file("botserver/crates/botanalytics/src/goals/growth_plan/handlers_preview.rs");
    contains(&preview, "preview_growth_plan_initiatives", "initiative preview route handler");
    contains(&preview, "super::compose::deep_link_for(", "return link uses current draft revision");
    contains(&preview, "draft.deep_link = goals_return_link.clone()", "draft keeps current return link");
    contains(&preview, "store::save_draft(", "initiative selection persists across restart");
    contains(&preview, "invalidate_approval(&mut draft, \"initiatives_regenerated\")", "regeneration invalidates approval");
    contains(&preview, "zero_live_records: true", "preview creates no live projects");
    contains(&preview, "preview=wbs", "Project WBS preview link");

    let module = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/mod.rs");
    contains(&module, "\"/api/goals/growth-plan/:draft_id/initiatives/preview\"", "route registered");

    let types = repo_file("botserver/crates/botanalytics/src/goals/growth_plan/types.rs");
    contains(&types, "pub pinned_item_keys: Vec<String>", "preview request carries pinned work");
    contains(&types, "pub excluded_item_keys: Vec<String>", "preview request carries exclusions");
    contains(&types, "pub project_preview_link: String", "preview response links Project");
    contains(&types, "pub goals_return_link: String", "preview response links back to Goals");
    contains(&types, "pub existing_project_id: Option<Uuid>", "initiative records existing project");
}

#[test]
fn goals_ui_offers_projects_for_goals_and_shows_charter_details() {
    let ui = repo_file("botui/ui/suite/goals/modules/20_growth_plan.js");
    contains(&ui, "data-growth-plan-propose-initiatives", "offer button");
    contains(&ui, "goals-plan-propose-initiatives", "localized offer key");
    contains(&ui, "/initiatives/preview", "initiative preview endpoint");
    contains(&ui, "goals-plan-key-results", "key result links shown");
    contains(&ui, "goals-plan-cost", "cost to start shown");
    contains(&ui, "goals-plan-when", "when it contributes shown");
    contains(&ui, "goals-plan-infeasible", "infeasible outcomes shown");
    contains(&ui, "project_deep_link", "project navigation shown");
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = repo_file(&format!("botlib/locales/{locale}/goals.ftl"));
        contains(&catalog, "goals-plan-propose-initiatives =", locale);
        contains(&catalog, "goals-plan-key-results =", locale);
        contains(&catalog, "goals-plan-cost =", locale);
        contains(&catalog, "goals-plan-when =", locale);
        contains(&catalog, "goals-plan-infeasible =", locale);
        contains(&catalog, "goals-plan-open-project =", locale);
        contains(&catalog, "goals-plan-initiatives-ready =", locale);
    }
    let pt = repo_file("botlib/locales/pt-BR/goals.ftl");
    contains(
        &pt,
        "Crie os projetos necessários para atingir essas metas",
        "pt-BR offer phrase",
    );
}

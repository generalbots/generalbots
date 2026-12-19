//! Port of `3251_hierarchy_test.js` + `3251_hierarchy_harness.js`.

use super::hierarchy_form::{build_objective_payload, goal_level_fields_html, HierarchyBoot};
use super::hierarchy_model::{
    level_error_key, normalize_level, objectives_query, validate_level_units, LEVELS,
};
use super::hierarchy_view::{
    alignment_list_html, hierarchy_count, hierarchy_error_html, hierarchy_html, index_hierarchy,
    merge_hierarchy, objectives_empty_message,
};
use super::{read_repo, regex_is_match};
use serde_json::{json, Value};
use std::collections::HashMap;

fn form(values: &[(&str, &str)]) -> HashMap<String, String> {
    values
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
        .collect()
}

fn by_level_payload() -> Value {
    let company_goal = json!({
        "id": "obj-company",
        "title": "Reach every city",
        "status": "on_track",
        "score": 0.5,
        "level": "company"
    });
    let child_goal = json!({
        "id": "obj-department",
        "title": "Open the north depot",
        "status": "at_risk",
        "score": 0.25,
        "level": "department",
        "department_id": "dept-north"
    });
    json!({
        "levels": [
            { "level": "team", "objectives": [] },
            {
                "level": "company",
                "objectives": [{
                    "objective": company_goal,
                    "key_results": [],
                    "children": [{ "objective": child_goal, "key_results": [], "children": [] }]
                }]
            },
            { "level": "department", "objectives": [] },
            { "level": "individual", "objectives": [] }
        ]
    })
}

#[test]
fn hierarchy_source_modules_export_the_ported_contract() {
    let model = read_repo("botui/ui/suite/goals/modules/14_hierarchy_model.js");
    let view = read_repo("botui/ui/suite/goals/modules/14b_hierarchy_view.js");
    let boot = read_repo("botui/ui/suite/goals/modules/14c_hierarchy_boot.js");
    let form_src = read_repo("botui/ui/suite/goals/modules/14d_objective_form.js");
    assert!(model.contains("function validateLevelUnits") && model.contains("unit_not_allowed"));
    assert!(view.contains("function hierarchyHtml") && view.contains("hierarchy-section"));
    assert!(boot.contains("/api/goals/alignment/by-level") && boot.contains("hierarchyError"));
    assert!(form_src.contains("function buildObjectivePayload") && form_src.contains("function goalLevelFieldsHtml"));
}

#[test]
fn validate_level_units_mirrors_the_server() {
    assert!(validate_level_units("company", "", "").ok);
    assert_eq!(validate_level_units("company", "dept-1", "").reason, Some("unit_not_allowed"));
    assert_eq!(validate_level_units("company", "", "team-1").reason, Some("unit_not_allowed"));
    assert_eq!(validate_level_units("company", "", "team-1").field, Some("team_id"));
    assert_eq!(validate_level_units("department", "", "").reason, Some("unit_required"));
    assert!(validate_level_units("department", "dept-1", "").ok);
    assert_eq!(validate_level_units("department", "dept-1", "team-1").reason, Some("unit_not_allowed"));
    assert_eq!(validate_level_units("team", "dept-1", "").reason, Some("unit_required"));
    assert_eq!(validate_level_units("team", "dept-1", "").field, Some("team_id"));
    assert!(validate_level_units("team", "dept-1", "team-1").ok);
    assert!(validate_level_units("individual", "", "").ok);
    assert!(validate_level_units("individual", "dept-1", "team-1").ok);
    assert_eq!(level_error_key("unit_required"), "goals-level-error-unit-required");
    assert_eq!(level_error_key("unit_not_allowed"), "goals-level-error-unit-not-allowed");
    assert_eq!(level_error_key("unknown_level"), "goals-level-error-unknown");
    assert_eq!(level_error_key("whatever"), "goals-level-error-generic");
    assert_eq!(normalize_level("Division"), "");
    assert_eq!(normalize_level(" team "), "team");
}

#[test]
fn level_field_is_sent_and_form_offers_all_levels() {
    let create_form = form(&[
        ("title", "Grow ARR"),
        ("description", "Land the mid-market"),
        ("level", "team"),
        ("department_id", "dept-1"),
        ("team_id", "team-1"),
        ("owner_id", ""),
        ("period", "q4-2026"),
        ("visibility", "team"),
    ]);
    let create = build_objective_payload(&create_form, false);
    assert_eq!(create["level"], "team");
    assert_eq!(create["department_id"], "dept-1");
    assert_eq!(create["team_id"], "team-1");
    assert_eq!(create["period"], "q4-2026");
    assert_eq!(create["title"], "Grow ARR");
    assert!(create.get("owner_id").is_none());

    let company_form = form(&[
        ("title", "Reach every city"),
        ("level", "company"),
        ("department_id", ""),
        ("team_id", ""),
    ]);
    let company = build_objective_payload(&company_form, false);
    assert_eq!(company["level"], "company");
    assert!(company.get("department_id").is_none() && company.get("team_id").is_none());

    let edit = build_objective_payload(&company_form, true);
    assert_eq!(edit["level"], "company");
    assert_eq!(edit["department_id"], Value::Null);
    assert_eq!(edit["team_id"], Value::Null);

    let fields = goal_level_fields_html(&json!({ "level": "department", "department_id": "dept-1" }));
    for level in LEVELS {
        assert!(fields.contains(format!("value=\"{level}\"").as_str()), "{level} offered");
    }
    assert!(fields.contains("name=\"level\""));
    assert!(fields.contains("value=\"dept-1\""));
    assert!(fields.contains("Belongs to one department"));
    assert!(fields.contains("data-goal-unit=\"team_id\""));
}

#[test]
fn level_filter_builds_the_query() {
    assert_eq!(objectives_query("all", "", "all", "all"), "/api/goals/objectives");
    assert_eq!(
        objectives_query("department", "q4-2026", "all", "all"),
        "/api/goals/objectives?level=department&period=q4-2026"
    );
    assert_eq!(objectives_query("division", "", "", ""), "/api/goals/objectives");
    assert_eq!(
        objectives_query("team", "all", "at_risk", ""),
        "/api/goals/objectives?level=team&status=at_risk"
    );
}

#[test]
fn by_level_response_renders_four_sections() {
    let hierarchy = merge_hierarchy(&by_level_payload());
    assert_eq!(hierarchy.levels.len(), 4);
    let order: Vec<&str> = hierarchy.levels.iter().map(|group| group.level.as_str()).collect();
    assert_eq!(order.join(","), "company,department,team,individual");

    let html = hierarchy_html(&hierarchy);
    assert_eq!(html.matches("class=\"hierarchy-section\"").count(), 4);
    let mut previous: Option<usize> = None;
    for level in LEVELS {
        let marker = format!("aria-labelledby=\"hierarchy-heading-{level}\"");
        let index = match html.find(&marker) {
            Some(value) => value,
            None => usize::MAX,
        };
        assert!(index != usize::MAX, "missing heading for {level}");
        if let Some(prev) = previous {
            assert!(index > prev);
        }
        previous = Some(index);
    }
    assert!(html.contains("Reach every city"));
    assert!(html.contains("Open the north depot"));
    assert!(regex_is_match(
        r#"<ul class="hierarchy-children" role="group">[\s\S]*Open the north depot[\s\S]*</ul>"#,
        &html
    ));
    assert!(html.contains("aria-level=\"1\"") && html.contains("aria-level=\"2\""));
    assert!(html.contains("aria-expanded=\"true\""));
    assert!(html.contains(">50%<"));
    assert!(html.contains(">25%<"));
    assert!(regex_is_match(r#"hierarchy-node-status[^>]*>On track<"#, &html));
    assert!(regex_is_match(r#"hierarchy-node-status[^>]*>At risk<"#, &html));
    assert!(html.contains("role=\"tree\"") && html.contains("role=\"treeitem\""));

    assert_eq!(hierarchy_count(&hierarchy), 2);
    let index = index_hierarchy(&hierarchy);
    match index.get("obj-department") {
        Some(node) => assert_eq!(node["title"], "Open the north depot"),
        None => assert!(false, "nested objective indexed"),
    }
    let list = alignment_list_html(&hierarchy);
    assert!(list.contains("class=\"alignment-open\""));
    assert!(list.contains("data-depth=\"1\""));
}

#[test]
fn empty_and_error_states_render_text() {
    let empty = merge_hierarchy(&json!({ "levels": [] }));
    let html = hierarchy_html(&empty);
    for text in ["No company objectives yet.", "No department objectives yet.", "No team objectives yet.", "No individual objectives yet."] {
        assert!(html.contains(text), "empty state says {text}");
    }
    assert_eq!(html.matches("class=\"hierarchy-section\"").count(), 4);
    assert!(!html.contains("hierarchy-node"));
    assert!(alignment_list_html(&empty).contains("This hierarchy has no objectives yet."));

    let error = hierarchy_error_html();
    assert!(error.contains("Hierarchy unavailable."));
    assert!(error.contains("data-hierarchy-retry=\"true\""));
    assert!(error.contains("role=\"alert\""));

    assert_eq!(objectives_empty_message("", "all"), "No objectives yet");
    assert_eq!(objectives_empty_message("", "team"), "No team objectives yet.");
}

#[test]
fn load_hierarchy_fetches_by_level() {
    let payload = by_level_payload();
    let mut boot = HierarchyBoot::new();
    assert!(boot.load_loading_html().contains("Loading hierarchy"));
    boot.load_success(&payload);
    assert_eq!(boot.net_url, "/api/goals/alignment/by-level");
    assert_eq!(boot.host_html.matches("class=\"hierarchy-section\"").count(), 4);
    assert!(boot.host_html.contains("Reach every city"));
    assert!(boot.host_html.contains("Open the north depot"));
    assert!(boot.list_html.contains("Reach every city"));
    assert_eq!(boot.hierarchy_error, "");
    match &boot.hierarchy {
        Some(hierarchy) => assert_eq!(hierarchy_count(hierarchy), 2),
        None => assert!(false, "loaded forest kept in state"),
    }
}

#[test]
fn load_hierarchy_failure_renders_error_state() {
    let mut boot = HierarchyBoot::new();
    boot.load_failure(503);
    assert!(boot.host_html.contains("Hierarchy unavailable."));
    assert!(boot.host_html.contains("data-hierarchy-retry=\"true\""));
    assert!(!boot.host_html.contains("hierarchy-node"));
    assert_eq!(boot.hierarchy_error, "unavailable");
    assert!(boot.hierarchy.is_none());
}

#[test]
fn markup_wires_tree_view_and_filter() {
    let goals = read_repo("botui/ui/suite/goals/goals.html");
    assert!(!goals.is_empty(), "goals.html readable");
    assert!(goals.contains("id=\"goals-level-filter\""));
    for value in ["all", "company", "department", "team", "individual"] {
        assert!(goals.contains(format!("value=\"{value}\"").as_str()), "filter offers {value}");
    }
    assert!(regex_is_match(
        r#"id="goals-level-filter"[\s\S]*?data-i18n="goals-level-all""#,
        &goals
    ));
    assert!(goals.contains("id=\"goals-hierarchy-sections\""));
    assert!(goals.contains("id=\"goals-alignment-items\""));

    if let (Some(start), Some(end)) = (goals.find("id=\"tree-view\""), goals.find("id=\"list-view\"")) {
        if end > start {
            let tree_block = &goals[start..end];
            assert!(!tree_block.contains("hx-get=\"/api/goals/alignment\""));
            assert!(!tree_block.contains("hx-trigger") && !tree_block.contains("hx-swap"));
        } else {
            assert!(false, "tree/list order");
        }
    } else {
        assert!(false, "tree and list views exist");
    }
    assert!(goals.contains("/suite/goals/goals-hierarchy.css"));
    for module in [
        "modules/14_hierarchy_model.js",
        "modules/14b_hierarchy_view.js",
        "modules/14c_hierarchy_boot.js",
        "modules/14d_objective_form.js",
    ] {
        assert!(goals.contains(module), "{module} loaded");
    }
}

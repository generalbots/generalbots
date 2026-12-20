//! Tests for the 3251 hierarchy harness port.

use std::collections::BTreeMap;

use serde_json::Value;

use super::common::read_repo_file;
use super::hierarchy::*;
use super::hierarchy_model::*;


    #[test]
    fn harness_scenario_exposes_the_hierarchy_contract() {
        let mut scenario = HierarchyScenario::new();
        assert_eq!(scenario.app_levels.len(), 4);
        assert_eq!(scenario.normalize_level(" Department "), "department");
        assert_eq!(scenario.normalize_level("division"), "");
        assert!(scenario.net_default_rejects);
        match scenario.fetch("/api/goals/alignment/by-level") {
            Ok(_) => assert!(false, "default fetch must reject"),
            Err(error) => assert_eq!(error, "no network in tests"),
        }
        assert_eq!(scenario.net_url, "/api/goals/alignment/by-level");
    }

    #[test]
    fn translator_fills_catalogue_strings_and_placeholders() {
        assert_eq!(translate("goals-level-company", Some("Company"), &[]), "Company");
        assert_eq!(
            translate("goals-level-unknown", Some("Unknown level"), &[]),
            "Unknown level"
        );
        assert_eq!(
            translate("goals-hierarchy-loaded", None, &[("count", "3")]),
            "Hierarchy loaded: 3 objectives."
        );
        assert_eq!(
            translate("goals-level-filter-applied", None, &[("level", "Team")]),
            "Objectives filtered by Team."
        );
        assert_eq!(
            translate("missing-key", Some("fallback"), &[]),
            "fallback"
        );
    }

    #[test]
    fn form_stub_reads_named_controls() {
        let mut values = BTreeMap::new();
        values.insert("title".to_string(), "Keep spacing ".to_string());
        values.insert("level".to_string(), "team".to_string());
        let form = FormStub::new(values);
        assert_eq!(
            form.query_selector(r#"input[name="title"]"#),
            Some(FormField {
                value: "Keep spacing ".to_string()
            })
        );
        assert_eq!(
            form.query_selector(r#"select[name="level"]"#),
            Some(FormField {
                value: "team".to_string()
            })
        );
        assert_eq!(
            form.query_selector(r#"[name="department_id"]"#),
            Some(FormField {
                value: String::new()
            })
        );
        assert!(form.query_selector(".missing").is_none());
    }

    #[test]
    fn fixtures_merge_flatten_and_score_as_expected() {
        let payload = by_level_payload();
        let hierarchy = merge_hierarchy(&payload);
        let levels: Vec<String> = hierarchy
            .get("levels")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|group| group.get("level").and_then(Value::as_str))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(levels, vec!["company", "department", "team", "individual"]);
        let flat = flatten_hierarchy(&hierarchy);
        assert_eq!(flat.len(), 2);
        assert_eq!(flat[0].depth, 0);
        assert_eq!(flat[1].depth, 1);
        assert_eq!(
            flat[0].objective.get("id").and_then(Value::as_str),
            Some("obj-company")
        );
        assert_eq!(
            flat[1].objective.get("id").and_then(Value::as_str),
            Some("obj-department")
        );
        assert_eq!(hierarchy_count(&hierarchy), 2);
        let index = index_hierarchy(&hierarchy);
        assert!(index.contains_key("obj-company"));
        assert!(index.contains_key("obj-department"));
        assert_eq!(node_score(&company_goal()), 50);
        assert_eq!(node_score(&child_goal()), 25);
        assert_eq!(status_text("on_track"), "On track");
        assert_eq!(status_text("at_risk"), "At risk");
        assert_eq!(level_label("company"), "Company");
    }

    #[test]
    fn level_unit_contract_and_filter_query_match_server() {
        assert!(validate_level_units("company", "", "").ok);
        let refused = validate_level_units("company", "dept", "");
        assert!(!refused.ok);
        assert_eq!(refused.reason, "unit_not_allowed");
        assert_eq!(refused.field, "department_id");
        assert_eq!(validate_level_units("department", "", "").reason, "unit_required");
        assert_eq!(validate_level_units("department", "dept", "team").reason, "unit_not_allowed");
        assert_eq!(validate_level_units("team", "dept", "").field, "team_id");
        assert!(validate_level_units("individual", "", "").ok);
        assert_eq!(
            objective_filters_query("team", "q4-2026", "at_risk", "user@example.test"),
            "/api/goals/objectives?level=team&period=q4-2026&status=at_risk&owner_id=user%40example.test"
        );
        assert_eq!(objective_filters_query("all", "all", "all", "all"), "/api/goals/objectives");
        assert_eq!(
            level_error_key("unit_not_allowed"),
            "goals-level-error-unit-not-allowed"
        );
    }

    #[test]
    fn shipped_hierarchy_modules_expose_the_harness_api() {
        let html = match goals_html() {
            Ok(html) => html,
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        };
        assert!(html.contains("id=\"goals-hierarchy-sections\""));
        assert!(html.contains("id=\"goals-level-filter\""));
        assert!(html.contains("id=\"tree-view\""));
        let files = [
            (
                "botui/ui/suite/goals/modules/14_hierarchy_model.js",
                vec!["normalizeLevel", "validateLevelUnits", "mergeHierarchy", "flattenHierarchy"],
            ),
            (
                "botui/ui/suite/goals/modules/14b_hierarchy_view.js",
                vec!["hierarchyHtml", "alignmentListHtml", "hierarchyErrorHtml"],
            ),
            (
                "botui/ui/suite/goals/modules/14c_hierarchy_boot.js",
                vec!["loadHierarchy", "openHierarchyObjective"],
            ),
            (
                "botui/ui/suite/goals/modules/14d_objective_form.js",
                vec!["collectObjectiveForm", "buildObjectivePayload", "goalLevelFieldsHtml", "submitObjective"],
            ),
        ];
        for (path, symbols) in files {
            let source = match read_repo_file(path) {
                Ok(source) => source,
                Err(error) => {
                    assert!(false, "{error}");
                    return;
                }
            };
            for symbol in symbols {
                assert!(source.contains(symbol), "{path} exposes {symbol}");
            }
        }
    }

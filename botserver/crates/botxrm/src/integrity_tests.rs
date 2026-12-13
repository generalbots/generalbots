//! #3343 — regression tests for the pipeline/portfolio integrity rules.

use crate::integrity_audit::audit;
use crate::integrity_repair::repair;
use crate::integrity_rules::{
    CategoryRecord, PipelineRecord, PortfolioRecord, PortfolioTable, Snapshot, StageRecord,
};
use serde_json::json;
use uuid::Uuid;

fn id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}

fn fixture() -> Snapshot {
    Snapshot {
        categories: vec![CategoryRecord {
            id: id(10),
            slug: "investor_fund".to_string(),
            applies_to: "account".to_string(),
            default_pipeline_id: Some(id(100)),
            is_active: true,
        }],
        pipelines: vec![PipelineRecord {
            id: id(100),
            category_slug: "investor_fund".to_string(),
            entity_type: "account".to_string(),
            is_default: true,
        }],
        stages: vec![
            StageRecord {
                id: id(201),
                pipeline_id: Some(id(100)),
                name: "researching".to_string(),
                key: Some("researching".to_string()),
                stage_order: 1,
                probability: 10,
            },
            StageRecord {
                id: id(202),
                pipeline_id: Some(id(100)),
                name: "intro".to_string(),
                key: Some("intro".to_string()),
                stage_order: 2,
                probability: 30,
            },
        ],
        portfolios: vec![PortfolioRecord {
            id: id(301),
            table: PortfolioTable::Account,
            category_slug: Some("investor_fund".to_string()),
            custom_fields: Some(json!({
                "pipeline_id": id(100).to_string(),
                "stage": "intro",
                "keep": "yes"
            })),
        }],
    }
}

#[test]
fn test_consistent_snapshot_has_no_issues() {
    assert!(audit(&fixture()).is_empty());
}

#[test]
fn test_audit_reports_catalog_stage_and_portfolio_drift() {
    let mut snapshot = fixture();
    snapshot.categories[0].default_pipeline_id = None;
    snapshot.pipelines[0].entity_type = "contact".to_string();
    snapshot.stages.push(StageRecord {
        id: id(203),
        pipeline_id: Some(id(100)),
        name: "intro".to_string(),
        key: Some("intro".to_string()),
        stage_order: 3,
        probability: 150,
    });
    snapshot.portfolios[0].custom_fields = Some(json!({
        "pipeline_id": id(999).to_string(),
        "stage": "gone",
        "keep": "yes"
    }));

    let codes: Vec<&str> = audit(&snapshot).iter().map(|issue| issue.code).collect();
    for expected in [
        "category_default_pipeline",
        "pipeline_entity_mismatch",
        "stage_duplicate_key",
        "stage_probability",
        "portfolio_unknown_pipeline",
        "portfolio_unknown_stage",
    ] {
        assert!(codes.contains(&expected), "missing audit rule {expected}");
    }
}

#[test]
fn test_repair_restores_defaults_keys_and_record_references() {
    let mut snapshot = fixture();
    snapshot.categories[0].default_pipeline_id = None;
    snapshot.pipelines[0].entity_type = "contact".to_string();
    snapshot.stages.push(StageRecord {
        id: id(203),
        pipeline_id: Some(id(100)),
        name: "intro".to_string(),
        key: Some("intro".to_string()),
        stage_order: 3,
        probability: 150,
    });
    snapshot.portfolios[0].custom_fields = Some(json!({
        "pipeline_id": id(999).to_string(),
        "stage": "gone",
        "keep": "yes"
    }));

    let plan = repair(&mut snapshot);
    assert!(!plan.actions.is_empty(), "repair must report its actions");
    assert!(audit(&snapshot).is_empty(), "repair must leave a clean snapshot");
    assert_eq!(snapshot.categories[0].default_pipeline_id, Some(id(100)));
    assert_eq!(snapshot.pipelines[0].entity_type, "account");
    assert_eq!(snapshot.stages[2].probability, 100);
    assert_eq!(snapshot.stages[2].key.as_deref(), Some("intro_2"));
    assert_eq!(snapshot.portfolios.len(), 1, "repair never deletes a record");
    let fields = snapshot.portfolios[0]
        .custom_fields
        .as_ref()
        .and_then(|value| value.as_object())
        .cloned()
        .unwrap_or_default();
    assert_eq!(fields["keep"], json!("yes"), "unrelated fields survive");
    assert_eq!(fields["pipeline_id"], json!(id(100).to_string()));
    assert_eq!(fields["stage"], json!("researching"));
}

#[test]
fn test_repair_derives_missing_stage_keys() {
    let mut snapshot = fixture();
    snapshot.stages.push(StageRecord {
        id: id(204),
        pipeline_id: Some(id(100)),
        name: "Due Diligence".to_string(),
        key: None,
        stage_order: 4,
        probability: 60,
    });
    assert!(audit(&snapshot)
        .iter()
        .any(|issue| issue.code == "stage_missing_key"));
    repair(&mut snapshot);
    assert_eq!(snapshot.stages[2].key.as_deref(), Some("due_diligence"));
}

#[test]
fn test_repair_leaves_unresolvable_references_for_an_operator() {
    let mut snapshot = fixture();
    snapshot.categories[0].default_pipeline_id = None;
    snapshot.pipelines.clear();
    snapshot.stages.clear();
    snapshot.portfolios[0].custom_fields = Some(json!({
        "pipeline_id": id(999).to_string(),
        "stage": "gone"
    }));

    let plan = repair(&mut snapshot);
    assert!(!plan.skipped.is_empty(), "unresolvable drift must be skipped");
    assert_eq!(snapshot.portfolios.len(), 1);
    let fields = snapshot.portfolios[0]
        .custom_fields
        .as_ref()
        .and_then(|value| value.as_object())
        .cloned()
        .unwrap_or_default();
    assert_eq!(fields["pipeline_id"], json!(id(999).to_string()));
}

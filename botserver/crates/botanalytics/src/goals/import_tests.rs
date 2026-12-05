//! Offline tests for the goals import (#3214). No database: the parser, the
//! period normalizer and the planner are pure, so the whole import contract —
//! CSV, JSON, idempotency, dry-run, per-row errors and undo scoping — is
//! exercised without a connection.

use super::import_model::{ImportWrite, KeyResultMatch, ObjectiveMatch};
use super::import_parse::{normalise_period, parse_document, period_bounds};
use super::import_plan::{plan_import, undo_targets, ImportPlan};
use super::import_types::{ImportFormat, ParsedDocument};
use super::*;
use std::collections::HashMap;

const CSV: &str = "objective_title,period,key_result_title,metric_type,target_value,current_value,check_in_value\n\
Grow ARR,Q2 2026,New customers,number,120,40,40\n\
,,Expansion revenue,currency,50000,10000,\n";

const JSON: &str = r#"{
  "objectives": [
    {
      "external_id": "okr-1",
      "title": "Grow ARR",
      "period": "2026-Q2",
      "key_results": [
        {
          "title": "New customers",
          "metric_type": "number",
          "target_value": 120,
          "current_value": 40,
          "check_in": { "new_value": 40, "confidence": "high" }
        }
      ]
    }
  ]
}"#;

/// Parse or fail the test with the parser's own message.
fn parse_or_fail(format: ImportFormat, text: &str) -> ParsedDocument {
    let parsed = parse_document(format, text);
    assert!(parsed.is_ok(), "document must parse");
    parsed.unwrap_or_default()
}

fn empty_existing() -> Vec<ObjectiveMatch> {
    Vec::new()
}

/// Snapshot the plan just wrote, so a second run can be planned against it.
fn existing_from_plan(plan: &ImportPlan) -> Vec<ObjectiveMatch> {
    let mut objectives: Vec<ObjectiveMatch> = Vec::new();
    for write in &plan.writes {
        if let ImportWrite::CreateObjective(objective) = write {
            objectives.push(ObjectiveMatch {
                id: objective.id,
                external_id: objective.external_id.clone(),
                title: objective.title.clone(),
                description: objective.description.clone(),
                period: objective.period.clone(),
                owner_id: objective.owner_id,
                parent_id: objective.parent_id,
                visibility: objective.visibility.clone(),
                weight: objective.weight,
                score_override: None,
                status_override: None,
                key_results: Vec::new(),
            });
        }
    }
    for write in &plan.writes {
        if let ImportWrite::CreateKeyResult(key_result) = write {
            if let Some(objective) = objectives
                .iter_mut()
                .find(|objective| objective.id == key_result.objective_id)
            {
                objective.key_results.push(KeyResultMatch {
                    id: key_result.id,
                    external_id: key_result.external_id.clone(),
                    title: key_result.title.clone(),
                    description: key_result.description.clone(),
                    metric_type: key_result.metric_type.clone(),
                    start_value: key_result.start_value,
                    target_value: key_result.target_value,
                    current_value: key_result.current_value,
                    unit: key_result.unit.clone(),
                    weight: key_result.weight,
                    due_date: key_result.due_date,
                    status: key_result.status.clone(),
                    scoring_type: key_result.scoring_type.clone(),
                    check_ins: Vec::new(),
                });
            }
        }
    }
    objectives
}

#[test]
fn csv_document_parses_objective_key_results_and_check_in() {
    let document = parse_or_fail(ImportFormat::Csv, CSV);
    assert!(
        document.issues.is_empty(),
        "no row errors: {:?}",
        document.issues
    );
    assert_eq!(document.objectives.len(), 1);
    let objective = &document.objectives[0];
    assert_eq!(objective.title, "Grow ARR");
    assert_eq!(objective.row, Some(2));
    assert_eq!(objective.key_results.len(), 2, "continuation row attaches");
    assert_eq!(objective.key_results[1].title, "Expansion revenue");
    assert_eq!(objective.key_results[1].target_value, Some(50_000.0));
    let check_in = objective.key_results[0]
        .check_in
        .as_ref()
        .map(|check_in| check_in.new_value);
    assert_eq!(check_in, Some(Some(40.0)));
}

#[test]
fn json_document_parses_nested_key_results_and_references() {
    let document = parse_or_fail(ImportFormat::Json, JSON);
    assert!(document.issues.is_empty());
    let objective = &document.objectives[0];
    assert_eq!(objective.external_id.as_deref(), Some("okr-1"));
    assert_eq!(objective.period, "2026-Q2");
    assert_eq!(objective.key_results.len(), 1);
    assert_eq!(
        objective.key_results[0].metric_type.as_deref(),
        Some("number")
    );
}

#[test]
fn periods_normalize_to_the_canonical_form_and_reject_a_bare_quarter() {
    for raw in [
        "q2-2026",
        "Q2 2026",
        "2026-Q2",
        "Q2/2026",
        "q2_2026",
        " q2.2026 ",
    ] {
        assert_eq!(
            normalise_period(raw),
            Ok("q2-2026".to_string()),
            "raw: {raw}"
        );
    }
    assert_eq!(
        normalise_period("Annual 2026"),
        Ok("annual-2026".to_string())
    );
    assert!(
        normalise_period("Q2").is_err(),
        "a bare quarter is a row error"
    );
    assert_eq!(
        period_bounds("q2-2026"),
        NaiveDate::from_ymd_opt(2026, 4, 1).zip(NaiveDate::from_ymd_opt(2026, 6, 30))
    );
}

#[test]
fn dry_run_plans_rows_but_writes_nothing() {
    let document = parse_or_fail(ImportFormat::Csv, CSV);
    let actor = Uuid::from_u128(0xa1);
    let plan = plan_import(
        &document,
        &empty_existing(),
        &HashMap::new(),
        actor,
        true,
        true,
    );
    assert_eq!(plan.rows.len(), 1);
    assert_eq!(plan.rows[0].action, "created");
    assert_eq!(plan.rows[0].period.as_deref(), Some("q2-2026"));
    assert!(plan.writes.is_empty(), "a dry run must not plan writes");
    assert_eq!(plan.summary.created, 1);
    assert_eq!(plan.summary.writes, 0);
    assert_eq!(plan.summary.key_results_created, 2);
}

#[test]
fn a_second_import_of_the_same_document_changes_nothing() {
    let document = parse_or_fail(ImportFormat::Csv, CSV);
    let actor = Uuid::from_u128(0xa1);
    let first = plan_import(
        &document,
        &empty_existing(),
        &HashMap::new(),
        actor,
        true,
        false,
    );
    assert_eq!(first.rows[0].action, "created");
    let existing = existing_from_plan(&first);
    assert_eq!(existing.len(), 1);

    let second = plan_import(&document, &existing, &HashMap::new(), actor, true, false);
    assert_eq!(second.rows[0].action, "unchanged");
    assert!(second.writes.is_empty(), "re-import must not write");
    assert_eq!(second.summary.unchanged, 1);
    assert_eq!(second.summary.created, 0);
}

#[test]
fn an_invalid_row_is_reported_while_the_valid_row_is_planned() {
    let csv = "objective_title,period,key_result_title,target_value\n\
               Grow ARR,Q2 2026,New customers,120\n\
               Ship faster,Q2,Deploys per week,4\n";
    let document = parse_or_fail(ImportFormat::Csv, csv);
    let actor = Uuid::from_u128(0xa1);
    let plan = plan_import(
        &document,
        &empty_existing(),
        &HashMap::new(),
        actor,
        true,
        true,
    );
    assert_eq!(plan.rows.len(), 2);
    assert_eq!(plan.rows[0].action, "created");
    assert_eq!(plan.rows[1].action, "error");
    assert!(
        plan.rows[1]
            .errors
            .iter()
            .any(|message| message.contains("q2-2026")),
        "the bad period is explained: {:?}",
        plan.rows[1].errors
    );
    assert_eq!(plan.summary.created, 1);
    assert_eq!(plan.summary.errors, 1);
}

#[test]
fn undo_deletes_only_the_ids_that_batch_created_and_still_exist() {
    let a = Uuid::from_u128(0x01);
    let b = Uuid::from_u128(0x02);
    let later = Uuid::from_u128(0x03);
    let created = vec![a, b];
    let present = vec![a, later];

    assert_eq!(undo_targets(&created, &present), vec![a]);
    assert!(undo_targets(&created, &[]).is_empty());
}

#[test]
fn a_malformed_json_object_becomes_a_row_error_not_a_request_error() {
    let json = r#"{ "objectives": [ { "title": "Grow ARR", "weight": "heavy" } ] }"#;
    let document = parse_or_fail(ImportFormat::Json, json);
    assert_eq!(document.objectives.len(), 1, "the row keeps a slot");
    assert_eq!(document.issues.len(), 1);
    assert_eq!(document.issues[0].row, 1);
}

#[test]
fn an_external_id_matches_a_renamed_objective_instead_of_creating_one() {
    let document = parse_or_fail(ImportFormat::Json, JSON);
    let actor = Uuid::from_u128(0xa1);
    let existing = vec![ObjectiveMatch {
        id: Uuid::from_u128(0xb2),
        external_id: Some("okr-1".to_string()),
        title: "Old title".to_string(),
        description: None,
        period: "q2-2026".to_string(),
        owner_id: actor,
        parent_id: None,
        visibility: "team".to_string(),
        weight: 1.0,
        score_override: None,
        status_override: None,
        key_results: vec![KeyResultMatch {
            id: Uuid::from_u128(0xc3),
            external_id: None,
            title: "New customers".to_string(),
            description: None,
            metric_type: "number".to_string(),
            start_value: 0.0,
            target_value: 120.0,
            current_value: 40.0,
            unit: None,
            weight: 1.0,
            due_date: None,
            status: "not_started".to_string(),
            scoring_type: "linear".to_string(),
            check_ins: Vec::new(),
        }],
    }];
    let plan = plan_import(&document, &existing, &HashMap::new(), actor, true, true);
    assert_eq!(plan.rows[0].action, "updated", "title changed, same id");
    assert_eq!(plan.rows[0].objective_id, Some(Uuid::from_u128(0xb2)));
    assert_eq!(plan.summary.created, 0);
}

#[test]
fn a_non_admin_cannot_import_an_objective_owned_by_someone_else() {
    let json = r#"{ "objectives": [ { "title": "Grow ARR", "period": "q2-2026", "owner": "cfo@example.com" } ] }"#;
    let document = parse_or_fail(ImportFormat::Json, json);
    let actor = Uuid::from_u128(0xa1);
    let cfo = Uuid::from_u128(0xee);
    let mut owners = HashMap::new();
    owners.insert("cfo@example.com".to_string(), cfo);
    let plan = plan_import(&document, &empty_existing(), &owners, actor, false, true);
    assert_eq!(plan.rows[0].action, "error");
    assert!(
        plan.rows[0]
            .errors
            .iter()
            .any(|message| message.contains("non-admin")),
        "{:?}",
        plan.rows[0].errors
    );
}

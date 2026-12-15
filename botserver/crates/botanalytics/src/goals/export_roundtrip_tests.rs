//! Round-trip test for the goals export (#3255).
//!
//! The document produced by the export endpoint must feed the #3214 importer
//! without losing objectives, key results, check-in history, alignment edges or
//! scores. The test goes export → JSON text → `parse_document` → `plan_import`
//! and compares the planned writes with the envelope, so a field renamed on one
//! side and not the other fails here instead of at an operator's restore.

use super::export::assemble_envelope;
use super::export_scope::objective_in_export_scope;
use super::export_test_fixtures::*;
use super::export_types::ExportScope;
use super::import_model::{
    CheckInMatch, ImportWrite, KeyResultMatch, ObjectiveMatch, ResolvedCheckIn, ResolvedGrade,
};
use super::import_parse::parse_document;
use super::import_plan::{plan_import, ImportPlan};
use super::import_types::ImportFormat;
use super::*;
use std::collections::HashMap;

#[test]
fn export_ids_and_counts_follow_the_selected_branch() {
    let second_branch = Uuid::from_u128(0x21);
    let other_org = Uuid::from_u128(0x22);
    let other_branch = Uuid::from_u128(0x23);
    let personal_id = Uuid::from_u128(0x31);
    let shared_id = Uuid::from_u128(0x32);
    let second_id = Uuid::from_u128(0x33);
    let foreign_id = Uuid::from_u128(0x34);

    let personal = objective_record(personal_id, "Personal", viewer(), None, "private", None);
    let shared = objective_record(shared_id, "Shared", other_user(), None, "organization", None);
    let mut second = objective_record(second_id, "Second", viewer(), None, "private", None);
    second.branch_id = second_branch;
    let mut foreign = objective_record(
        foreign_id,
        "Foreign",
        other_user(),
        None,
        "organization",
        None,
    );
    foreign.org_id = other_org;
    foreign.branch_id = other_branch;
    let records = [personal, second, foreign, shared];

    // Model the same user in two already approved contexts. Use the real
    // export predicate before assembly, as the handler does after its query.
    for (selected_branch, expected) in [
        (branch(), vec![personal_id, shared_id]),
        (second_branch, vec![second_id]),
    ] {
        let actor = ActorScope::new(viewer(), false, OrgUnitIndex::default(), vec![], vec![]);
        let mut scope = scope_info(false);
        scope.branch_id = selected_branch;
        let sources = records
            .iter()
            .filter(|record| {
                objective_in_export_scope(
                    record,
                    ExportScope::Visible,
                    &[viewer()],
                    None,
                    false,
                    scope.org_id,
                    selected_branch,
                    &actor,
                )
            })
            .map(|record| source(record.clone(), Vec::new(), Vec::new(), None))
            .collect();
        let export = assemble_envelope(scope, at(1), today(), sources);
        let mut ids: Vec<_> = export
            .objectives
            .iter()
            .map(|objective| objective.id)
            .collect();
        ids.sort_unstable();
        assert_eq!(export.scope.branch_id, selected_branch);
        assert_eq!(export.counts.objectives, expected.len());
        assert_eq!(ids, expected);
    }
}

/// Snapshot the plan as the next import would see it, so idempotency (the
/// #3214 contract) is tested on the same values the export produced.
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
    for write in &plan.writes {
        if let ImportWrite::CreateCheckIn(check_in) = write {
            for objective in &mut objectives {
                for key_result in &mut objective.key_results {
                    if key_result.id == check_in.key_result_id {
                        key_result.check_ins.push(CheckInMatch {
                            new_value: check_in.new_value,
                            created_at: check_in.created_at,
                        });
                    }
                }
            }
        }
        if let ImportWrite::SaveGrade(grade) = write {
            if let Some(objective) = objectives
                .iter_mut()
                .find(|objective| objective.id == grade.objective_id)
            {
                objective.score_override = grade.score_override.map(|value| value as f32);
                objective.status_override = grade.status_override.clone();
            }
        }
    }
    objectives
}

#[test]
fn the_exported_json_imports_back_without_loss() {
    let export = sample_export(false);
    let json = serde_json::to_string_pretty(&export).expect("envelope serializes");
    let document = parse_document(ImportFormat::Json, &json).expect("export parses as an import");
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    assert_eq!(document.objectives.len(), 2);

    let mut owners = HashMap::new();
    owners.insert("ana".to_string(), viewer());
    let plan = plan_import(&document, &[], &owners, viewer(), true, false);
    assert!(
        plan.rows.iter().all(|row| row.errors.is_empty()),
        "{:?}",
        plan.rows.iter().map(|row| &row.errors).collect::<Vec<_>>()
    );
    assert_eq!(plan.summary.created, 2);
    assert_eq!(plan.summary.key_results_created, 2);
    assert_eq!(plan.summary.check_ins_created, 3);

    let mut objectives = HashMap::new();
    for write in &plan.writes {
        if let ImportWrite::CreateObjective(objective) = write {
            objectives.insert(objective.title.clone(), objective.clone());
        }
    }
    let parent = objectives.get("Grow ARR").expect("parent planned");
    let child = objectives.get("Ship faster").expect("child planned");
    // Alignment edge survives: the child is planned under the parent's new id.
    assert_eq!(child.parent_id, Some(parent.id));
    // The grading window travels too, so scores compare on the same days.
    assert_eq!(
        parent.period_start,
        Some(NaiveDate::from_ymd_opt(2026, 10, 1).unwrap_or_default())
    );

    let mut key_results = HashMap::new();
    for write in &plan.writes {
        if let ImportWrite::CreateKeyResult(key_result) = write {
            key_results.insert(key_result.title.clone(), key_result.clone());
        }
    }
    let linear = key_results.get("New customers").expect("linear KR");
    assert_eq!(linear.scoring_type, "linear");
    assert_eq!(linear.status, "in_progress");
    let percentage = key_results.get("Deploys per week").expect("percentage KR");
    assert_eq!(percentage.scoring_type, "percentage");

    // Check-in history: every value, previous value, note and instant arrives.
    let history: Vec<&ResolvedCheckIn> = plan
        .writes
        .iter()
        .filter_map(|write| match write {
            ImportWrite::CreateCheckIn(check_in) => Some(check_in),
            _ => None,
        })
        .collect();
    assert_eq!(history.len(), 3);
    assert_eq!(history[0].new_value, 20.0);
    assert_eq!(history[0].previous_value, Some(0.0));
    assert_eq!(history[0].created_at, at(4));
    assert_eq!(history[1].new_value, 50.0);
    assert_eq!(history[1].previous_value, Some(20.0));
    assert_eq!(history[1].created_at, at(5));
    assert!(history
        .iter()
        .any(|check_in| check_in.note.as_deref() == Some("mid, \"quoted\"")));

    // Manual grading survives as a planned grade row.
    let grades: Vec<&ResolvedGrade> = plan
        .writes
        .iter()
        .filter_map(|write| match write {
            ImportWrite::SaveGrade(grade) => Some(grade),
            _ => None,
        })
        .collect();
    assert_eq!(grades.len(), 1);
    assert_eq!(grades[0].status_override.as_deref(), Some("at_risk"));
    assert!((grades[0].score_override.unwrap_or_default() - 0.8).abs() < 1e-6);

    // Derived scores reproduce exactly from the imported key results.
    for objective in &export.objectives {
        if objective.score_source == "manual" {
            continue;
        }
        let Some(planned) = objectives.get(&objective.title) else {
            continue;
        };
        let inputs: Vec<KeyResultScoreInput> = key_results
            .values()
            .filter(|key_result| key_result.objective_id == planned.id)
            .map(|key_result| {
                KeyResultScoreInput::new(
                    ScoringType::from_label(&key_result.scoring_type),
                    key_result.start_value,
                    key_result.target_value,
                    key_result.current_value,
                    key_result.weight,
                )
            })
            .collect();
        let recomputed = objective_score(&inputs, objective.period_start, today());
        assert!(
            (recomputed.score - objective.score).abs() < 1e-6,
            "score of {}: {} != {}",
            objective.title,
            recomputed.score,
            objective.score
        );
    }
}

#[test]
fn a_second_import_of_the_export_writes_nothing_new() {
    let export = sample_export(false);
    let json = serde_json::to_string_pretty(&export).expect("envelope serializes");
    let document = parse_document(ImportFormat::Json, &json).expect("export parses");
    let mut owners = HashMap::new();
    owners.insert("ana".to_string(), viewer());

    let first = plan_import(&document, &[], &owners, viewer(), true, false);
    assert!(first.rows.iter().all(|row| row.errors.is_empty()));
    assert!(first.summary.check_ins_created > 0);

    let existing = existing_from_plan(&first);
    let second = plan_import(&document, &existing, &owners, viewer(), true, false);
    assert_eq!(second.summary.created, 0);
    assert_eq!(second.summary.key_results_created, 0);
    assert_eq!(second.summary.check_ins_created, 0);
    assert!(
        second.writes.is_empty(),
        "a re-import of the same export must write nothing: {:?}",
        second.writes
    );
}

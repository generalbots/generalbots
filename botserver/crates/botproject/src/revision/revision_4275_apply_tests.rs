//! #4275 — preview/apply decisions, lineage separation and reference flags.
use std::collections::{BTreeSet, HashSet};

use uuid::Uuid;

use crate::revision::{
    apply_import, preview_import, revision_apply_key, LineageStatus, RevisionDecision,
    RevisionError, RevisionRow,
};
use crate::types::DependencyType;

use super::revision_4275_fixture_tests::*;

const DUPLICATE_AND_UNRESOLVED_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project>
  <Name>Broken references</Name>
  <SourcePlanId>plan-4275-broken</SourcePlanId>
  <Tasks>
    <Task><UID>1</UID><Name>First</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-01T00:00:00</Start><Finish>2026-09-02T00:00:00</Finish><Duration>PT8H</Duration></Task>
    <Task><UID>1</UID><Name>Duplicate</Name><WBS>2</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-01T00:00:00</Start><Finish>2026-09-02T00:00:00</Finish><Duration>PT8H</Duration></Task>
    <Task><UID>2</UID><ParentUID>999</ParentUID><Name>Orphan</Name><WBS>3</WBS><OutlineLevel>2</OutlineLevel><Start>2026-09-01T00:00:00</Start><Finish>2026-09-02T00:00:00</Finish><Duration>PT8H</Duration><PredecessorLink><PredecessorUID>888</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
  </Tasks>
</Project>"#;

#[test]
fn revision_b_preview_requires_decisions_and_apply_preserves_identity() {
    let imported_a = import_xml(REVISION_A);
    let imported_b = import_xml(REVISION_B);
    let mut current_project = imported_a.project.clone();
    let mut current_tasks = imported_a.tasks.clone();
    let current_resources = imported_a.resources.clone();
    let current_assignments = imported_a.assignments.clone();

    let milestone_411 = task_by_uid(&current_tasks, 411).clone();
    current_project.baselines = vec![signed_off_baseline(&milestone_411)];
    let local_402 = current_tasks
        .iter_mut()
        .find(|task| task.meta.source.source_uid == Some(402))
        .expect("UID 402");
    record_local_actuals(local_402);
    local_402.notes = Some("Local QA note".to_string());
    local_402.description = Some("Local description".to_string());

    let id_402 = task_by_uid(&current_tasks, 402).id;
    let id_9001 = task_by_uid(&current_tasks, 9001).id;
    let id_411 = task_by_uid(&current_tasks, 411).id;
    let id_100 = task_by_uid(&current_tasks, 100).id;
    let original_ids: HashSet<Uuid> = current_tasks.iter().map(|task| task.id).collect();

    let preview = preview_import(
        Some(&current_project),
        &current_tasks,
        &current_resources,
        &current_assignments,
        &imported_b,
    );
    assert_eq!(preview.lineage_status, LineageStatus::Verified);
    assert!(preview.lineage_verified);
    assert!(!preview.can_apply_without_decisions);

    let row_402: &RevisionRow = preview
        .rows
        .iter()
        .find(|row| row.entity == "task" && row.source_uid == Some(402))
        .expect("row 402");
    assert_eq!(row_402.kind, "conflicting");
    assert_eq!(row_402.current_id, Some(id_402));
    assert!(row_402.requires_decision);
    assert!(row_402
        .changed_fields
        .iter()
        .any(|field| field.as_str() == "name"));
    assert!(row_402
        .changed_fields
        .iter()
        .any(|field| field.as_str() == "dependencies"));
    assert!(row_402
        .dependency_effects
        .iter()
        .any(|effect| effect.contains("dependency_added:predecessor=Some(5)")));
    assert!(row_402
        .dependency_effects
        .iter()
        .any(|effect| effect.contains("dependency_removed:predecessor=Some(17)")));

    let row_9001 = preview
        .rows
        .iter()
        .find(|row| row.entity == "task" && row.source_uid == Some(9001))
        .expect("row 9001");
    assert_eq!(row_9001.kind, "moved");
    assert_eq!(row_9001.current_id, Some(id_9001));
    assert!(row_9001
        .changed_fields
        .iter()
        .any(|field| field.as_str() == "parent"));
    assert!(!row_9001.requires_decision);

    let row_5 = preview
        .rows
        .iter()
        .find(|row| row.entity == "task" && row.source_uid == Some(5))
        .expect("row 5");
    assert_eq!(row_5.kind, "added");
    assert_eq!(row_5.current_id, None);
    assert!(row_5.incoming_id.is_some());

    let row_411 = preview
        .rows
        .iter()
        .find(|row| row.entity == "task" && row.source_uid == Some(411))
        .expect("row 411");
    assert_eq!(row_411.kind, "deleted");
    assert_eq!(row_411.current_id, Some(id_411));
    assert!(row_411.requires_decision);
    assert_eq!(
        row_411.milestone_effect.as_deref(),
        Some("deleted_milestone_evidence_not_reassigned")
    );
    assert!(preview.rows.iter().any(|row| row.kind == "changed"));

    assert!(preview.pending_decisions.iter().any(|decision| {
        decision.code == "CONFLICTING_LOCAL_ACTUALS" && decision.subject_id == Some(id_402)
    }));
    assert!(preview.pending_decisions.iter().any(|decision| {
        decision.code == "REMOVED_APPROVED_WORK" && decision.subject_id == Some(id_411)
    }));

    let missing = apply_import(
        &current_project,
        &current_tasks,
        &current_resources,
        &current_assignments,
        &imported_b,
        &[],
    )
    .err()
    .expect("decisions are required");
    assert!(matches!(missing, RevisionError::MissingDecision(_)));

    let decisions = vec![
        RevisionDecision {
            code: "CONFLICTING_LOCAL_ACTUALS".to_string(),
            subject_id: Some(id_402),
            choice: "keep_local".to_string(),
        },
        RevisionDecision {
            code: "REMOVED_APPROVED_WORK".to_string(),
            subject_id: Some(id_411),
            choice: "remove".to_string(),
        },
    ];
    let output = apply_import(
        &current_project,
        &current_tasks,
        &current_resources,
        &current_assignments,
        &imported_b,
        &decisions,
    )
    .expect("revision applies with decisions");

    assert_eq!(output.project.id, current_project.id);
    assert_eq!(
        output.project.settings.source_plan_id.as_deref(),
        Some("plan-4275-alpha")
    );
    assert_eq!(output.project.baselines.len(), 1);
    assert_eq!(
        output.project.baselines[0].revisions[0].tasks[0].task_id,
        id_411
    );
    assert_eq!(output.tasks.len(), 13);

    let applied_402 = task_by_uid(&output.tasks, 402);
    assert_eq!(applied_402.id, id_402, "rename preserves internal identity");
    assert_eq!(applied_402.name, "Inspection revised");
    assert_eq!(applied_402.wbs, "1.3");
    assert_eq!(applied_402.parent_id, Some(id_100));
    assert_eq!(applied_402.actual_hours, Some(6.0));
    assert_eq!(applied_402.percent_complete, 25);
    assert_eq!(applied_402.actual_work.len(), 1);
    assert_eq!(applied_402.actual_work[0].hours, 6.0);
    assert_eq!(applied_402.notes.as_deref(), Some("Local QA note"));
    assert_eq!(applied_402.description.as_deref(), Some("Local description"));
    let added_5 = task_by_uid(&output.tasks, 5);
    assert!(!original_ids.contains(&added_5.id));
    assert_eq!(applied_402.dependencies.len(), 1);
    assert_eq!(applied_402.dependencies[0].predecessor_id, added_5.id);
    assert_eq!(
        applied_402.dependencies[0].dependency_type,
        DependencyType::FinishToStart
    );
    assert_eq!(applied_402.dependencies[0].lag_working_ticks, Some(4800));

    let applied_9001 = task_by_uid(&output.tasks, 9001);
    assert_eq!(
        applied_9001.id, id_9001,
        "reparent preserves internal identity"
    );
    let moved_under_403 = task_by_uid(&output.tasks, 403);
    assert_eq!(applied_9001.parent_id, Some(moved_under_403.id));
    assert_eq!(applied_9001.outline_level, 3);
    assert_eq!(applied_9001.wbs, "1.4.1");
    assert_eq!(applied_9001.meta.source.sibling_order, Some(0));
    assert!(output
        .tasks
        .iter()
        .all(|task| task.meta.source.source_uid != Some(411)));
    assert!(output
        .tasks
        .iter()
        .any(|task| task.meta.source.source_uid == Some(17)));

    let applied_resource = output
        .resources
        .iter()
        .find(|resource| resource.meta.source.source_uid == Some(7))
        .expect("resource UID 7");
    assert_eq!(applied_resource.id, current_resources[0].id);
    let applied_assignment = output
        .assignments
        .iter()
        .find(|assignment| assignment.meta.source.source_uid == Some(70))
        .expect("assignment UID 70");
    assert_eq!(applied_assignment.id, current_assignments[0].id);
    assert_eq!(applied_assignment.task_id, id_402);
    assert!((applied_assignment.work_hours - 4.0).abs() < 0.0001);

    let order = task_uids_in_order(&output.tasks);
    assert!(
        order.iter().position(|uid| *uid == 17).expect("UID 17 present")
            < order
                .iter()
                .position(|uid| *uid == 409)
                .expect("UID 409 present"),
        "WBS 1.2 remains before WBS 1.10"
    );

    let apply_key = revision_apply_key(current_project.id, &imported_b);
    let mut already_applied_project = output.project.clone();
    already_applied_project
        .settings
        .applied_revision_keys
        .push(apply_key);
    let replayed = apply_import(
        &already_applied_project,
        &output.tasks,
        &output.resources,
        &output.assignments,
        &imported_b,
        &[],
    )
    .expect("reimporting B is idempotent");
    assert_eq!(replayed.tasks.len(), output.tasks.len());
    assert_eq!(
        task_uids_in_order(&replayed.tasks),
        task_uids_in_order(&output.tasks)
    );
    assert_eq!(replayed.applied_changes.added, 0);
    assert_eq!(replayed.applied_changes.moved, 0);
    assert_eq!(replayed.applied_changes.changed, 0);
    assert_eq!(replayed.applied_changes.deleted, 0);
    assert_eq!(replayed.applied_changes.conflicting, 0);
}

#[test]
fn another_plan_with_same_numbers_is_not_matched_to_the_current_project() {
    let alpha = import_xml(REVISION_A);
    let beta = import_xml(OTHER_PLAN);
    assert_eq!(
        alpha.project.settings.source_plan_id.as_deref(),
        Some("plan-4275-alpha")
    );
    assert_eq!(
        beta.project.settings.source_plan_id.as_deref(),
        Some("plan-4275-beta")
    );
    let alpha_ids: HashSet<Uuid> = alpha.tasks.iter().map(|task| task.id).collect();
    assert!(beta.tasks.iter().all(|task| !alpha_ids.contains(&task.id)));
    assert_eq!(task_by_uid(&beta.tasks, 402).name, "Inspection");
    assert_ne!(
        task_by_uid(&alpha.tasks, 402).id,
        task_by_uid(&beta.tasks, 402).id
    );
    let shared_uids: BTreeSet<i64> = alpha
        .tasks
        .iter()
        .filter_map(|task| task.meta.source.source_uid)
        .filter(|uid| {
            beta.tasks
                .iter()
                .any(|task| task.meta.source.source_uid == Some(*uid))
        })
        .collect();
    assert!(shared_uids.contains(&17));
    assert!(shared_uids.contains(&402));
    assert!(shared_uids.contains(&9001));

    let preview = preview_import(
        Some(&alpha.project),
        &alpha.tasks,
        &alpha.resources,
        &alpha.assignments,
        &beta,
    );
    assert_eq!(preview.lineage_status, LineageStatus::Mismatch);
    assert!(!preview.lineage_verified);
    assert!(preview
        .pending_decisions
        .iter()
        .any(|decision| decision.code == "LINEAGE_MISMATCH"));
    assert!(preview
        .rows
        .iter()
        .filter(|row| row.entity == "task")
        .all(|row| row.current_id.is_none() || row.incoming_id.is_none()));
    let row_402 = preview
        .rows
        .iter()
        .find(|row| row.entity == "task" && row.source_uid == Some(402))
        .expect("row 402");
    assert_eq!(row_402.kind, "added");
    assert_eq!(row_402.current_id, None);
    assert_eq!(row_402.current_name, None);

    let without_decision = apply_import(
        &alpha.project,
        &alpha.tasks,
        &alpha.resources,
        &alpha.assignments,
        &beta,
        &[],
    )
    .err()
    .expect("lineage decision required");
    assert!(matches!(without_decision, RevisionError::MissingDecision(_)));
    let lineage_decision = vec![RevisionDecision {
        code: "LINEAGE_MISMATCH".to_string(),
        subject_id: None,
        choice: "import_as_new".to_string(),
    }];
    let mismatch = apply_import(
        &alpha.project,
        &alpha.tasks,
        &alpha.resources,
        &alpha.assignments,
        &beta,
        &lineage_decision,
    )
    .err()
    .expect("mismatched lineage must not merge");
    assert!(matches!(mismatch, RevisionError::LineageMismatch(_)));
}

#[test]
fn duplicate_and_unresolved_references_are_flagged_in_preview() {
    let imported = import_xml(DUPLICATE_AND_UNRESOLVED_XML);
    assert!(imported
        .warnings
        .iter()
        .any(|warning| warning.code == "DUPLICATE_TASK_UID"));
    assert!(imported
        .warnings
        .iter()
        .any(|warning| warning.code == "UNRESOLVED_PARENT"));
    assert!(imported
        .warnings
        .iter()
        .any(|warning| warning.code == "PRED_NOT_FOUND"));

    let preview = preview_import(None, &[], &[], &[], &imported);
    assert_eq!(preview.lineage_status, LineageStatus::Uncertain);
    assert!(preview
        .duplicate_uids
        .iter()
        .any(|issue| issue.code == "DUPLICATE_TASK_UID"));
    assert!(preview
        .unresolved_references
        .iter()
        .any(|issue| issue.code == "UNRESOLVED_PARENT"));
    assert!(preview
        .unresolved_references
        .iter()
        .any(|issue| issue.code == "PRED_NOT_FOUND" || issue.code == "UNRESOLVED_PREDECESSOR"));
    assert!(preview
        .pending_decisions
        .iter()
        .any(|decision| decision.code == "DUPLICATE_SOURCE_UID"));
}

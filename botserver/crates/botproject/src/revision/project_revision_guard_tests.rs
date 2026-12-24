//! P05/P06/P07/P08 — schedule impact, unit refusal, baseline protection,
//! approval-token binding and preview metadata regression.
use uuid::Uuid;

use crate::revision::{
    apply_import, preview_import, preview_approval_token, RevisionDecision, RevisionError,
};
use crate::resource_units::{percent_from_stored_checked, ResourceUnitsError};
use crate::types::{DependencyType, TaskDependency};

use super::revision_4275_fixture_tests::*;

const CHAIN_BASE: &str = r#"<?xml version="1.0"?>
<Project>
  <Name>Chain</Name>
  <SourcePlanId>plan-chain</SourcePlanId>
  <StartDate>2026-09-07T00:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>A</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T00:00:00</Start><Finish>2026-09-07T00:00:00</Finish><Duration>PT8H</Duration></Task>
    <Task><UID>2</UID><Name>B</Name><WBS>2</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-08T00:00:00</Start><Finish>2026-09-08T00:00:00</Finish><Duration>PT8H</Duration><PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
    <Task><UID>3</UID><Name>C</Name><WBS>3</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-09T00:00:00</Start><Finish>2026-09-09T00:00:00</Finish><Duration>PT8H</Duration><PredecessorLink><PredecessorUID>2</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
  </Tasks>
</Project>"#;

const CHAIN_RENAMED: &str = r#"<?xml version="1.0"?>
<Project>
  <Name>Chain</Name>
  <SourcePlanId>plan-chain</SourcePlanId>
  <StartDate>2026-09-07T00:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>A</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T00:00:00</Start><Finish>2026-09-07T00:00:00</Finish><Duration>PT8H</Duration></Task>
    <Task><UID>2</UID><Name>B renamed</Name><WBS>2</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-08T00:00:00</Start><Finish>2026-09-08T00:00:00</Finish><Duration>PT8H</Duration><PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
    <Task><UID>3</UID><Name>C</Name><WBS>3</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-09T00:00:00</Start><Finish>2026-09-09T00:00:00</Finish><Duration>PT8H</Duration><PredecessorLink><PredecessorUID>2</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
  </Tasks>
</Project>"#;

const CHAIN_CYCLE: &str = r#"<?xml version="1.0"?>
<Project>
  <Name>Chain</Name>
  <SourcePlanId>plan-chain</SourcePlanId>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>A</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T00:00:00</Start><Finish>2026-09-07T00:00:00</Finish><Duration>PT8H</Duration><PredecessorLink><PredecessorUID>2</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
    <Task><UID>2</UID><Name>B</Name><WBS>2</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-08T00:00:00</Start><Finish>2026-09-08T00:00:00</Finish><Duration>PT8H</Duration><PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
  </Tasks>
</Project>"#;

const IMPOSSIBLE_CONSTRAINT: &str = r#"<?xml version="1.0"?>
<Project>
  <Name>Chain</Name>
  <SourcePlanId>plan-chain</SourcePlanId>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>A</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-10T00:00:00</Start><Finish>2026-09-10T00:00:00</Finish><Duration>PT8H</Duration><ConstraintType>5</ConstraintType><ConstraintDate>2026-09-01T00:00:00</ConstraintDate></Task>
  </Tasks>
</Project>"#;

fn apply_chain(current_xml: &str, incoming_xml: &str) -> Result<(), RevisionError> {
    let current = import_xml(current_xml);
    let incoming = import_xml(incoming_xml);
    apply_import(
        &current.project,
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
        &[],
    )
    .map(|_| ())
}

#[test]
fn preview_exposes_affected_tasks_metadata_and_approval_token() {
    let current = import_xml(CHAIN_BASE);
    let incoming = import_xml(CHAIN_RENAMED);
    let preview = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
    );
    assert_eq!(preview.source_kind, "ms_project_xml");
    assert!(preview.output_filename.ends_with(".xml"));
    assert!(!preview.output_filename.contains(' '));
    assert!(preview.schedule_precision == "minute" || preview.schedule_precision == "date");
    assert_eq!(preview.base_revision, Some(current.project.revision));
    assert_eq!(preview.internal_save_status, "preview_only_not_saved");
    assert!(!preview.approval_token.is_empty());
    let direct = preview
        .affected_tasks
        .iter()
        .find(|task| task.source_uid == Some(2) && task.kind == "changed")
        .expect("changed B is in the affected set");
    assert_eq!(direct.name, "B renamed");
    assert_eq!(
        direct.expected_start_date,
        chrono::NaiveDate::from_ymd_opt(2026, 9, 8)
    );
    assert_eq!(
        direct.expected_finish_date,
        chrono::NaiveDate::from_ymd_opt(2026, 9, 8)
    );
    let successor = preview
        .affected_tasks
        .iter()
        .find(|task| task.source_uid == Some(3))
        .expect("successor C is in the affected set");
    assert_eq!(successor.kind, "dependency_impact");
    assert!(successor.reason.contains("dependency_successor_of:2"));
    assert_eq!(
        successor.expected_start_date,
        chrono::NaiveDate::from_ymd_opt(2026, 9, 9)
    );
    assert_eq!(
        successor.expected_finish_date,
        chrono::NaiveDate::from_ymd_opt(2026, 9, 9)
    );
    for (uid, start, finish) in [
        (2, (2026, 9, 8), (2026, 9, 8)),
        (3, (2026, 9, 9), (2026, 9, 9)),
    ] {
        let row = preview
            .rows
            .iter()
            .find(|row| row.entity == "task" && row.source_uid == Some(uid))
            .expect("preview row carries expected dates");
        assert_eq!(
            row.start_date,
            chrono::NaiveDate::from_ymd_opt(start.0, start.1, start.2)
        );
        assert_eq!(
            row.finish_date,
            chrono::NaiveDate::from_ymd_opt(finish.0, finish.1, finish.2)
        );
    }
}

#[test]
fn approval_token_binds_source_project_revision_and_affected_entity_set() {
    let current = import_xml(CHAIN_BASE);
    let incoming = import_xml(CHAIN_RENAMED);
    let first = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
    );
    let second = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
    );
    assert_eq!(first.approval_token, second.approval_token);

    let mut altered = incoming.clone();
    altered.tasks[1].name = "B altered after approval".to_string();
    let altered_preview = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &altered,
    );
    assert_ne!(first.approval_token, altered_preview.approval_token);

    let mut kind_changed = incoming.clone();
    kind_changed.project.settings.source_kind = Some("json".to_string());
    let kind_preview = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &kind_changed,
    );
    assert_ne!(first.approval_token, kind_preview.approval_token);

    let mut revised_project = current.project.clone();
    revised_project.revision = 7;
    let revised_preview = preview_import(
        Some(&revised_project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
    );
    assert_ne!(first.approval_token, revised_preview.approval_token);

    let direct = preview_approval_token(
        Some(&current.project),
        &incoming,
        &first.rows,
        &first.pending_decisions,
        &first.blocking_issues,
    );
    assert_eq!(direct, first.approval_token);
}

#[test]
fn dependency_cycle_and_impossible_constraint_block_apply() {
    let current = import_xml(CHAIN_BASE);
    let cycle = import_xml(CHAIN_CYCLE);
    let preview = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &cycle,
    );
    assert!(preview
        .blocking_issues
        .iter()
        .any(|issue| issue.code == "DEPENDENCY_CYCLE"));
    assert!(!preview.can_apply_without_decisions);
    assert!(matches!(
        apply_chain(CHAIN_BASE, CHAIN_CYCLE),
        Err(RevisionError::ScheduleConflict(_))
    ));

    let impossible = import_xml(IMPOSSIBLE_CONSTRAINT);
    let impossible_preview = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &impossible,
    );
    assert!(impossible_preview
        .blocking_issues
        .iter()
        .any(|issue| issue.code == "START_NO_LATER_CONFLICT"));
    assert!(matches!(
        apply_chain(CHAIN_BASE, IMPOSSIBLE_CONSTRAINT),
        Err(RevisionError::ScheduleConflict(_))
    ));
}

#[test]
fn missing_predecessor_blocks_apply_before_any_filtering() {
    let current = import_xml(CHAIN_BASE);
    let mut incoming = import_xml(CHAIN_RENAMED);
    incoming.tasks[1].dependencies.push(TaskDependency {
        predecessor_id: Uuid::new_v4(),
        dependency_type: DependencyType::FinishToStart,
        lag_days: 0,
        lag_working_ticks: None,
    });
    let preview = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
    );
    assert!(preview
        .blocking_issues
        .iter()
        .any(|issue| issue.code == "UNRESOLVED_PREDECESSOR"));
    let error = apply_import(
        &current.project,
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
        &[],
    )
    .err()
    .expect("missing predecessor must block");
    assert!(matches!(error, RevisionError::ScheduleConflict(_)));
}

#[test]
fn rename_alone_does_not_recalculate_dates() {
    let current = import_xml(CHAIN_BASE);
    let incoming = import_xml(CHAIN_RENAMED);
    let output = apply_import(
        &current.project,
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
        &[],
    )
    .expect("rename applies");
    for before in &current.tasks {
        let after = output
            .tasks
            .iter()
            .find(|task| task.meta.source.source_uid == before.meta.source.source_uid)
            .expect("task preserved");
        assert_eq!(after.start_date, before.start_date);
        assert_eq!(after.end_date, before.end_date);
        assert_eq!(after.duration_days, before.duration_days);
    }
    assert_eq!(
        output
            .tasks
            .iter()
            .find(|task| task.meta.source.source_uid == Some(2))
            .map(|task| task.name.as_str()),
        Some("B renamed")
    );
}

#[test]
fn unknown_resource_unit_version_is_refused_by_checked_conversion_and_apply() {
    assert!(matches!(
        percent_from_stored_checked(1.0, None, 9),
        Err(ResourceUnitsError {
            project_version: 9,
            ..
        })
    ));
    assert!(matches!(
        percent_from_stored_checked(1.0, Some(9), 2),
        Err(ResourceUnitsError {
            record_version: Some(9),
            ..
        })
    ));
    assert_eq!(
        percent_from_stored_checked(1.0, Some(1), 2).expect("ratio version"),
        100.0
    );

    let mut current = import_xml(REVISION_A);
    current.project.settings.resource_units_version = 9;
    let incoming = import_xml(REVISION_A);
    let preview = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
    );
    assert!(preview
        .blocking_issues
        .iter()
        .any(|issue| issue.code == "UNKNOWN_RESOURCE_UNITS_VERSION"));
    let error = apply_import(
        &current.project,
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
        &[],
    )
    .err()
    .expect("unknown unit version must be refused");
    assert!(matches!(error, RevisionError::InvalidResourceUnits(_)));
}

#[test]
fn unrelated_edit_preserves_baseline_slots_zero_and_one_and_historical_actuals() {
    let imported_a = import_xml(REVISION_A);
    let imported_b = import_xml(REVISION_B);
    let mut current_project = imported_a.project.clone();
    let mut current_tasks = imported_a.tasks.clone();
    let current_resources = imported_a.resources.clone();
    let current_assignments = imported_a.assignments.clone();

    let milestone_411 = task_by_uid(&current_tasks, 411).clone();
    let slot_zero = signed_off_baseline(&milestone_411);
    let mut slot_one = slot_zero.clone();
    slot_one.slot = 1;
    slot_one.name = "Baseline1".to_string();
    current_project.baselines = vec![slot_zero.clone(), slot_one.clone()];
    let id_402 = task_by_uid(&current_tasks, 402).id;
    let id_411 = milestone_411.id;
    record_local_actuals(
        current_tasks
            .iter_mut()
            .find(|task| task.id == id_402)
            .expect("UID 402"),
    );

    let preview = preview_import(
        Some(&current_project),
        &current_tasks,
        &current_resources,
        &current_assignments,
        &imported_b,
    );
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
    assert!(!preview.can_apply_without_decisions);
    let output = apply_import(
        &current_project,
        &current_tasks,
        &current_resources,
        &current_assignments,
        &imported_b,
        &decisions,
    )
    .expect("revision applies");
    assert_eq!(output.project.baselines.len(), 2);
    assert_eq!(output.project.baselines[0].slot, 0);
    assert_eq!(output.project.baselines[1].slot, 1);
    for (actual, before) in output
        .project
        .baselines
        .iter()
        .zip([&slot_zero, &slot_one])
    {
        assert_eq!(actual.name, before.name);
        assert_eq!(actual.revisions.len(), before.revisions.len());
        assert_eq!(
            actual.revisions[0].tasks[0].task_id,
            before.revisions[0].tasks[0].task_id
        );
        assert_eq!(
            actual.revisions[0].tasks[0].name,
            before.revisions[0].tasks[0].name
        );
        assert_eq!(
            actual.revisions[0].tasks[0].start_date,
            before.revisions[0].tasks[0].start_date
        );
    }
    let applied_402 = task_by_uid(&output.tasks, 402);
    assert_eq!(applied_402.actual_hours, Some(6.0));
    assert_eq!(applied_402.actual_work.len(), 1);
    assert_eq!(applied_402.actual_start, Some(date(2026, 9, 3)));
}

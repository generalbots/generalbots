//! P06/P05 — fail-closed unresolved references and complete affected closure.
use uuid::Uuid;

use crate::revision::{apply_import, preview_import, RevisionError};
use crate::types::{DependencyType, ProjectTask, SourceIdentity, TaskDependency, TaskMeta};

use super::revision_4275_fixture_tests::*;

const LOCAL_BASE_XML: &str = r#"<?xml version="1.0"?>
<Project>
  <Name>Local Impact</Name>
  <SourcePlanId>plan-p05-local</SourcePlanId>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>A</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T00:00:00</Start><Finish>2026-09-07T00:00:00</Finish><Duration>PT8H</Duration></Task>
    <Task><UID>2</UID><Name>B</Name><WBS>2</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-08T00:00:00</Start><Finish>2026-09-08T00:00:00</Finish><Duration>PT8H</Duration><PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
    <Task><UID>3</UID><Name>C</Name><WBS>3</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-09T00:00:00</Start><Finish>2026-09-09T00:00:00</Finish><Duration>PT8H</Duration><PredecessorLink><PredecessorUID>2</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
  </Tasks>
</Project>"#;

const LOCAL_RENAMED_XML: &str = r#"<?xml version="1.0"?>
<Project>
  <Name>Local Impact</Name>
  <SourcePlanId>plan-p05-local</SourcePlanId>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>A</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T00:00:00</Start><Finish>2026-09-07T00:00:00</Finish><Duration>PT8H</Duration></Task>
    <Task><UID>2</UID><Name>B revised</Name><WBS>2</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-08T00:00:00</Start><Finish>2026-09-08T00:00:00</Finish><Duration>PT8H</Duration><PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
    <Task><UID>3</UID><Name>C</Name><WBS>3</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-09T00:00:00</Start><Finish>2026-09-09T00:00:00</Finish><Duration>PT8H</Duration><PredecessorLink><PredecessorUID>2</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink></Task>
  </Tasks>
</Project>"#;

fn dependency(predecessor_id: Uuid) -> TaskDependency {
    TaskDependency {
        predecessor_id,
        dependency_type: DependencyType::FinishToStart,
        lag_days: 0,
        lag_working_ticks: None,
    }
}

fn local_task(
    template: &ProjectTask,
    id: Uuid,
    name: &str,
    dependencies: Vec<TaskDependency>,
) -> ProjectTask {
    let mut task = template.clone();
    task.id = id;
    task.name = name.to_string();
    task.wbs = name.to_string();
    task.parent_id = None;
    task.task_type = crate::types::TaskType::Task;
    task.is_summary = false;
    task.is_milestone = false;
    task.assigned_to.clear();
    task.dependencies = dependencies;
    task.meta = TaskMeta {
        source: SourceIdentity::default(),
        ..TaskMeta::default()
    };
    task
}

fn affected_count(preview: &crate::revision::ImportPreview, name: &str) -> usize {
    preview
        .affected_tasks
        .iter()
        .filter(|task| task.name == name && task.kind == "dependency_impact")
        .count()
}

#[test]
fn affected_tasks_include_local_successor_chain_and_apply_keeps_it() {
    let mut current = import_xml(LOCAL_BASE_XML);
    let incoming = import_xml(LOCAL_RENAMED_XML);
    let b_id = task_by_uid(&current.tasks, 2).id;
    let template = task_by_uid(&current.tasks, 2).clone();
    let l1_id = Uuid::from_u128(0x5050_0000_0000_4000_8000_000000000001);
    let l2_id = Uuid::from_u128(0x5050_0000_0000_4000_8000_000000000002);
    let unrelated_id = Uuid::from_u128(0x5050_0000_0000_4000_8000_000000000003);
    current.tasks.push(local_task(&template, l1_id, "Local L1", vec![dependency(b_id)]));
    current.tasks.push(local_task(
        &template,
        l2_id,
        "Local L2",
        vec![dependency(l1_id)],
    ));
    current.tasks.push(local_task(
        &template,
        unrelated_id,
        "Unrelated local",
        Vec::new(),
    ));

    let preview = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
    );
    for name in ["Local L1", "Local L2"] {
        assert_eq!(affected_count(&preview, name), 1, "{name} appears once");
        let task = preview
            .affected_tasks
            .iter()
            .find(|task| task.name == name)
            .expect("local successor affected");
        assert_eq!(task.source_uid, None);
        assert_eq!(task.reason, "dependency_successor_of:2");
    }
    assert_eq!(affected_count(&preview, "Unrelated local"), 0);

    let output = apply_import(
        &current.project,
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
        &[],
    )
    .expect("revision applies and keeps local successors");
    assert_eq!(task_by_uid(&output.tasks, 2).name, "B revised");
    let local_l2 = output
        .tasks
        .iter()
        .find(|task| task.id == l2_id)
        .expect("local L2 kept by apply");
    assert_eq!(local_l2.dependencies.len(), 1);
    assert_eq!(local_l2.dependencies[0].predecessor_id, l1_id);
}

#[test]
fn affected_tasks_include_local_diamond_once_and_dedupe_matched_successor() {
    let mut current = import_xml(LOCAL_BASE_XML);
    let incoming = import_xml(LOCAL_RENAMED_XML);
    let b_id = task_by_uid(&current.tasks, 2).id;
    let template = task_by_uid(&current.tasks, 2).clone();
    let left_id = Uuid::from_u128(0x5051_0000_0000_4000_8000_000000000001);
    let right_id = Uuid::from_u128(0x5051_0000_0000_4000_8000_000000000002);
    let merge_id = Uuid::from_u128(0x5051_0000_0000_4000_8000_000000000003);
    current.tasks.push(local_task(&template, left_id, "Local left", vec![dependency(b_id)]));
    current.tasks.push(local_task(
        &template,
        right_id,
        "Local right",
        vec![dependency(b_id)],
    ));
    current.tasks.push(local_task(
        &template,
        merge_id,
        "Local merge",
        vec![dependency(left_id), dependency(right_id)],
    ));

    let preview = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
    );
    for name in ["Local left", "Local right", "Local merge"] {
        assert_eq!(affected_count(&preview, name), 1, "{name} appears once");
        let task = preview
            .affected_tasks
            .iter()
            .find(|task| task.name == name)
            .expect("diamond node affected");
        assert_eq!(task.reason, "dependency_successor_of:2");
    }
    let matched_c: Vec<_> = preview
        .affected_tasks
        .iter()
        .filter(|task| task.source_uid == Some(3) && task.kind == "dependency_impact")
        .collect();
    assert_eq!(matched_c.len(), 1, "matched C is deduped across both graphs");
    assert_eq!(matched_c[0].reason, "dependency_successor_of:2");

    let output = apply_import(
        &current.project,
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
        &[],
    )
    .expect("revision applies with local diamond");
    let applied_b = task_by_uid(&output.tasks, 2);
    assert_eq!(applied_b.name, "B revised");
    let applied_c = task_by_uid(&output.tasks, 3);
    assert_eq!(applied_c.dependencies[0].predecessor_id, applied_b.id);
    let local_merge = output
        .tasks
        .iter()
        .find(|task| task.id == merge_id)
        .expect("local merge kept");
    assert_eq!(local_merge.dependencies.len(), 2);
}

#[test]
fn unresolved_assignment_reference_blocks_apply_and_is_surfaced() {
    let current = import_xml(REVISION_A);
    let mut incoming = import_xml(REVISION_A);
    let mut orphan = incoming.assignments[0].clone();
    orphan.id = Uuid::new_v4();
    orphan.resource_id = Uuid::new_v4();
    orphan.meta.source.source_uid = Some(99_999);
    incoming.assignments.push(orphan);

    let preview = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
    );
    assert!(
        preview
            .unresolved_references
            .iter()
            .any(|issue| issue.code == "UNRESOLVED_ASSIGNMENT_REFERENCE"),
        "preview names the unresolved assignment reference"
    );
    assert!(!preview.can_apply_without_decisions);

    let error = apply_import(
        &current.project,
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
        &[],
    )
    .err()
    .expect("unresolved assignment reference must block apply");
    match error {
        RevisionError::UnresolvedReferences(message) => {
            assert!(message.contains("UNRESOLVED_ASSIGNMENT_REFERENCE"));
        }
        other => panic!("expected UnresolvedReferences, got {other:?}"),
    }
}

#[test]
fn unresolved_parent_reference_blocks_apply() {
    let current = import_xml(LOCAL_BASE_XML);
    let mut incoming = import_xml(LOCAL_RENAMED_XML);
    incoming
        .tasks
        .iter_mut()
        .find(|task| task.meta.source.source_uid == Some(2))
        .expect("task UID 2")
        .parent_id = Some(Uuid::new_v4());

    let preview = preview_import(
        Some(&current.project),
        &current.tasks,
        &current.resources,
        &current.assignments,
        &incoming,
    );
    assert!(preview
        .unresolved_references
        .iter()
        .any(|issue| issue.code == "UNRESOLVED_PARENT"));
    assert!(!preview.can_apply_without_decisions);
    assert!(matches!(
        apply_import(
            &current.project,
            &current.tasks,
            &current.resources,
            &current.assignments,
            &incoming,
            &[],
        ),
        Err(RevisionError::UnresolvedReferences(_))
    ));
}

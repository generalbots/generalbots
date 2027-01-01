//! #4273 — large-plan edit byte accounting and unrelated-organization check.

use super::durability_test_support::*;
use super::test_store::TestSnapshotStore;
use super::*;

#[tokio::test]
async fn large_plan_edit_rewrites_only_affected_org_and_records_bytes() {
    check_large_plan(320).await;
}

/// Exercise the service's existing-plan path, independently of upload limits.
#[tokio::test]
#[ignore = "large-plan timing and restart check"]
async fn ten_thousand_tasks_preserve_links_and_assignments_after_restart() {
    check_large_plan(10_000).await;
}

async fn check_large_plan(task_count: usize) {
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store.clone());
    let large_project = project(701, 71, "large-plan");
    let unrelated = project(702, 72, "unrelated-plan");
    let resource_count = 24usize;
    let mut tasks = Vec::with_capacity(task_count);
    for index in 0..task_count {
        let mut entry = task(
            large_project.id,
            10_000 + index as u128,
            &format!("1.{}", index + 1),
        );
        if index > 0 {
            entry.dependencies.push(TaskDependency {
                predecessor_id: Uuid::from_u128(10_000 + (index - 1) as u128),
                dependency_type: DependencyType::FinishToStart,
                lag_days: 0,
                lag_working_ticks: Some(0),
            });
        }
        tasks.push(entry);
    }
    let resources: Vec<Resource> = (0..resource_count)
        .map(|index| {
            resource(
                large_project.id,
                20_000 + index as u128,
                &format!("Resource {index}"),
            )
        })
        .collect();
    let assignments: Vec<ResourceAssignment> = tasks
        .iter()
        .enumerate()
        .map(|(index, item)| {
            assignment(
                30_000 + index as u128,
                item,
                &resources[index % resource_count],
            )
        })
        .collect();
    let start = std::time::Instant::now();
    let imported = ok(
        service
            .import_data_durable_checked(
                import_result(
                    large_project.clone(),
                    tasks.clone(),
                    resources.clone(),
                    assignments.clone(),
                ),
                None,
            )
            .await,
    );
    let import_time = start.elapsed();
    let unrelated_task = task(unrelated.id, 40_001, "1");
    let unrelated_resource = resource(unrelated.id, 40_002, "Other crew");
    let unrelated_assignment = assignment(40_003, &unrelated_task, &unrelated_resource);
    let unrelated_import = ok(
        service
            .import_data_durable_checked(
                import_result(
                    unrelated.clone(),
                    vec![unrelated_task.clone()],
                    vec![unrelated_resource.clone()],
                    vec![unrelated_assignment.clone()],
                ),
                None,
            )
            .await,
    );
    let unrelated_write_count = store
        .writes()
        .iter()
        .filter(|record| record.org_ids.contains(&unrelated.organization_id))
        .count();
    let unrelated_revision = store.snapshot_revision(unrelated.organization_id);
    let writes_before_edit = store.writes().len();

    let edit_index = task_count / 2;
    let mut edited = tasks[edit_index].clone();
    edited.name = "Edited large-plan finish".to_string();
    edited.start_date = date(10);
    edited.end_date = date(12);
    edited.wbs = format!("1.{}-edited", edit_index + 1);
    let start = std::time::Instant::now();
    let acknowledged = ok(
        service
            .update_task_durable(edited.clone(), Some(imported.project.revision))
            .await,
    )
    .unwrap_or_else(|| panic!("large-plan task missing"));
    let edit_time = start.elapsed();
    let bytes_written = store.last_written_bytes();
    assert!(
        bytes_written > 50_000,
        "large-plan edit should record affected snapshot bytes, wrote {bytes_written}"
    );
    let writes = store.writes();
    assert_eq!(writes.len(), writes_before_edit + 1);
    let edit_write = writes
        .last()
        .cloned()
        .unwrap_or_else(|| panic!("large-plan edit write record missing"));
    assert_eq!(edit_write.org_ids, vec![large_project.organization_id]);
    assert_eq!(edit_write.bytes, bytes_written);
    assert_eq!(edit_write.revision, 2);
    assert_eq!(store.snapshot_revision(large_project.organization_id), Some(2));
    assert_eq!(store.snapshot_revision(unrelated.organization_id), unrelated_revision);
    assert_eq!(
        store
            .writes()
            .iter()
            .filter(|record| record.org_ids.contains(&unrelated.organization_id))
            .count(),
        unrelated_write_count,
        "unrelated organization snapshot must not be rewritten"
    );

    tasks[edit_index] = acknowledged;
    let mut expected_project = imported.project.clone();
    expected_project.revision = 2;
    let start = std::time::Instant::now();
    let restarted = ProjectService::with_test_store(store.clone());
    restarted.load_from_db().await;
    let reload_time = start.elapsed();
    eprintln!("tasks={task_count} import={import_time:?} edit={edit_time:?} reload={reload_time:?} snapshot_bytes={bytes_written}");
    assert_snapshot(
        &restarted,
        large_project.id,
        &expected_project,
        &tasks,
        &resources,
        &assignments,
    )
    .await;
    assert_snapshot(
        &restarted,
        unrelated.id,
        &unrelated_import.project,
        &[unrelated_task],
        &[unrelated_resource],
        &[unrelated_assignment],
    )
    .await;
}

#[tokio::test]
#[ignore = "full Project XML import at the task limit"]
async fn ten_thousand_xml_tasks_survive_durable_import() {
    use crate::import::{enforce_import_limits, ImportFormat, ImportOptions, ProjectImportService};
    use std::fmt::Write;

    let mut xml = String::from(
        r#"<Project xmlns="http://schemas.microsoft.com/project"><Name>Boundary</Name><StartDate>2026-09-07T00:00:00</StartDate><MinutesPerDay>480</MinutesPerDay><Tasks>"#,
    );
    for id in 1..=10_000 {
        write!(xml, "<Task><UID>{id}</UID><Name>Item {id}</Name><WBS>{id}</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T00:00:00</Start><Finish>2026-09-08T00:00:00</Finish><Duration>PT16H</Duration></Task>").expect("write fixture");
    }
    xml.push_str("</Tasks></Project>");
    let start = std::time::Instant::now();
    let parsed = ProjectImportService::new()
        .import(
            xml.as_bytes(),
            ImportOptions {
                format: ImportFormat::MsProjectXml,
                organization_id: Uuid::from_u128(71),
                owner_id: Uuid::from_u128(72),
                ..ImportOptions::default()
            },
        )
        .expect("bounded XML parses");
    enforce_import_limits(&parsed).expect("admitted at limit");
    assert_eq!(parsed.tasks.len(), 10_000);
    let tasks = parsed.tasks.clone();
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store.clone());
    let imported = ok(service.import_data_durable_checked(parsed, None).await);
    let restarted = ProjectService::with_test_store(store);
    restarted.load_from_db().await;
    assert_snapshot(&restarted, imported.project.id, &imported.project, &tasks, &[], &[]).await;
    eprintln!("tasks=10000 xml_bytes={} parse_save_reload={:?}", xml.len(), start.elapsed());
}

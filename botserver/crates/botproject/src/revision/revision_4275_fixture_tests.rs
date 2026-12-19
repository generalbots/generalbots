//! #4275 — shared fixture helpers plus fixture import regression.
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::import::{ImportFormat, ImportOptions, ImportResult, ProjectImportService};
use crate::types::*;

pub(super) const REVISION_A: &str = include_str!(
    "../../../../../botui/ui/suite/tests/fixtures/project/issue_4275_revision_a.xml"
);
pub(super) const REVISION_B: &str = include_str!(
    "../../../../../botui/ui/suite/tests/fixtures/project/issue_4275_revision_b.xml"
);
pub(super) const OTHER_PLAN: &str = include_str!(
    "../../../../../botui/ui/suite/tests/fixtures/project/issue_4275_other_plan.xml"
);

pub(super) fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("fixture date")
}

pub(super) fn import_format(content: &str, format: ImportFormat) -> ImportResult {
    ProjectImportService::new()
        .import(
            content.as_bytes(),
            ImportOptions {
                format,
                ..ImportOptions::default()
            },
        )
        .expect("fixture must import")
}

pub(super) fn import_xml(content: &str) -> ImportResult {
    import_format(content, ImportFormat::MsProjectXml)
}

pub(super) fn task_by_uid(tasks: &[ProjectTask], uid: i64) -> &ProjectTask {
    tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(uid))
        .unwrap_or_else(|| panic!("missing task UID {uid}"))
}

pub(super) fn parent_uid(tasks: &[ProjectTask], task: &ProjectTask) -> Option<i64> {
    task.parent_id.and_then(|parent_id| {
        tasks
            .iter()
            .find(|candidate| candidate.id == parent_id)
            .and_then(|candidate| candidate.meta.source.source_uid)
    })
}

pub(super) type TaskIdentity = (
    i64,
    String,
    String,
    Option<i64>,
    Option<u32>,
    u32,
    bool,
    bool,
    Option<NaiveDate>,
    Option<f32>,
    u8,
    Vec<DailyActualWork>,
);

pub(super) fn task_identity(result: &ImportResult) -> Vec<TaskIdentity> {
    let mut rows: Vec<TaskIdentity> = result
        .tasks
        .iter()
        .map(|task| {
            (
                task.meta.source.source_uid.unwrap_or_default(),
                task.name.clone(),
                task.wbs.clone(),
                parent_uid(&result.tasks, task),
                task.meta.source.sibling_order,
                task.outline_level,
                task.is_summary,
                task.is_milestone,
                task.actual_start,
                task.actual_hours,
                task.percent_complete,
                task.actual_work.clone(),
            )
        })
        .collect();
    rows.sort_by_key(|row| row.0);
    rows
}

pub(super) fn task_uids_in_order(tasks: &[ProjectTask]) -> Vec<i64> {
    tasks
        .iter()
        .filter_map(|task| task.meta.source.source_uid)
        .collect()
}

pub(super) fn record_local_actuals(task: &mut ProjectTask) {
    task.actual_hours = Some(6.0);
    task.actual_start = Some(date(2026, 9, 3));
    task.percent_complete = 25;
    task.status = TaskStatus::InProgress;
    task.actual_work = vec![DailyActualWork {
        date: date(2026, 9, 3),
        hours: 6.0,
    }];
}

pub(super) fn signed_off_baseline(task: &ProjectTask) -> ProjectBaselineSlot {
    let now = Utc::now();
    ProjectBaselineSlot {
        slot: 0,
        name: "Baseline".to_string(),
        revisions: vec![BaselineRevision {
            id: Uuid::new_v4(),
            revision: 1,
            author: "PM".to_string(),
            reason: "Signed-off milestone".to_string(),
            approval: BaselineApproval {
                approved: true,
                approved_by: "Owner".to_string(),
                approver_id: None,
                approved_at: now,
                effective_at: now,
            },
            captured_at: now,
            project_start: task.start_date,
            project_finish: Some(task.end_date),
            currency: "USD".to_string(),
            tasks: vec![BaselineTask {
                task_id: task.id,
                name: task.name.clone(),
                wbs: task.wbs.clone(),
                outline_level: task.outline_level,
                start_date: task.start_date,
                end_date: task.end_date,
                duration_days: task.duration_days,
                duration_working_minutes: task.duration_working_minutes,
                work_hours: task.estimated_hours.unwrap_or(0.0),
                actual_hours: 0.0,
                cost: 0.0,
                percent_complete: task.percent_complete,
                is_summary: task.is_summary,
                is_milestone: task.is_milestone,
                time_phased: Vec::new(),
            }],
            assignments: Vec::new(),
        }],
    }
}

/// Same JSON shape as `OrgSnapshot` in `project_snapshots`; simulating a
/// restart exercises the serializer/deserializer without a live database.
#[derive(Serialize, Deserialize)]
pub(super) struct RestartSnapshot {
    #[serde(default)]
    pub(super) revision: u64,
    pub(super) projects: Vec<Project>,
    pub(super) tasks: Vec<ProjectTask>,
    pub(super) resources: Vec<Resource>,
    pub(super) assignments: Vec<ResourceAssignment>,
}

pub(super) fn simulate_restart(
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
) -> RestartSnapshot {
    let snapshot = RestartSnapshot {
        revision: 1,
        projects: vec![project.clone()],
        tasks: tasks.to_vec(),
        resources: resources.to_vec(),
        assignments: assignments.to_vec(),
    };
    let payload = serde_json::to_string(&snapshot).expect("snapshot serializes");
    serde_json::from_str(&payload).expect("snapshot deserializes")
}

#[test]
fn issue_fixture_imports_uid_zero_hierarchy_numeric_wbs_and_typed_ids() {
    let result = import_xml(REVISION_A);
    assert!(result
        .warnings
        .iter()
        .any(|warning| warning.code == "SUMMARY_TASK_UID_ZERO"));
    assert_eq!(result.tasks.len(), 13);
    assert_eq!(result.stats.tasks_skipped, 1);
    assert_eq!(
        result.project.settings.source_plan_id.as_deref(),
        Some("plan-4275-alpha")
    );
    assert_eq!(result.project.settings.source_plan_uid, Some(5001));

    let summary = task_by_uid(&result.tasks, 100);
    assert!(summary.is_summary);
    assert_eq!(summary.task_type, TaskType::Summary);
    assert_eq!(summary.parent_id, None);
    let children: Vec<&ProjectTask> = result
        .tasks
        .iter()
        .filter(|task| task.parent_id == Some(summary.id))
        .collect();
    assert_eq!(children.len(), 12);
    for (index, child) in children.iter().enumerate() {
        assert_eq!(child.meta.source.sibling_order, Some(index as u32));
        assert_eq!(
            child.meta.source.source_plan_id.as_deref(),
            Some("plan-4275-alpha")
        );
        assert!(child.meta.source.source_uid.is_some());
    }

    let inspection_17 = task_by_uid(&result.tasks, 17);
    let inspection_402 = task_by_uid(&result.tasks, 402);
    assert_eq!(inspection_17.name, "Inspection");
    assert_eq!(inspection_402.name, "Inspection");
    assert_ne!(inspection_17.id, inspection_402.id);

    let wbs_1_2 = task_by_uid(&result.tasks, 402);
    let wbs_1_10 = task_by_uid(&result.tasks, 410);
    assert_eq!(wbs_1_2.wbs, "1.2");
    assert_eq!(wbs_1_10.wbs, "1.10");
    let position_1_2 = result.tasks.iter().position(|task| task.id == wbs_1_2.id);
    let position_1_10 = result
        .tasks
        .iter()
        .position(|task| task.id == wbs_1_10.id);
    assert!(position_1_2.expect("1.2 present") < position_1_10.expect("1.10 present"));
    assert!(
        wbs_1_2.meta.source.sibling_order.expect("sibling order")
            < wbs_1_10.meta.source.sibling_order.expect("sibling order")
    );

    let resource = result
        .resources
        .iter()
        .find(|resource| resource.meta.source.source_uid == Some(7))
        .expect("resource UID 7");
    assert_eq!(
        resource.meta.source.source_plan_id.as_deref(),
        Some("plan-4275-alpha")
    );
    let assignment = result
        .assignments
        .iter()
        .find(|assignment| assignment.meta.source.source_uid == Some(70))
        .expect("assignment UID 70");
    assert_eq!(assignment.task_id, inspection_402.id);
    assert_eq!(assignment.resource_id, resource.id);
    assert_eq!(
        assignment.meta.source.source_plan_id.as_deref(),
        Some("plan-4275-alpha")
    );
    let calendar = result
        .project
        .settings
        .calendars
        .iter()
        .find(|calendar| calendar.uid == Some(1))
        .expect("calendar UID 1");
    assert_eq!(
        calendar.source.source_plan_id.as_deref(),
        Some("plan-4275-alpha")
    );
    assert_eq!(calendar.source.source_uid, Some(1));
}

//! Shared fixtures for the #4273 runtime durability tests.

use super::*;
use crate::import::ImportStats;
use chrono::NaiveDate;

pub(crate) fn date(day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 1, day).unwrap_or(NaiveDate::MIN)
}

pub(crate) fn project(id: u128, org: u128, import_key: &str) -> Project {
    let mut settings = ProjectSettings::default();
    settings.import_key = Some(import_key.to_string());
    Project {
        id: Uuid::from_u128(id),
        organization_id: Uuid::from_u128(org),
        name: format!("Project {id}"),
        description: None,
        start_date: date(1),
        end_date: Some(date(25)),
        status: ProjectStatus::Active,
        owner_id: Uuid::from_u128(900),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        settings,
        status_date: None,
        revision: 0,
        baselines: Vec::new(),
        reporting_publications: Vec::new(),
        revision_rollbacks: Vec::new(),
    }
}

pub(crate) fn task(project_id: Uuid, id: u128, wbs: &str) -> ProjectTask {
    let offset = (id % 20) as u32;
    ProjectTask {
        id: Uuid::from_u128(id),
        project_id,
        parent_id: None,
        name: format!("Task {id}"),
        description: None,
        task_type: TaskType::Task,
        start_date: date(1 + offset),
        end_date: date(2 + offset),
        duration_days: 2,
        duration_working_minutes: Some(960),
        percent_complete: 0,
        status: TaskStatus::NotStarted,
        priority: TaskPriority::Normal,
        assigned_to: Vec::new(),
        dependencies: Vec::new(),
        estimated_hours: Some(16.0),
        actual_hours: None,
        cost: Some(160.0),
        notes: None,
        wbs: wbs.to_string(),
        outline_level: 1,
        is_milestone: false,
        is_summary: false,
        is_critical: false,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        actual_start: None,
        actual_finish: None,
        remaining_duration_days: None,
        remaining_work_hours: None,
        physical_percent_complete: None,
        percent_work_complete: None,
        actual_work: Vec::new(),
        fixed_cost: None,
        is_manual: None,
        meta: TaskMeta {
            source: SourceIdentity {
                source_plan_id: Some("plan-4273".to_string()),
                source_uid: Some(id as i64),
                sibling_order: Some(id as u32),
            },
            ..TaskMeta::default()
        },
    }
}

pub(crate) fn resource(project_id: Uuid, id: u128, name: &str) -> Resource {
    Resource {
        id: Uuid::from_u128(id),
        project_id,
        user_id: None,
        name: name.to_string(),
        resource_type: ResourceType::Work,
        email: None,
        max_units: 100.0,
        standard_rate: Some(10.0),
        overtime_rate: None,
        cost_per_use: None,
        calendar_id: None,
        created_at: Utc::now(),
        meta: ResourceMeta {
            source: SourceIdentity {
                source_plan_id: Some("plan-4273".to_string()),
                source_uid: Some(id as i64),
                sibling_order: None,
            },
            ..ResourceMeta::default()
        },
    }
}

pub(crate) fn assignment(id: u128, task: &ProjectTask, res: &Resource) -> ResourceAssignment {
    ResourceAssignment {
        id: Uuid::from_u128(id),
        task_id: task.id,
        resource_id: res.id,
        units: 50.0,
        work_hours: 8.0,
        start_date: task.start_date,
        end_date: task.end_date,
        cost: 80.0,
        meta: AssignmentMeta {
            source: SourceIdentity {
                source_plan_id: Some("plan-4273".to_string()),
                source_uid: Some(id as i64),
                sibling_order: None,
            },
            units_version: Some(crate::resource_units::units_version_for_type(
                res.resource_type,
            )),
            units_present: Some(true),
            work_present: Some(true),
            ..AssignmentMeta::default()
        },
    }
}

pub(crate) fn import_result(
    project: Project,
    tasks: Vec<ProjectTask>,
    resources: Vec<Resource>,
    assignments: Vec<ResourceAssignment>,
) -> ImportResult {
    ImportResult {
        project,
        tasks,
        resources,
        assignments,
        warnings: Vec::new(),
        errors: Vec::new(),
        stats: ImportStats {
            tasks_imported: 0,
            tasks_skipped: 0,
            resources_imported: 0,
            dependencies_imported: 0,
            assignments_imported: 0,
            custom_fields_imported: 0,
            import_duration_ms: 0,
        },
    }
}

pub(crate) fn ok<T>(result: Result<T, ProjectStoreError>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("expected durable commit, got {error}"),
    }
}

pub(crate) fn storage_message(result: Result<impl std::fmt::Debug, ProjectStoreError>) -> String {
    match result {
        Err(ProjectStoreError::Storage(message)) => message,
        other => panic!("expected Storage error, got {other:?}"),
    }
}

pub(crate) async fn assert_snapshot(
    service: &ProjectService,
    project_id: Uuid,
    expected_project: &Project,
    expected_tasks: &[ProjectTask],
    expected_resources: &[Resource],
    expected_assignments: &[ResourceAssignment],
) {
    let project = service
        .get_project(project_id)
        .await
        .unwrap_or_else(|| panic!("project {project_id} missing"));
    assert_eq!(project.revision, expected_project.revision);
    assert_eq!(project.name, expected_project.name);
    assert_eq!(project.organization_id, expected_project.organization_id);

    let tasks = service.get_tasks_for_project(project_id).await;
    assert_eq!(tasks.len(), expected_tasks.len(), "task count after reload");
    for expected in expected_tasks {
        let actual = tasks
            .iter()
            .find(|task| task.id == expected.id)
            .unwrap_or_else(|| panic!("task UID {} missing after reload", expected.id));
        assert_eq!(actual.meta.source.source_uid, expected.meta.source.source_uid);
        assert_eq!(actual.wbs, expected.wbs, "WBS for task {}", expected.id);
        assert_eq!(actual.name, expected.name);
        assert_eq!(actual.start_date, expected.start_date);
        assert_eq!(actual.end_date, expected.end_date);
        assert_eq!(actual.parent_id, expected.parent_id);
        let actual_links: Vec<(Uuid, DependencyType, i32, Option<i32>)> = actual
            .dependencies
            .iter()
            .map(|dep| {
                (
                    dep.predecessor_id,
                    dep.dependency_type,
                    dep.lag_days,
                    dep.lag_working_ticks,
                )
            })
            .collect();
        let expected_links: Vec<(Uuid, DependencyType, i32, Option<i32>)> = expected
            .dependencies
            .iter()
            .map(|dep| {
                (
                    dep.predecessor_id,
                    dep.dependency_type,
                    dep.lag_days,
                    dep.lag_working_ticks,
                )
            })
            .collect();
        assert_eq!(actual_links, expected_links, "links for task {}", expected.id);
    }

    let resources = service.get_resources_for_project(project_id).await;
    assert_eq!(resources.len(), expected_resources.len(), "resource count");
    for expected in expected_resources {
        let actual = resources
            .iter()
            .find(|res| res.id == expected.id)
            .unwrap_or_else(|| panic!("resource {} missing after reload", expected.id));
        assert_eq!(actual.name, expected.name);
    }

    let assignments = service.get_assignments_for_project(project_id).await;
    assert_eq!(
        assignments.len(),
        expected_assignments.len(),
        "assignment count"
    );
    let mut expected_per_task: HashMap<Uuid, usize> = HashMap::new();
    for item in expected_assignments {
        *expected_per_task.entry(item.task_id).or_insert(0) += 1;
    }
    for (task_id, count) in expected_per_task {
        let actual_count = assignments
            .iter()
            .filter(|item| item.task_id == task_id)
            .count();
        assert_eq!(actual_count, count, "assignment count for task {task_id}");
    }
    let expected_per_resource: HashMap<Uuid, usize> = {
        let mut counts = HashMap::new();
        for item in expected_assignments {
            *counts.entry(item.resource_id).or_insert(0) += 1;
        }
        counts
    };
    for (resource_id, count) in expected_per_resource {
        let actual_count = assignments
            .iter()
            .filter(|item| item.resource_id == resource_id)
            .count();
        assert_eq!(
            actual_count, count,
            "assignment count for resource {resource_id}"
        );
    }
}

pub(crate) fn two_task_plan() -> (Project, Vec<ProjectTask>, Vec<Resource>, Vec<ResourceAssignment>) {
    let project = project(101, 11, "plan-a");
    let first = task(project.id, 201, "1");
    let mut second = task(project.id, 202, "1.2");
    second.dependencies.push(TaskDependency {
        predecessor_id: first.id,
        dependency_type: DependencyType::FinishToStart,
        lag_days: 1,
        lag_working_ticks: Some(4_800),
    });
    let res = resource(project.id, 301, "Crew A");
    let assignments = vec![
        assignment(401, &first, &res),
        assignment(402, &second, &res),
    ];
    (project, vec![first, second], vec![res], assignments)
}


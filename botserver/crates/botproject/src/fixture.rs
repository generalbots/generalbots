//! Deterministic demo fixture for the Project app.
//!
//! The fixture is keyed by organization and branch so repeated boots or HTTP
//! retries never duplicate data, and two tenants/branches never share the same
//! project ids. It is stored through the normal staged durable snapshot path,
//! so it obeys the same optimistic revision and per-organization isolation as
//! user-created projects.

use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use crate::import::{ImportError, ImportResult, ImportStats, ImportWarning};
use crate::{
    AssignmentMeta, BaselineApproval, BaselineAssignment, BaselineRevision, BaselineTask,
    DependencyType, Project, ProjectBaselineSlot, ProjectSettings, ProjectStatus, ProjectTask,
    ProjectStoreError, Resource, ResourceAssignment, ResourceMeta, ResourceType, TaskDependency,
    TaskMeta, TaskPriority, TaskStatus, TaskType, TimePhasedValue, RESOURCE_UNITS_PERCENT_VERSION,
};

pub const DEMO_FIXTURE_NAME: &str = "Website Redesign";

#[derive(Debug, Clone)]
pub struct FixtureSeed {
    pub project: Project,
    pub tasks: Vec<ProjectTask>,
    pub resources: Vec<Resource>,
    pub assignments: Vec<ResourceAssignment>,
    pub created: bool,
}

fn stable_uuid(seed: &str, key: &str) -> Uuid {
    let mut lo: u64 = 0xcbf29ce484222325;
    let mut hi: u64 = 0x84222325cbf29ce4;
    for byte in seed.bytes().chain([0u8]).chain(key.bytes()) {
        lo ^= u64::from(byte);
        lo = lo.wrapping_mul(0x100000001b3);
        hi ^= u64::from(byte);
        hi = hi.wrapping_mul(0x100000001b3);
        hi = hi.rotate_left(13);
    }
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&lo.to_be_bytes());
    bytes[8..].copy_from_slice(&hi.to_be_bytes());
    Uuid::from_bytes(bytes)
}

fn fixture_date(year: i32, month: u32, day: u32) -> Result<NaiveDate, ProjectStoreError> {
    NaiveDate::from_ymd_opt(year, month, day)
        .ok_or_else(|| ProjectStoreError::Storage("fixture date is invalid".to_string()))
}

fn fixture_timestamp() -> Result<DateTime<Utc>, ProjectStoreError> {
    DateTime::<Utc>::from_timestamp(1_767_225_600, 0)
        .ok_or_else(|| ProjectStoreError::Storage("fixture timestamp is invalid".to_string()))
}

fn fixture_scope_key(organization_id: Uuid, branch_id: Uuid) -> String {
    format!("project-fixture:{organization_id}:{branch_id}")
}

struct TaskSpec<'a> {
    name: &'a str,
    wbs: &'a str,
    start_date: NaiveDate,
    end_date: NaiveDate,
    duration_days: u32,
    percent_complete: u8,
    milestone: bool,
}

fn fixture_task(
    seed: &str,
    project_id: Uuid,
    key: &str,
    spec: TaskSpec<'_>,
    timestamp: DateTime<Utc>,
) -> ProjectTask {
    let TaskSpec {
        name,
        wbs,
        start_date,
        end_date,
        duration_days,
        percent_complete,
        milestone,
    } = spec;
    let status = if percent_complete >= 100 {
        TaskStatus::Completed
    } else if percent_complete > 0 {
        TaskStatus::InProgress
    } else {
        TaskStatus::NotStarted
    };
    let task_type = if milestone {
        TaskType::Milestone
    } else {
        TaskType::Task
    };
    ProjectTask {
        id: stable_uuid(seed, key),
        project_id,
        parent_id: None,
        name: name.to_string(),
        description: None,
        task_type,
        start_date,
        end_date,
        duration_days,
        duration_working_minutes: Some(duration_days.saturating_mul(480)),
        percent_complete,
        status,
        priority: if milestone {
            TaskPriority::High
        } else {
            TaskPriority::Normal
        },
        assigned_to: Vec::new(),
        dependencies: Vec::new(),
        estimated_hours: if milestone {
            None
        } else {
            Some((duration_days.max(1) as f32) * 8.0)
        },
        actual_hours: None,
        cost: None,
        notes: None,
        wbs: wbs.to_string(),
        outline_level: 1,
        is_milestone: milestone,
        is_summary: false,
        is_critical: false,
        created_at: timestamp,
        updated_at: timestamp,
        actual_start: None,
        actual_finish: None,
        remaining_duration_days: None,
        remaining_work_hours: None,
        physical_percent_complete: None,
        percent_work_complete: None,
        actual_work: Vec::new(),
        fixed_cost: None,
        is_manual: Some(false),
        meta: TaskMeta {
            deadline: milestone.then_some(end_date),
            ..TaskMeta::default()
        },
    }
}

fn fixture_resource(
    seed: &str,
    project_id: Uuid,
    key: &str,
    name: &str,
    max_units: f32,
    rate: f64,
    timestamp: DateTime<Utc>,
) -> Resource {
    Resource {
        id: stable_uuid(seed, key),
        project_id,
        user_id: None,
        name: name.to_string(),
        resource_type: ResourceType::Work,
        email: None,
        max_units,
        standard_rate: Some(rate),
        overtime_rate: None,
        cost_per_use: None,
        calendar_id: None,
        created_at: timestamp,
        meta: ResourceMeta {
            units_version: Some(RESOURCE_UNITS_PERCENT_VERSION),
            ..ResourceMeta::default()
        },
    }
}

fn fixture_assignment(
    seed: &str,
    key: &str,
    task: &ProjectTask,
    resource: &Resource,
    units: f32,
    work_hours: f32,
) -> ResourceAssignment {
    let cost = f64::from(work_hours) * resource.standard_rate.unwrap_or(0.0);
    ResourceAssignment {
        id: stable_uuid(seed, key),
        task_id: task.id,
        resource_id: resource.id,
        units,
        work_hours,
        start_date: task.start_date,
        end_date: task.end_date,
        cost,
        meta: AssignmentMeta {
            units_version: Some(RESOURCE_UNITS_PERCENT_VERSION),
            units_present: Some(true),
            work_present: Some(work_hours > 0.0),
            ..AssignmentMeta::default()
        },
    }
}

fn fixture_baseline(
    seed: &str,
    project: &Project,
    tasks: &[ProjectTask],
    resources: &[Resource],
    assignments: &[ResourceAssignment],
    owner_id: Uuid,
    timestamp: DateTime<Utc>,
) -> ProjectBaselineSlot {
    let baseline_tasks = tasks
        .iter()
        .map(|task| {
            let work_hours = task.estimated_hours.unwrap_or(0.0);
            let cost = assignments
                .iter()
                .filter(|assignment| assignment.task_id == task.id)
                .map(|assignment| assignment.cost)
                .sum();
            BaselineTask {
                task_id: task.id,
                name: task.name.clone(),
                wbs: task.wbs.clone(),
                outline_level: task.outline_level,
                start_date: task.start_date,
                end_date: task.end_date,
                duration_days: task.duration_days,
                duration_working_minutes: task.duration_working_minutes,
                work_hours,
                actual_hours: task.actual_hours.unwrap_or(0.0),
                cost,
                percent_complete: task.percent_complete,
                is_summary: task.is_summary,
                is_milestone: task.is_milestone,
                time_phased: vec![TimePhasedValue {
                    date: task.start_date,
                    planned_work_hours: work_hours,
                    actual_work_hours: 0.0,
                    planned_cost: cost,
                    earned_cost: 0.0,
                    actual_cost: 0.0,
                }],
            }
        })
        .collect();
    let baseline_assignments = assignments
        .iter()
        .map(|assignment| {
            let resource = resources
                .iter()
                .find(|resource| resource.id == assignment.resource_id);
            BaselineAssignment {
                assignment_id: assignment.id,
                task_id: assignment.task_id,
                resource_id: assignment.resource_id,
                resource_name: resource
                    .map(|value| value.name.clone())
                    .unwrap_or_else(|| assignment.resource_id.to_string()),
                units: assignment.units,
                work_hours: assignment.work_hours,
                cost: assignment.cost,
                start_date: assignment.start_date,
                end_date: assignment.end_date,
                standard_rate: resource.and_then(|value| value.standard_rate),
                overtime_rate: resource.and_then(|value| value.overtime_rate),
            }
        })
        .collect();
    ProjectBaselineSlot {
        slot: 0,
        name: "Initial baseline".to_string(),
        revisions: vec![BaselineRevision {
            id: stable_uuid(seed, "baseline:revision"),
            revision: 1,
            author: "Sample Owner".to_string(),
            reason: "Deterministic demo baseline".to_string(),
            approval: BaselineApproval {
                approved: true,
                approved_by: "Sample Owner".to_string(),
                approver_id: Some(owner_id),
                approved_at: timestamp,
                effective_at: timestamp,
            },
            captured_at: timestamp,
            project_start: project.start_date,
            project_finish: project.end_date,
            currency: project.settings.currency.clone(),
            tasks: baseline_tasks,
            assignments: baseline_assignments,
        }],
    }
}

/// Build the deterministic fixture rows for one organization + branch scope.
pub fn build_demo_fixture(
    organization_id: Uuid,
    branch_id: Uuid,
    owner_id: Uuid,
) -> Result<FixtureSeed, ProjectStoreError> {
    if organization_id.is_nil() || branch_id.is_nil() || owner_id.is_nil() {
        return Err(ProjectStoreError::Storage(
            "fixture requires organization, branch and owner scope".to_string(),
        ));
    }
    let scope = fixture_scope_key(organization_id, branch_id);
    let key = format!("{scope}:data");
    let project_id = stable_uuid(&key, "project");
    let timestamp = fixture_timestamp()?;
    let start = fixture_date(2026, 1, 5)?;
    let design_start = fixture_date(2026, 1, 12)?;
    let design_end = fixture_date(2026, 1, 23)?;
    let build_start = fixture_date(2026, 1, 26)?;
    let build_end = fixture_date(2026, 2, 13)?;
    let launch_date = fixture_date(2026, 2, 16)?;

    let settings = ProjectSettings {
        import_key: Some(scope),
        source_plan_id: Some(format!("fixture:{branch_id}")),
        ..ProjectSettings::default()
    };
    let mut project = Project {
        id: project_id,
        organization_id,
        name: DEMO_FIXTURE_NAME.to_string(),
        description: Some("Deterministic demo project fixture".to_string()),
        start_date: start,
        end_date: Some(launch_date),
        status: ProjectStatus::Active,
        owner_id,
        created_at: timestamp,
        updated_at: timestamp,
        settings,
        status_date: None,
        revision: 0,
        baselines: Vec::new(),
        reporting_publications: Vec::new(),
        revision_rollbacks: Vec::new(),
    };

    let planning = fixture_task(
        &key,
        project_id,
        "task:planning",
        TaskSpec {
            name: "Planning",
            wbs: "1",
            start_date: start,
            end_date: fixture_date(2026, 1, 9)?,
            duration_days: 5,
            percent_complete: 100,
            milestone: false,
        },
        timestamp,
    );
    let mut design = fixture_task(
        &key,
        project_id,
        "task:design",
        TaskSpec {
            name: "Design",
            wbs: "2",
            start_date: design_start,
            end_date: design_end,
            duration_days: 10,
            percent_complete: 50,
            milestone: false,
        },
        timestamp,
    );
    let mut build = fixture_task(
        &key,
        project_id,
        "task:build",
        TaskSpec {
            name: "Build",
            wbs: "3",
            start_date: build_start,
            end_date: build_end,
            duration_days: 15,
            percent_complete: 0,
            milestone: false,
        },
        timestamp,
    );
    let mut launch = fixture_task(
        &key,
        project_id,
        "task:launch",
        TaskSpec {
            name: "Launch",
            wbs: "4",
            start_date: launch_date,
            end_date: launch_date,
            duration_days: 0,
            percent_complete: 0,
            milestone: true,
        },
        timestamp,
    );

    design.dependencies.push(TaskDependency {
        predecessor_id: planning.id,
        dependency_type: DependencyType::FinishToStart,
        lag_days: 0,
        lag_working_ticks: None,
    });
    build.dependencies.push(TaskDependency {
        predecessor_id: design.id,
        dependency_type: DependencyType::FinishToStart,
        lag_days: 0,
        lag_working_ticks: None,
    });
    launch.dependencies.push(TaskDependency {
        predecessor_id: build.id,
        dependency_type: DependencyType::FinishToStart,
        lag_days: 0,
        lag_working_ticks: None,
    });

    let alice = fixture_resource(&key, project_id, "resource:alice", "Alice", 100.0, 75.0, timestamp);
    let bruno = fixture_resource(&key, project_id, "resource:bruno", "Bruno", 50.0, 60.0, timestamp);
    let planning_assignment = fixture_assignment(&key, "assignment:planning:alice", &planning, &alice, 50.0, 20.0);
    let design_assignment = fixture_assignment(&key, "assignment:design:alice", &design, &alice, 50.0, 40.0);
    let build_assignment = fixture_assignment(&key, "assignment:build:bruno", &build, &bruno, 100.0, 120.0);

    design.assigned_to.push(alice.id);
    build.assigned_to.push(bruno.id);
    let tasks = vec![planning, design, build, launch];
    let resources = vec![alice, bruno];
    let assignments = vec![planning_assignment, design_assignment, build_assignment];
    project.settings.contractual_milestone_id = tasks
        .iter()
        .find(|task| task.is_milestone)
        .map(|task| task.id);
    project.baselines = vec![fixture_baseline(
        &key,
        &project,
        &tasks,
        &resources,
        &assignments,
        owner_id,
        timestamp,
    )];

    Ok(FixtureSeed {
        project,
        tasks,
        resources,
        assignments,
        created: false,
    })
}

impl crate::ProjectService {
    /// Ensure the deterministic Project demo fixture exists for this
    /// organization/branch scope. Repeating the call returns the stored rows
    /// without creating a new revision.
    pub async fn seed_demo_fixture(
        &self,
        organization_id: Uuid,
        branch_id: Uuid,
        owner_id: Uuid,
    ) -> Result<FixtureSeed, ProjectStoreError> {
        let scope = fixture_scope_key(organization_id, branch_id);
        let mut seed = build_demo_fixture(organization_id, branch_id, owner_id)?;
        seed.created = false;
        let mut existing = self.get_project(seed.project.id).await;
        if existing.is_none() {
            existing = self
                .get_projects_for_organization(organization_id)
                .await
                .into_iter()
                .find(|project| {
                    project.settings.import_key.as_deref() == Some(scope.as_str())
                });
        }
        if let Some(existing) = existing {
            let tasks = self.get_tasks_for_project(existing.id).await;
            let resources = self.get_resources_for_project(existing.id).await;
            let assignments = self.get_assignments_for_project(existing.id).await;
            return Ok(FixtureSeed {
                project: existing,
                tasks,
                resources,
                assignments,
                created: false,
            });
        }
        let dependencies_imported = seed
            .tasks
            .iter()
            .map(|task| task.dependencies.len() as u32)
            .sum();
        let task_count = seed.tasks.len() as u32;
        let resource_count = seed.resources.len() as u32;
        let assignment_count = seed.assignments.len() as u32;
        let result = ImportResult {
            project: seed.project.clone(),
            tasks: seed.tasks.clone(),
            resources: seed.resources.clone(),
            assignments: seed.assignments.clone(),
            warnings: Vec::<ImportWarning>::new(),
            errors: Vec::<ImportError>::new(),
            stats: ImportStats {
                tasks_imported: task_count,
                tasks_skipped: 0,
                resources_imported: resource_count,
                dependencies_imported,
                assignments_imported: assignment_count,
                custom_fields_imported: 0,
                import_duration_ms: 0,
            },
        };
        let stored = self.import_data_durable(result).await?;
        Ok(FixtureSeed {
            project: stored.project,
            tasks: stored.tasks,
            resources: stored.resources,
            assignments: stored.assignments,
            created: true,
        })
    }
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod fixture_tests;

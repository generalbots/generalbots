//! Idempotent growth-plan publication into the Project app's durable snapshot.
//!
//! The Project app owns `project_snapshots.payload` (`OrgSnapshot` JSONB).
//! Growth-plan publication inserts missing projects/project tasks by stable id
//! and never overwrites existing rows, so recovery and retries preserve
//! pre-existing, shared or subsequently edited work.

use super::OrgSnapshot;
use super::*;
use diesel::sql_types::{Jsonb, Text, Uuid as SqlUuid};
use diesel::{OptionalExtension, PgConnection, RunQueryDsl};

#[derive(Default)]
pub struct PublishedMergeOutcome {
    pub changed: bool,
    pub inserted_projects: Vec<Uuid>,
    pub inserted_tasks: Vec<Uuid>,
}

#[derive(QueryableByName)]
struct SnapshotRow {
    #[diesel(sql_type = Jsonb)]
    payload: serde_json::Value,
}

/// Pure snapshot merge used by the DB writer and unit tests. Existing project
/// and task ids are kept untouched; only missing stable ids are appended.
pub(crate) fn merge_published_snapshot(
    snapshot: &mut OrgSnapshot,
    org_id: Uuid,
    projects: &[Project],
    tasks: &[ProjectTask],
) -> Result<PublishedMergeOutcome, ProjectStoreError> {
    let mut outcome = PublishedMergeOutcome::default();
    for project in projects {
        if project.organization_id != org_id {
            return Err(ProjectStoreError::Storage(
                "published project organization mismatch".to_string(),
            ));
        }
        if snapshot.projects.iter().any(|existing| existing.id == project.id) {
            continue;
        }
        snapshot.projects.push(project.clone());
        outcome.inserted_projects.push(project.id);
        outcome.changed = true;
    }
    let known: std::collections::HashSet<Uuid> =
        snapshot.projects.iter().map(|project| project.id).collect();
    for task in tasks {
        if !known.contains(&task.project_id) {
            return Err(ProjectStoreError::NotFound);
        }
        if snapshot.tasks.iter().any(|existing| existing.id == task.id) {
            continue;
        }
        snapshot.tasks.push(task.clone());
        outcome.inserted_tasks.push(task.id);
        outcome.changed = true;
    }
    if outcome.changed {
        snapshot.revision = snapshot.revision.saturating_add(1);
    }
    Ok(outcome)
}

/// Durable synchronous upsert callable from another crate's existing DB
/// transaction. Locks the organization snapshot row, preserves untouched
/// records and only writes when a new stable id is added.
pub fn merge_published_items(
    conn: &mut PgConnection,
    org_id: Uuid,
    projects: &[Project],
    tasks: &[ProjectTask],
) -> Result<PublishedMergeOutcome, ProjectStoreError> {
    let lock_key = format!("project-publish:{org_id}");
    diesel::sql_query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind::<Text, _>(&lock_key)
        .execute(conn)?;
    let existing = diesel::sql_query(
        "SELECT payload FROM project_snapshots WHERE org_id = $1 FOR UPDATE",
    )
    .bind::<SqlUuid, _>(org_id)
    .get_result::<SnapshotRow>(conn)
    .optional()?;
    let mut snapshot: OrgSnapshot = match existing {
        Some(row) => serde_json::from_value(row.payload).map_err(|error| {
            ProjectStoreError::Storage(format!("project snapshot parse failed: {error}"))
        })?,
        None => OrgSnapshot::default(),
    };
    let outcome = merge_published_snapshot(&mut snapshot, org_id, projects, tasks)?;
    if !outcome.changed {
        return Ok(outcome);
    }
    let payload = serde_json::to_value(&snapshot).map_err(|error| {
        ProjectStoreError::Storage(format!("project snapshot serialization failed: {error}"))
    })?;
    diesel::sql_query(
        "INSERT INTO project_snapshots (org_id, payload, updated_at) \
         VALUES ($1, $2, NOW()) \
         ON CONFLICT (org_id) DO UPDATE SET payload = EXCLUDED.payload, updated_at = NOW()",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<Jsonb, _>(payload)
    .execute(conn)?;
    Ok(outcome)
}

static LIVE_SERVICES: std::sync::OnceLock<
    std::sync::Mutex<Vec<std::sync::Weak<ProjectService>>>,
> = std::sync::OnceLock::new();

fn live_services() -> &'static std::sync::Mutex<Vec<std::sync::Weak<ProjectService>>> {
    LIVE_SERVICES.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

/// Called by the Project router builder so in-process API reads see rows
/// inserted directly into `project_snapshots` by goals publication.
pub fn register_live_service(service: &Arc<ProjectService>) {
    if let Ok(mut list) = live_services().lock() {
        list.retain(|entry| entry.strong_count() > 0);
        list.push(Arc::downgrade(service));
    }
}

/// Refresh registered Project services from durable snapshots after a
/// cross-crate publication commit. No-op when no Project service is mounted.
pub async fn sync_registered_services_from_db() {
    let services: Vec<Arc<ProjectService>> = match live_services().lock() {
        Ok(mut list) => {
            list.retain(|entry| entry.strong_count() > 0);
            list.iter().filter_map(std::sync::Weak::upgrade).collect()
        }
        Err(_) => Vec::new(),
    };
    for service in services {
        service.load_from_db().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn sample_project(id: Uuid, org_id: Uuid, name: &str) -> Project {
        Project {
            id,
            organization_id: org_id,
            name: name.to_string(),
            description: None,
            start_date: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap_or_default(),
            end_date: None,
            status: ProjectStatus::Planning,
            owner_id: Uuid::nil(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: ProjectSettings::default(),
            revision: 1,
            status_date: None,
            baselines: Vec::new(),
            reporting_publications: Vec::new(),
            revision_rollbacks: Vec::new(),
        }
    }

    fn sample_task(id: Uuid, project_id: Uuid) -> ProjectTask {
        ProjectTask {
            id,
            project_id,
            parent_id: None,
            name: "Task".to_string(),
            description: None,
            task_type: TaskType::Task,
            start_date: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap_or_default(),
            end_date: chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap_or_default(),
            duration_days: 1,
            duration_working_minutes: None,
            percent_complete: 0,
            status: TaskStatus::NotStarted,
            priority: TaskPriority::Normal,
            assigned_to: Vec::new(),
            dependencies: Vec::new(),
            estimated_hours: Some(8.0),
            actual_hours: None,
            cost: None,
            notes: None,
            wbs: "1.1".to_string(),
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
            meta: TaskMeta::default(),
        }
    }

    #[test]
    fn merge_is_idempotent_and_preserves_existing_records() {
        let org_id = Uuid::new_v4();
        let project_id = Uuid::new_v4();
        let task_id = Uuid::new_v4();
        let mut snapshot = OrgSnapshot::default();
        let project = sample_project(project_id, org_id, "Growth project");
        let task = sample_task(task_id, project_id);
        let first = merge_published_snapshot(
            &mut snapshot,
            org_id,
            std::slice::from_ref(&project),
            std::slice::from_ref(&task),
        );
        assert!(matches!(first, Ok(ref value) if value.changed));
        assert_eq!(snapshot.revision, 1);
        let second = merge_published_snapshot(
            &mut snapshot,
            org_id,
            std::slice::from_ref(&project),
            std::slice::from_ref(&task),
        );
        assert!(matches!(second, Ok(ref value) if !value.changed));
        assert_eq!(snapshot.projects.len(), 1);
        assert_eq!(snapshot.tasks.len(), 1);

        let mut edited = project;
        edited.name = "Edited later".to_string();
        let third = merge_published_snapshot(
            &mut snapshot,
            org_id,
            std::slice::from_ref(&edited),
            &[],
        );
        assert!(matches!(third, Ok(ref value) if !value.changed));
        assert_eq!(snapshot.projects[0].name, "Growth project");
        assert_eq!(snapshot.revision, 1);
    }

    #[test]
    fn merge_rejects_task_without_project_and_rejects_wrong_org() {
        let org_id = Uuid::new_v4();
        let mut snapshot = OrgSnapshot::default();
        let task = sample_task(Uuid::new_v4(), Uuid::new_v4());
        assert!(matches!(
            merge_published_snapshot(&mut snapshot, org_id, &[], &[task]),
            Err(ProjectStoreError::NotFound)
        ));
        let wrong = sample_project(Uuid::new_v4(), Uuid::new_v4(), "Wrong org");
        assert!(matches!(
            merge_published_snapshot(&mut snapshot, org_id, &[wrong], &[]),
            Err(ProjectStoreError::Storage(_))
        ));
        assert_eq!(snapshot.revision, 0);
    }
}

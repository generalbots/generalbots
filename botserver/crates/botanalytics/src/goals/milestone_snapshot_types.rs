//! #4270 — committed Project snapshot projection for milestone links.
//!
//! The goals crate reads `project_snapshots` JSON directly instead of sharing
//! the project service's process cache. Every field here is optional/defaulted
//! so older snapshots keep deserializing while a durable UUID or `source_uid`
//! resolves the same milestone across edits, reordering and revisions.

use chrono::NaiveDate;
use serde::Deserialize;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct OrgProjectSnapshot {
    pub projects: Vec<SnapshotProject>,
    pub tasks: Vec<SnapshotTask>,
    pub resources: Vec<SnapshotResource>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct SnapshotProject {
    pub id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub name: Option<String>,
    pub owner_id: Option<Uuid>,
    pub revision: u64,
    pub baselines: Vec<SnapshotBaselineSlot>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct SnapshotTask {
    pub id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub name: Option<String>,
    pub task_type: Option<String>,
    pub end_date: Option<String>,
    pub percent_complete: Option<u8>,
    pub status: Option<String>,
    pub wbs: Option<String>,
    pub outline_level: Option<u32>,
    pub is_milestone: Option<bool>,
    pub assigned_to: Vec<Uuid>,
    pub dependencies: Vec<SnapshotDependency>,
    pub actual_finish: Option<String>,
    pub meta: Option<SnapshotTaskMeta>,
    pub source_uid: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct SnapshotTaskMeta {
    pub source_uid: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct SnapshotDependency {
    pub predecessor_id: Option<Uuid>,
    pub dependency_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct SnapshotResource {
    pub id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct SnapshotBaselineSlot {
    pub revisions: Vec<SnapshotBaselineRevision>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct SnapshotBaselineRevision {
    pub revision: u32,
    pub approval: Option<SnapshotBaselineApproval>,
    pub tasks: Vec<SnapshotBaselineTask>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct SnapshotBaselineApproval {
    pub approved: bool,
    pub approved_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
pub struct SnapshotBaselineTask {
    pub task_id: Option<Uuid>,
    pub wbs: Option<String>,
    pub end_date: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LoadedProject {
    pub id: Uuid,
    pub organization_id: Option<Uuid>,
    pub name: String,
    pub owner_id: Option<Uuid>,
    pub revision: u64,
    pub baselines: Vec<SnapshotBaselineSlot>,
    pub tasks: Vec<SnapshotTask>,
    pub resources: Vec<SnapshotResource>,
}

impl LoadedProject {
    pub fn tasks_by_id(&self) -> HashMap<Uuid, &SnapshotTask> {
        self.tasks
            .iter()
            .filter_map(|task| task.id.map(|id| (id, task)))
            .collect()
    }

    pub fn resource_names(&self) -> HashMap<Uuid, String> {
        self.resources
            .iter()
            .filter_map(|resource| {
                let id = resource.id?;
                let name = resource
                    .name
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())?;
                Some((id, name.to_string()))
            })
            .collect()
    }
}

pub fn parse_org_snapshot(payload: &serde_json::Value) -> Option<OrgProjectSnapshot> {
    match serde_json::from_value::<OrgProjectSnapshot>(payload.clone()) {
        Ok(snapshot) => Some(snapshot),
        Err(error) => {
            log::warn!("goals milestone snapshot parse failed: {error}");
            None
        }
    }
}

pub fn extract_loaded_project(org: &OrgProjectSnapshot, project_id: Uuid) -> Option<LoadedProject> {
    let project = org
        .projects
        .iter()
        .find(|project| project.id == Some(project_id))?
        .clone();
    let tasks = org
        .tasks
        .iter()
        .filter(|task| task.project_id == Some(project_id))
        .cloned()
        .collect();
    let resources = org
        .resources
        .iter()
        .filter(|resource| resource.project_id.is_none() || resource.project_id == Some(project_id))
        .cloned()
        .collect();
    Some(LoadedProject {
        id: project_id,
        organization_id: project.organization_id,
        name: project
            .name
            .clone()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "Project".to_string()),
        owner_id: project.owner_id,
        revision: project.revision,
        baselines: project.baselines.clone(),
        tasks,
        resources,
    })
}

pub fn task_id(task: &SnapshotTask) -> Option<Uuid> {
    task.id.filter(|id| !id.is_nil())
}

pub fn task_name(task: &SnapshotTask) -> String {
    task.name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| "Milestone".to_string())
}

pub fn task_source_uid(task: &SnapshotTask) -> Option<i64> {
    task.meta
        .as_ref()
        .and_then(|meta| meta.source_uid)
        .or(task.source_uid)
}

pub fn is_milestone_task(task: &SnapshotTask) -> bool {
    task.is_milestone.unwrap_or(false)
        || task
            .task_type
            .as_deref()
            .map(|kind| kind.eq_ignore_ascii_case("milestone"))
            .unwrap_or(false)
}

pub fn task_percent(task: &SnapshotTask) -> u8 {
    task.percent_complete.unwrap_or(0).min(100)
}

pub fn task_work_complete(task: &SnapshotTask) -> bool {
    task_percent(task) >= 100
        || task
            .status
            .as_deref()
            .map(|status| {
                let status = status.trim().to_ascii_lowercase();
                status == "completed" || status == "done"
            })
            .unwrap_or(false)
        || task
            .actual_finish
            .as_deref()
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false)
}

pub fn resolve_milestone_task(
    project: &LoadedProject,
    milestone_id: Uuid,
    source_uid: Option<i64>,
) -> Option<&SnapshotTask> {
    if let Some(task) = project
        .tasks
        .iter()
        .find(|task| task.id == Some(milestone_id))
    {
        return Some(task);
    }
    let uid = source_uid?;
    project
        .tasks
        .iter()
        .find(|task| is_milestone_task(task) && task_source_uid(task) == Some(uid))
}

pub fn latest_approved_baseline_finish(
    project: &LoadedProject,
    task_id: Uuid,
    wbs: Option<&str>,
) -> Option<String> {
    let wanted_wbs = wbs.map(str::trim).filter(|value| !value.is_empty());
    let mut best: Option<(String, String)> = None;
    for slot in &project.baselines {
        let mut revisions: Vec<&SnapshotBaselineRevision> = slot
            .revisions
            .iter()
            .filter(|revision| {
                revision
                    .approval
                    .as_ref()
                    .map(|approval| approval.approved)
                    .unwrap_or(false)
            })
            .collect();
        revisions.sort_by_key(|revision| revision.revision);
        let Some(revision) = revisions.last() else {
            continue;
        };
        let task = revision
            .tasks
            .iter()
            .find(|task| task.task_id == Some(task_id))
            .or_else(|| {
                wanted_wbs.and_then(|wanted| {
                    revision.tasks.iter().find(|task| {
                        task.wbs
                            .as_deref()
                            .map(|value| value.trim().eq_ignore_ascii_case(wanted))
                            .unwrap_or(false)
                    })
                })
            });
        let Some(task) = task else {
            continue;
        };
        let Some(finish) = task
            .end_date
            .clone()
            .filter(|value| !value.trim().is_empty())
        else {
            continue;
        };
        let stamp = revision
            .approval
            .as_ref()
            .and_then(|approval| approval.approved_at.clone())
            .unwrap_or_default();
        let replace = best
            .as_ref()
            .map(|(current_stamp, _)| stamp.as_str() > current_stamp.as_str())
            .unwrap_or(true);
        if replace {
            best = Some((stamp, finish));
        }
    }
    best.map(|(_, finish)| finish)
}

pub fn task_owner(task: &SnapshotTask, project: &LoadedProject) -> (Option<String>, Vec<Uuid>) {
    let names = project.resource_names();
    let mut owner_ids = Vec::new();
    let mut labels = Vec::new();
    for id in &task.assigned_to {
        owner_ids.push(*id);
        if let Some(name) = names.get(id) {
            labels.push(name.clone());
        }
    }
    if labels.is_empty() {
        (None, owner_ids)
    } else {
        (Some(labels.join(", ")), owner_ids)
    }
}

pub fn parse_date(value: Option<&str>) -> Option<NaiveDate> {
    let raw = value?.trim();
    if raw.is_empty() {
        return None;
    }
    let head = match raw.char_indices().nth(10) {
        Some((index, _)) => &raw[..index],
        None => raw,
    };
    NaiveDate::parse_from_str(head, "%Y-%m-%d").ok()
}

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use crate::import::ImportResult;
use crate::types::{Project, Resource, ResourceAssignment};

pub(super) fn merge_entities(
    current_project: &Project,
    plan_id: &Option<String>,
    allow_match: bool,
    current_resources: &[Resource],
    current_assignments: &[ResourceAssignment],
    incoming: &ImportResult,
    final_task_id_by_incoming_id: &HashMap<Uuid, Uuid>,
    final_task_ids: &HashSet<Uuid>,
) -> (Vec<Resource>, Vec<ResourceAssignment>) {
    let mut current_resources_by_uid: HashMap<i64, &Resource> = HashMap::new();
    for resource in current_resources {
        if let Some(uid) = resource.meta.source.source_uid {
            current_resources_by_uid.entry(uid).or_insert(resource);
        }
    }
    let mut duplicate_resource_uids: HashSet<i64> = HashSet::new();
    {
        let mut seen: HashSet<i64> = HashSet::new();
        for resource in &incoming.resources {
            if let Some(uid) = resource.meta.source.source_uid {
                if !seen.insert(uid) {
                    duplicate_resource_uids.insert(uid);
                }
            }
        }
    }
    let mut final_resource_id_by_incoming_id: HashMap<Uuid, Uuid> = HashMap::new();
    let mut matched_resource_ids: HashSet<Uuid> = HashSet::new();
    let mut seen_incoming_resource_uids: HashSet<i64> = HashSet::new();
    for resource in &incoming.resources {
        let uid = resource.meta.source.source_uid;
        if let Some(value) = uid {
            if duplicate_resource_uids.contains(&value)
                && !seen_incoming_resource_uids.insert(value)
            {
                continue;
            }
        }
        let matched = if allow_match {
            uid.and_then(|value| current_resources_by_uid.get(&value).copied())
        } else {
            None
        };
        if let Some(current) = matched {
            matched_resource_ids.insert(current.id);
            final_resource_id_by_incoming_id.insert(resource.id, current.id);
        } else {
            final_resource_id_by_incoming_id.insert(resource.id, resource.id);
        }
    }

    let mut next_resources: Vec<Resource> = Vec::new();
    let mut seen_output_resource_uids: HashSet<i64> = HashSet::new();
    for incoming_resource in &incoming.resources {
        let uid = incoming_resource.meta.source.source_uid;
        if let Some(value) = uid {
            if duplicate_resource_uids.contains(&value)
                && !seen_output_resource_uids.insert(value)
            {
                continue;
            }
        }
        let Some(final_id) = final_resource_id_by_incoming_id
            .get(&incoming_resource.id)
            .copied()
        else {
            continue;
        };
        let matched = if allow_match {
            uid.and_then(|value| current_resources_by_uid.get(&value).copied())
        } else {
            None
        };
        let mut next_resource = incoming_resource.clone();
        next_resource.id = final_id;
        next_resource.project_id = current_project.id;
        if let Some(current) = matched {
            next_resource.created_at = current.created_at;
            next_resource.user_id = next_resource.user_id.or(current.user_id);
            next_resource.calendar_id = next_resource.calendar_id.or(current.calendar_id);
        }
        next_resource.meta.source.source_plan_id = plan_id.clone();
        next_resources.push(next_resource);
    }
    for current_resource in current_resources {
        if matched_resource_ids.contains(&current_resource.id) {
            continue;
        }
        // Source-managed resources missing from the incoming revision are
        // removed; local resources without a source UID are retained.
        if current_resource.meta.source.source_uid.is_some() && allow_match {
            continue;
        }
        let mut kept = current_resource.clone();
        kept.meta.source.source_plan_id = plan_id.clone();
        next_resources.push(kept);
    }
    let final_resource_ids: HashSet<Uuid> = next_resources.iter().map(|resource| resource.id).collect();

    let mut current_assignments_by_uid: HashMap<i64, &ResourceAssignment> = HashMap::new();
    for assignment in current_assignments {
        if let Some(uid) = assignment.meta.source.source_uid {
            current_assignments_by_uid.entry(uid).or_insert(assignment);
        }
    }
    let mut duplicate_assignment_uids: HashSet<i64> = HashSet::new();
    {
        let mut seen: HashSet<i64> = HashSet::new();
        for assignment in &incoming.assignments {
            if let Some(uid) = assignment.meta.source.source_uid {
                if !seen.insert(uid) {
                    duplicate_assignment_uids.insert(uid);
                }
            }
        }
    }
    let mut next_assignments: Vec<ResourceAssignment> = Vec::new();
    let mut matched_assignment_ids: HashSet<Uuid> = HashSet::new();
    let mut seen_incoming_assignment_uids: HashSet<i64> = HashSet::new();
    for incoming_assignment in &incoming.assignments {
        let uid = incoming_assignment.meta.source.source_uid;
        if let Some(value) = uid {
            if duplicate_assignment_uids.contains(&value)
                && !seen_incoming_assignment_uids.insert(value)
            {
                continue;
            }
        }
        let Some(task_id) = final_task_id_by_incoming_id
            .get(&incoming_assignment.task_id)
            .copied()
        else {
            continue;
        };
        let Some(resource_id) = final_resource_id_by_incoming_id
            .get(&incoming_assignment.resource_id)
            .copied()
        else {
            continue;
        };
        if !final_task_ids.contains(&task_id) || !final_resource_ids.contains(&resource_id) {
            continue;
        }
        let matched = if allow_match {
            uid.and_then(|value| current_assignments_by_uid.get(&value).copied())
        } else {
            None
        };
        let mut next_assignment = incoming_assignment.clone();
        if let Some(current) = matched {
            matched_assignment_ids.insert(current.id);
            next_assignment.id = current.id;
        }
        next_assignment.task_id = task_id;
        next_assignment.resource_id = resource_id;
        next_assignment.meta.source.source_plan_id = plan_id.clone();
        next_assignments.push(next_assignment);
    }
    for current_assignment in current_assignments {
        if matched_assignment_ids.contains(&current_assignment.id) {
            continue;
        }
        if !final_task_ids.contains(&current_assignment.task_id)
            || !final_resource_ids.contains(&current_assignment.resource_id)
        {
            continue;
        }
        let mut kept = current_assignment.clone();
        kept.meta.source.source_plan_id = plan_id.clone();
        next_assignments.push(kept);
    }
    (next_resources, next_assignments)
}

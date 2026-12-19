use std::collections::HashMap;

use uuid::Uuid;

use crate::types::{Project, Resource, ResourceAssignment};

use super::preview_helpers::count_row;
use super::types::*;

fn f64_diff(left: Option<f64>, right: Option<f64>) -> bool {
    match (left, right) {
        (None, None) => false,
        (Some(a), Some(b)) => (a - b).abs() > 0.0001,
        _ => true,
    }
}

pub(super) fn preview_other_entities(
    current: Option<&Project>,
    current_resources: &[Resource],
    current_assignments: &[ResourceAssignment],
    incoming: &crate::import::ImportResult,
    allow_match: bool,
    dup_resource_uids: &std::collections::HashSet<i64>,
    dup_assignment_uids: &std::collections::HashSet<i64>,
    rows: &mut Vec<RevisionRow>,
    changes: &mut RevisionChangeSummary,
) {
    let mut current_resource_by_uid: HashMap<i64, &Resource> = HashMap::new();
    for resource in current_resources {
        if let Some(uid) = resource.meta.source.source_uid {
            current_resource_by_uid.entry(uid).or_insert(resource);
        }
    }
    let mut matched_resource_ids: std::collections::HashSet<Uuid> = std::collections::HashSet::new();
    let mut seen_resource_uids: std::collections::HashSet<i64> = std::collections::HashSet::new();
    for incoming_resource in &incoming.resources {
        let uid = incoming_resource.meta.source.source_uid;
        if let Some(value) = uid {
            if dup_resource_uids.contains(&value) && !seen_resource_uids.insert(value) {
                continue;
            }
        }
        let current_resource = if allow_match {
            uid.and_then(|value| current_resource_by_uid.get(&value).copied())
        } else {
            None
        };
        if let Some(matched) = current_resource {
            matched_resource_ids.insert(matched.id);
        }
        let mut changed_fields = Vec::new();
        if let Some(matched) = current_resource {
            if matched.name != incoming_resource.name {
                changed_fields.push("name".to_string());
            }
            if matched.resource_type != incoming_resource.resource_type {
                changed_fields.push("resource_type".to_string());
            }
            if matched.email != incoming_resource.email {
                changed_fields.push("email".to_string());
            }
            if (matched.max_units - incoming_resource.max_units).abs() > 0.0001 {
                changed_fields.push("max_units".to_string());
            }
            if f64_diff(matched.standard_rate, incoming_resource.standard_rate) {
                changed_fields.push("standard_rate".to_string());
            }
            if f64_diff(matched.overtime_rate, incoming_resource.overtime_rate) {
                changed_fields.push("overtime_rate".to_string());
            }
            if f64_diff(matched.cost_per_use, incoming_resource.cost_per_use) {
                changed_fields.push("cost_per_use".to_string());
            }
            if matched.meta.calendar_uid != incoming_resource.meta.calendar_uid {
                changed_fields.push("calendar_uid".to_string());
            }
        }
        let kind = match (current_resource, changed_fields.is_empty()) {
            (None, _) => "added",
            (Some(_), true) => "unchanged",
            (Some(_), false) => "changed",
        }
        .to_string();
        count_row(changes, &kind);
        rows.push(RevisionRow {
            entity: "resource".to_string(),
            source_uid: uid,
            current_id: current_resource.map(|resource| resource.id),
            incoming_id: Some(incoming_resource.id),
            current_name: current_resource.map(|resource| resource.name.clone()),
            incoming_name: Some(incoming_resource.name.clone()),
            wbs: None,
            kind,
            changed_fields,
            dependency_effects: Vec::new(),
            milestone_effect: None,
            requires_decision: false,
            parent_source_uid: None,
            outline_level: None,
            is_milestone: false,
            start_date: None,
            finish_date: None,
        });
    }
    for current_resource in current_resources {
        if matched_resource_ids.contains(&current_resource.id) {
            continue;
        }
        // Local resources without a source UID are kept by apply.
        if current_resource.meta.source.source_uid.is_none() {
            continue;
        }
        let kind = "deleted".to_string();
        count_row(changes, &kind);
        rows.push(RevisionRow {
            entity: "resource".to_string(),
            source_uid: current_resource.meta.source.source_uid,
            current_id: Some(current_resource.id),
            incoming_id: None,
            current_name: Some(current_resource.name.clone()),
            incoming_name: None,
            wbs: None,
            kind,
            changed_fields: Vec::new(),
            dependency_effects: Vec::new(),
            milestone_effect: None,
            requires_decision: false,
            parent_source_uid: None,
            outline_level: None,
            is_milestone: false,
            start_date: None,
            finish_date: None,
        });
    }

    let mut current_assignment_by_uid: HashMap<i64, &ResourceAssignment> = HashMap::new();
    for assignment in current_assignments {
        if let Some(uid) = assignment.meta.source.source_uid {
            current_assignment_by_uid.entry(uid).or_insert(assignment);
        }
    }
    let mut matched_assignment_ids: std::collections::HashSet<Uuid> =
        std::collections::HashSet::new();
    let mut seen_assignment_uids: std::collections::HashSet<i64> =
        std::collections::HashSet::new();
    for incoming_assignment in &incoming.assignments {
        let uid = incoming_assignment.meta.source.source_uid;
        if let Some(value) = uid {
            if dup_assignment_uids.contains(&value) && !seen_assignment_uids.insert(value) {
                continue;
            }
        }
        let current_assignment = if allow_match {
            uid.and_then(|value| current_assignment_by_uid.get(&value).copied())
        } else {
            None
        };
        if let Some(matched) = current_assignment {
            matched_assignment_ids.insert(matched.id);
        }
        let changed = current_assignment
            .map(|matched| {
                matched.units != incoming_assignment.units
                    || (matched.work_hours - incoming_assignment.work_hours).abs() > 0.0001
                    || f64_diff(Some(matched.cost), Some(incoming_assignment.cost))
                    || matched.start_date != incoming_assignment.start_date
                    || matched.end_date != incoming_assignment.end_date
            })
            .unwrap_or(true);
        let kind = match (current_assignment, changed) {
            (None, _) => "added",
            (Some(_), true) => "changed",
            (Some(_), false) => "unchanged",
        }
        .to_string();
        count_row(changes, &kind);
        rows.push(RevisionRow {
            entity: "assignment".to_string(),
            source_uid: uid,
            current_id: current_assignment.map(|assignment| assignment.id),
            incoming_id: Some(incoming_assignment.id),
            current_name: None,
            incoming_name: None,
            wbs: None,
            kind,
            changed_fields: if changed {
                vec!["assignment".to_string()]
            } else {
                Vec::new()
            },
            dependency_effects: Vec::new(),
            milestone_effect: None,
            requires_decision: false,
            parent_source_uid: None,
            outline_level: None,
            is_milestone: false,
            start_date: None,
            finish_date: None,
        });
    }
    // Unmatched current assignments are retained by apply when their task and
    // resource survive, so they are not reported as deleted here.

    let current_calendars = current
        .map(|project| project.settings.calendars.as_slice())
        .unwrap_or(&[]);
    let mut matched_calendar_uids: std::collections::HashSet<i64> =
        std::collections::HashSet::new();
    for incoming_calendar in &incoming.project.settings.calendars {
        let uid = incoming_calendar
            .source
            .source_uid
            .or_else(|| incoming_calendar.uid.map(i64::from));
        let current_calendar = if allow_match {
            uid.and_then(|value| {
                current_calendars.iter().find(|calendar| {
                    calendar.source.source_uid == Some(value)
                        || calendar.uid.map(i64::from) == Some(value)
                })
            })
        } else {
            None
        };
        if let Some(matched) = current_calendar {
            if let Some(value) = uid {
                matched_calendar_uids.insert(value);
            }
            let changed = matched.name != incoming_calendar.name
                || matched.working_days != incoming_calendar.working_days
                || matched.working_windows != incoming_calendar.working_windows
                || matched.exceptions != incoming_calendar.exceptions;
            let kind = if changed { "changed" } else { "unchanged" }.to_string();
            count_row(changes, &kind);
            rows.push(RevisionRow {
                entity: "calendar".to_string(),
                source_uid: uid,
                current_id: None,
                incoming_id: None,
                current_name: matched.name.clone(),
                incoming_name: incoming_calendar.name.clone(),
                wbs: None,
                kind,
                changed_fields: if changed {
                    vec!["calendar".to_string()]
                } else {
                    Vec::new()
                },
                dependency_effects: Vec::new(),
                milestone_effect: None,
                requires_decision: false,
                parent_source_uid: None,
                outline_level: None,
                is_milestone: false,
                start_date: None,
                finish_date: None,
            });
        } else {
            let kind = "added".to_string();
            count_row(changes, &kind);
            rows.push(RevisionRow {
                entity: "calendar".to_string(),
                source_uid: uid,
                current_id: None,
                incoming_id: None,
                current_name: None,
                incoming_name: incoming_calendar.name.clone(),
                wbs: None,
                kind,
                changed_fields: Vec::new(),
                dependency_effects: Vec::new(),
                milestone_effect: None,
                requires_decision: false,
                parent_source_uid: None,
                outline_level: None,
                is_milestone: false,
                start_date: None,
                finish_date: None,
            });
        }
    }
    for current_calendar in current_calendars {
        let uid = current_calendar
            .source
            .source_uid
            .or_else(|| current_calendar.uid.map(i64::from));
        if uid
            .map(|value| matched_calendar_uids.contains(&value))
            .unwrap_or(false)
        {
            continue;
        }
        let kind = "deleted".to_string();
        count_row(changes, &kind);
        rows.push(RevisionRow {
            entity: "calendar".to_string(),
            source_uid: uid,
            current_id: None,
            incoming_id: None,
            current_name: current_calendar.name.clone(),
            incoming_name: None,
            wbs: None,
            kind,
            changed_fields: Vec::new(),
            dependency_effects: Vec::new(),
            milestone_effect: None,
            requires_decision: false,
            parent_source_uid: None,
            outline_level: None,
            is_milestone: false,
            start_date: None,
            finish_date: None,
        });
    }
}

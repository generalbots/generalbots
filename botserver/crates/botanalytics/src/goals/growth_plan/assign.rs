//! Departmental work assignment with weekly capacity and cross-app booking
//! deduplication (#4298, #4299).
//!
//! Project and Tasks bookings are normalized by a stable work identity before
//! capacity is subtracted, so the same four-hour booking visible in both apps
//! never consumes eight hours. Missing availability stays unknown; over-capacity
//! work goes to an explicit unassigned manager queue.

mod availability;
#[cfg(test)]
mod tests;

use super::cascade::stable_item_id;
use super::types::*;
use availability::round_hours;
use std::collections::HashSet;
use uuid::Uuid;

pub use availability::resolve_availability;

fn item_in_rerun_scope(item: &WorkItemProposal, request: &AssignmentRequest) -> bool {
    match request.rerun_department_id {
        None => true,
        Some(department_id) => item.unit_id == Some(department_id),
    }
}

fn consume_capacity(people: &mut [PersonAvailability], user_id: Uuid, hours: f64) {
    if let Some(person) = people.iter_mut().find(|entry| entry.user_id == user_id) {
        if let Some(available) = person.available_hours {
            let remaining = round_hours((available - hours.max(0.0)).max(0.0));
            person.available_hours = Some(remaining);
            if remaining <= 0.0 {
                person.eligible = false;
                person.exclusion_reason = Some("no_remaining_capacity".to_string());
            }
        }
    }
}

fn add_preserved_department(departments: &mut Vec<Uuid>, unit_id: Option<Uuid>) {
    if let Some(unit_id) = unit_id {
        if !departments.contains(&unit_id) {
            departments.push(unit_id);
        }
    }
}

/// Size initiatives from the same deduplicated weekly ledger as task allocation.
pub(super) fn unit_capacity(
    people: &[PersonInput],
    bookings: &[BookingInput],
) -> std::collections::BTreeMap<Uuid, f64> {
    let (rows, _) = resolve_availability(people, bookings, "current", &[]);
    let mut totals = std::collections::BTreeMap::new();
    for row in rows {
        let Some(free) = row.available_hours else { continue };
        if !row.active || !row.in_scope || !row.role_eligible {
            continue;
        }
        if let Some(person) = people.iter().find(|p| p.user_id == row.user_id) {
            for unit in person.unit_ids.iter().copied().collect::<HashSet<_>>() {
                *totals.entry(unit).or_insert(0.0) += free;
            }
        }
    }
    totals
}

/// Full utilization prevents additional assignments, but does not invalidate
/// the work that consumed the last free hour.
pub(super) fn fits_capacity(preview: &AssignmentPreview) -> bool {
    let mut totals = std::collections::HashMap::new();
    for split in &preview.assignments {
        if !split.hours.is_finite() || split.hours <= 0.0 {
            return false;
        }
        *totals.entry(split.user_id).or_insert(0.0) += split.hours;
    }
    totals.into_iter().all(|(id, total)| {
        preview.people.iter().find(|row| row.user_id == id).is_some_and(|row| {
            row.active && row.in_scope && row.role_eligible && row.availability_known
                && (row.eligible || row.exclusion_reason.as_deref() == Some("no_remaining_capacity"))
                && row.weekly_hours.is_some_and(|weekly| {
                    round_hours(total) <= round_hours(weekly - row.booked_hours - row.leave_hours)
                })
        })
    })
}

/// Assigns divisible hours across eligible people, respecting pinned work,
/// locked tasks and department-scoped reruns. Existing assignments outside a
/// rerun department are preserved verbatim.
pub fn assign_work(request: &AssignmentRequest) -> AssignmentPreview {
    allocate(request, None)
}

/// The browser supplies only a department ID on rerun. Start from the
/// pre-allocation ledger, then charge preserved work once.
pub(super) fn reassign_work(request: &AssignmentRequest, previous: &AssignmentPreview) -> AssignmentPreview {
    allocate(request, Some(previous))
}

fn allocate(request: &AssignmentRequest, previous: Option<&AssignmentPreview>) -> AssignmentPreview {
    let week = request
        .week_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("current")
        .to_string();
    let mut people = if let Some(saved) = previous.filter(|_| {
        request.people.is_empty() && request.bookings.is_empty() && request.week_key.is_none()
    }) {
        let mut rows = saved.people.clone();
        for row in &mut rows {
            row.available_hours = row.weekly_hours.map(|hours| {
                round_hours((hours - row.booked_hours - row.leave_hours).max(0.0))
            });
            if row.active && row.in_scope && row.role_eligible && row.availability_known
                && row.available_hours.is_some_and(|hours| hours > 0.0)
            {
                row.eligible = true;
                row.exclusion_reason = None;
            }
        }
        rows
    } else {
        resolve_availability(&request.people, &request.bookings, &week, &request.locked_task_ids).0
    };
    let mut assignments: Vec<WorkAssignment> = Vec::new();
    let mut unassigned: Vec<UnassignedWork> = Vec::new();
    let mut explanations = Vec::new();
    let rerun = request.rerun_department_id;
    let mut preserved_departments: Vec<Uuid> = Vec::new();
    for department in &request.preserve_department_ids {
        add_preserved_department(&mut preserved_departments, Some(*department));
    }
    let mut seen_items = HashSet::new();
    let mut assigned_pairs: HashSet<(String, Uuid)> = HashSet::new();

    // Preserve existing assignments outside the rerun department and charge them
    // against the person's weekly capacity just like any other booked work.
    for item in &request.work_items {
        if item_in_rerun_scope(item, request) || !seen_items.insert(&item.item_key) {
            continue;
        }
        if let Some(saved) = previous {
            let before = (assignments.len(), unassigned.len());
            for split in saved.assignments.iter().filter(|a| a.work_item_key == item.item_key) {
                if assigned_pairs.insert((item.item_key.clone(), split.user_id)) {
                    consume_capacity(&mut people, split.user_id, split.hours);
                    assignments.push(split.clone());
                }
            }
            unassigned.extend(saved.unassigned.iter().filter(|u| u.work_item_key == item.item_key).cloned());
            if before != (assignments.len(), unassigned.len()) {
                add_preserved_department(&mut preserved_departments, item.unit_id);
                continue;
            }
        }
        if let Some(existing) = item.assignment.as_ref() {
            let mut preserved = existing.clone();
            if preserved.work_item_key.trim().is_empty() {
                preserved.work_item_key = item.item_key.clone();
            }
            if assigned_pairs.insert((item.item_key.clone(), preserved.user_id)) {
                consume_capacity(&mut people, preserved.user_id, preserved.hours);
                assignments.push(preserved);
            }
            add_preserved_department(&mut preserved_departments, item.unit_id);
        } else if let Some(reason) = item.unassigned_reason.as_ref() {
            let hours = round_hours(item.effort_hours.max(0.0));
            if hours > 0.0 {
                unassigned.push(UnassignedWork {
                    work_item_key: item.item_key.clone(),
                    unit_id: item.unit_id,
                    hours,
                    reason: reason.clone(),
                    queue: "manager_unassigned".to_string(),
                });
                add_preserved_department(&mut preserved_departments, item.unit_id);
            }
        }
    }

    // Preserve pinned assignments next; they also consume capacity.
    for pinned in &request.pinned {
        let Some(item) = request
            .work_items
            .iter()
            .find(|item| item.item_key == pinned.work_item_key)
        else {
            continue;
        };
        if !item_in_rerun_scope(item, request) {
            continue;
        }
        let available = people
            .iter()
            .find(|person| person.user_id == pinned.user_id && person.eligible)
            .and_then(|person| person.available_hours)
            .unwrap_or(0.0);
        let allocated: f64 = assignments
            .iter()
            .filter(|entry| entry.work_item_key == item.item_key)
            .map(|entry| entry.hours)
            .sum();
        let hours = round_hours(pinned.hours.min(available).min(item.effort_hours - allocated));
        if hours <= 0.0 {
            continue;
        }
        if !assigned_pairs.insert((item.item_key.clone(), pinned.user_id)) {
            continue;
        }
        consume_capacity(&mut people, pinned.user_id, hours);
        let reason = if pinned.reason.trim().is_empty() {
            "pinned by manager".to_string()
        } else {
            pinned.reason.clone()
        };
        assignments.push(WorkAssignment {
            work_item_key: item.item_key.clone(),
            user_id: pinned.user_id,
            hours,
            reason,
            pinned: true,
        });
    }

    let mut item_order: Vec<&WorkItemProposal> = request
        .work_items
        .iter()
        .filter(|item| item_in_rerun_scope(item, request))
        .filter(|item| seen_items.insert(&item.item_key))
        .collect();
    item_order.sort_by(|left, right| {
        left.due_date
            .cmp(&right.due_date)
            .then_with(|| left.item_key.cmp(&right.item_key))
    });
    for item in &item_order {
        let already_pinned: f64 = assignments
            .iter()
            .filter(|entry| entry.work_item_key == item.item_key)
            .map(|entry| entry.hours)
            .sum();
        let mut remaining = round_hours((item.effort_hours - already_pinned).max(0.0));
        if remaining <= 0.0 {
            continue;
        }
        let mut candidates: Vec<usize> = people
            .iter()
            .enumerate()
            .filter(|(_, person)| person.eligible)
            // Keep a manager's partial pin at exactly the accepted hours.
            .filter(|(_, person)| !assigned_pairs.contains(&(item.item_key.clone(), person.user_id)))
            .filter(|(_, person)| person.available_hours.unwrap_or(0.0) > 0.0)
            .map(|(index, _)| index)
            .collect();
        // Prefer people who belong to the item's unit, then most available.
        candidates.sort_by(|left_index, right_index| {
            let left = &people[*left_index];
            let right = &people[*right_index];
            let left_unit = request
                .people
                .iter()
                .find(|person| person.user_id == left.user_id)
                .map(|person| {
                    item.unit_id
                        .map(|unit| person.unit_ids.contains(&unit))
                        .unwrap_or(false)
                })
                .unwrap_or(false);
            let right_unit = request
                .people
                .iter()
                .find(|person| person.user_id == right.user_id)
                .map(|person| {
                    item.unit_id
                        .map(|unit| person.unit_ids.contains(&unit))
                        .unwrap_or(false)
                })
                .unwrap_or(false);
            right_unit
                .cmp(&left_unit)
                .then_with(|| {
                    right
                        .available_hours
                        .partial_cmp(&left.available_hours)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| left.user_id.cmp(&right.user_id))
        });
        for candidate in candidates {
            if remaining <= 0.0 {
                break;
            }
            let available = people[candidate].available_hours.unwrap_or(0.0);
            let hours = round_hours(remaining.min(available));
            if hours <= 0.0 {
                continue;
            }
            let person = &mut people[candidate];
            let remaining_capacity = round_hours((available - hours).max(0.0));
            person.available_hours = Some(remaining_capacity);
            if remaining_capacity <= 0.0 {
                person.eligible = false;
                person.exclusion_reason = Some("no_remaining_capacity".to_string());
            }
            let skills_explanation = if item.required_skills.is_empty() {
                "no required skill gap".to_string()
            } else {
                let person_skills = request
                    .people
                    .iter()
                    .find(|entry| entry.user_id == person.user_id)
                    .map(|entry| entry.skills.clone())
                    .unwrap_or_default();
                let missing: Vec<String> = item
                    .required_skills
                    .iter()
                    .filter(|skill| {
                        !person_skills
                            .iter()
                            .any(|own| own.eq_ignore_ascii_case(skill))
                    })
                    .cloned()
                    .collect();
                if missing.is_empty() {
                    "skills match".to_string()
                } else {
                    format!("skills to confirm: {}", missing.join(", "))
                }
            };
            let name = person
                .name
                .clone()
                .unwrap_or_else(|| person.user_id.to_string());
            let explanation = format!(
                "{} assigned {:.1}h to {}: eligible, {:.1}h free this week, {}. Assignment owner: Tasks; due date: plan; completion does not credit revenue.",
                name, hours, item.item_key, available, skills_explanation
            );
            explanations.push(explanation.clone());
            assignments.push(WorkAssignment {
                work_item_key: item.item_key.clone(),
                user_id: person.user_id,
                hours,
                reason: explanation,
                pinned: false,
            });
            remaining = round_hours((remaining - hours).max(0.0));
        }
        if remaining > 0.0 {
            let unknown = people.iter().any(|person| {
                person.active
                    && person.in_scope
                    && person.role_eligible
                    && !person.availability_known
            });
            let any_policy_eligible = people.iter().any(|person| {
                person.active
                    && person.in_scope
                    && person.role_eligible
                    && person.availability_known
            });
            let reason = if unknown {
                "unknown_availability_and_insufficient_confirmed_capacity".to_string()
            } else if any_policy_eligible {
                "capacity_exhausted".to_string()
            } else {
                "no_eligible_person".to_string()
            };
            unassigned.push(UnassignedWork {
                work_item_key: item.item_key.clone(),
                unit_id: item.unit_id,
                hours: remaining,
                reason,
                queue: "manager_unassigned".to_string(),
            });
        }
    }

    if unassigned.is_empty() && request.work_items.is_empty() {
        explanations.push("no work items selected".to_string());
    }

    let uncovered_hours = round_hours(unassigned.iter().map(|entry| entry.hours).sum());
    let mut unknown_availability_user_ids: Vec<Uuid> = people
        .iter()
        .filter(|person| {
            person.active
                && person.in_scope
                && person.role_eligible
                && !person.availability_known
                && person.exclusion_reason.as_deref() == Some("availability_unknown")
        })
        .map(|person| person.user_id)
        .collect();
    unknown_availability_user_ids.sort_unstable();
    unknown_availability_user_ids.dedup();
    let queue_department = request.department_id.or(request.rerun_department_id);
    let unassigned_queue_id = stable_item_id(
        Uuid::nil(),
        &format!(
            "growth-plan:unassigned:{}",
            queue_department
                .map(|id| id.to_string())
                .unwrap_or_else(|| "all".to_string())
        ),
    );
    AssignmentPreview {
        department_id: request.department_id,
        rerun_department_id: rerun,
        preserved_department_ids: preserved_departments,
        people,
        assignments,
        unassigned,
        uncovered_hours,
        unknown_availability_user_ids,
        explanations,
        unassigned_queue_id,
        ownership_rule: "Tasks owns assignment, due date and completion; Project links the same work item; Goals reads progress only; task completion never credits revenue".to_string(),
    }
}

/// Applies the preview back onto the work items so one stable key identifies
/// the same work in Goals, Project and Tasks without double-counting hours.
pub fn apply_assignment_preview(
    items: &mut [WorkItemProposal],
    preview: &AssignmentPreview,
) {
    for item in items.iter_mut() {
        let in_scope = preview
            .rerun_department_id
            .map(|department| item.unit_id == Some(department))
            .unwrap_or(true);
        if !in_scope {
            continue;
        }
        let matches: Vec<&WorkAssignment> = preview
            .assignments
            .iter()
            .filter(|entry| entry.work_item_key == item.item_key)
            .collect();
        let primary = item
            .accountable_owner_id
            .and_then(|owner| {
                matches
                    .iter()
                    .find(|entry| entry.user_id == owner)
                    .copied()
            })
            .or_else(|| matches.first().copied());
        item.assignment = primary.cloned();
        let mut contributors = Vec::new();
        for entry in &matches {
            if !contributors.contains(&entry.user_id) {
                contributors.push(entry.user_id);
            }
        }
        item.contributor_ids = contributors;
        if item.accountable_owner_id.is_none() {
            if let Some(primary) = primary {
                item.accountable_owner_id = Some(primary.user_id);
            }
        }
        if let Some(unassigned) = preview
            .unassigned
            .iter()
            .find(|entry| entry.work_item_key == item.item_key)
        {
            item.unassigned_reason = Some(unassigned.reason.clone());
        } else {
            item.unassigned_reason = None;
        }
        item.owner_of_assignment = "Tasks".to_string();
        item.owner_of_due_date = "Tasks".to_string();
        item.owner_of_completion = "Tasks".to_string();
        item.completion_credits_revenue = false;
    }
}

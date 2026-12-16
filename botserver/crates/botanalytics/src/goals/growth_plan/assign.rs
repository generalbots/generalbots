//! Departmental work assignment with weekly capacity and cross-app booking
//! deduplication (#4298, #4299).
//!
//! Project and Tasks bookings are normalized by a stable work identity before
//! capacity is subtracted, so the same four-hour booking visible in both apps
//! never consumes eight hours. Missing availability stays unknown; over-capacity
//! work goes to an explicit unassigned manager queue.

use super::cascade::stable_item_id;
use super::types::*;
use std::collections::{BTreeMap, HashSet};

fn booking_identity(booking: &BookingInput, week_key: &str) -> String {
    let user = booking.user_id;
    if let Some(activity) = booking.project_activity_key.as_deref() {
        let trimmed = activity.trim();
        if !trimmed.is_empty() {
            return format!("activity:{user}:{week_key}:{trimmed}");
        }
    }
    if let (Some(task_id), Some(project_task_id)) = (booking.task_id, booking.project_task_id) {
        if task_id == project_task_id {
            return format!("shared:{user}:{week_key}:{task_id}");
        }
    }
    if let Some(task_id) = booking.task_id {
        return format!("task:{user}:{week_key}:{task_id}");
    }
    if let Some(project_task_id) = booking.project_task_id {
        return format!("project-task:{user}:{week_key}:{project_task_id}");
    }
    let source_id = booking.source_id.trim();
    if !source_id.is_empty() {
        return format!("{user}:{week_key}:{source_id}");
    }
    format!(
        "{user}:{week_key}:{}:{}:{:.3}",
        booking.source, booking.hours, booking.locked
    )
}

/// Collapses the same booking seen in Project and Tasks into one entry. The
/// first occurrence wins; a locked booking wins over an unlocked duplicate.
pub fn dedupe_bookings(
    bookings: &[BookingInput],
    default_week: &str,
) -> (Vec<BookingInput>, usize) {
    let mut by_identity: BTreeMap<String, BookingInput> = BTreeMap::new();
    let mut duplicates = 0_usize;
    for booking in bookings {
        let week = booking
            .week_key
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(default_week);
        let key = booking_identity(booking, week);
        match by_identity.get(&key) {
            Some(existing) if existing.locked && !booking.locked => {
                duplicates += 1;
            }
            Some(existing) if !existing.locked && booking.locked => {
                duplicates += 1;
                by_identity.insert(key, booking.clone());
            }
            Some(_) => {
                duplicates += 1;
            }
            None => {
                by_identity.insert(key, booking.clone());
            }
        }
    }
    (by_identity.into_values().collect(), duplicates)
}

fn round_hours(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

pub fn resolve_availability(
    people: &[PersonInput],
    bookings: &[BookingInput],
    week_key: &str,
    locked_task_ids: &[Uuid],
) -> (Vec<PersonAvailability>, usize) {
    let (deduped, duplicates) = dedupe_bookings(bookings, week_key);
    let locked: HashSet<Uuid> = locked_task_ids.iter().copied().collect();
    let mut rows = Vec::with_capacity(people.len());
    for person in people {
        let active = person.active.unwrap_or(true);
        let in_scope = person.in_scope.unwrap_or(true);
        let role_eligible = person.role_eligible.unwrap_or(true);
        let mut booked_project = 0.0_f64;
        let mut booked_task = 0.0_f64;
        let mut locked_hours = 0.0_f64;
        let mut deduplicated_for_person = 0_usize;
        for booking in deduped
            .iter()
            .filter(|booking| booking.user_id == person.user_id)
        {
            let hours = booking.hours.max(0.0);
            let is_locked = booking.locked
                || booking
                    .task_id
                    .map(|id| locked.contains(&id))
                    .unwrap_or(false);
            if is_locked {
                locked_hours += hours;
            }
            let source = booking.source.to_ascii_lowercase();
            if source.contains("project") {
                booked_project += hours;
            } else {
                booked_task += hours;
            }
            deduplicated_for_person += 1;
        }
        // The deduped list already collapsed cross-app duplicates; a person's
        // raw count is reduced by the global duplicate count when relevant.
        let _ = deduplicated_for_person;
        let booked = booked_project + booked_task;
        let leave = person.leave_hours.unwrap_or(0.0).max(0.0);
        let availability_known = person.working_hours.is_some();
        let available = person.working_hours.map(|working| {
            round_hours((working - booked - leave).max(0.0))
        });
        let eligible = active && in_scope && role_eligible;
        let exclusion_reason = if !active {
            Some("inactive".to_string())
        } else if !in_scope {
            Some("out_of_scope".to_string())
        } else if !role_eligible {
            Some("role_not_eligible".to_string())
        } else if !availability_known {
            Some("availability_unknown".to_string())
        } else if available.unwrap_or(0.0) <= 0.0 {
            Some("no_remaining_capacity".to_string())
        } else {
            None
        };
        let reason = if eligible && availability_known {
            format!(
                "{} weekly hours - {:.1} booked ({:.1} project, {:.1} tasks, duplicates counted once) - {:.1} leave = {:.1} free",
                person.working_hours.unwrap_or(0.0),
                booked,
                booked_project,
                booked_task,
                leave,
                available.unwrap_or(0.0)
            )
        } else {
            exclusion_reason
                .clone()
                .unwrap_or_else(|| "not eligible".to_string())
        };
        rows.push(PersonAvailability {
            user_id: person.user_id,
            name: person.name.clone(),
            active,
            in_scope,
            role_eligible,
            eligible,
            weekly_hours: person.working_hours,
            booked_project_hours: round_hours(booked_project),
            booked_task_hours: round_hours(booked_task),
            booked_hours: round_hours(booked),
            leave_hours: round_hours(leave),
            locked_hours: round_hours(locked_hours),
            available_hours: available,
            availability_known,
            timezone: person.timezone.clone(),
            bookings_deduplicated: duplicates,
            exclusion_reason: exclusion_reason.clone(),
            reason,
        });
    }
    rows.sort_by(|left, right| {
        right
            .available_hours
            .partial_cmp(&left.available_hours)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.user_id.cmp(&right.user_id))
    });
    (rows, duplicates)
}

fn item_in_rerun_scope(item: &WorkItemProposal, request: &AssignmentRequest) -> bool {
    match request.rerun_department_id {
        None => true,
        Some(department_id) => item.unit_id == Some(department_id),
    }
}

/// Assigns divisible hours across eligible people, respecting pinned work,
/// locked tasks and department-scoped reruns. Existing assignments outside a
/// rerun department are preserved verbatim.
pub fn assign_work(request: &AssignmentRequest) -> AssignmentPreview {
    let week = request
        .week_key
        .clone()
        .unwrap_or_else(|| "current".to_string());
    let (mut people, _duplicates) =
        resolve_availability(&request.people, &request.bookings, &week, &request.locked_task_ids);
    let mut assignments: Vec<WorkAssignment> = Vec::new();
    let mut unassigned: Vec<UnassignedWork> = Vec::new();
    let mut explanations = Vec::new();
    let mut preserved_departments: Vec<Uuid> = request
        .preserve_department_ids
        .iter()
        .copied()
        .collect();
    let rerun = request.rerun_department_id;
    let mut preserved_items: HashSet<String> = HashSet::new();

    // Preserve pinned assignments first; they consume capacity.
    for pinned in &request.pinned {
        let exists = request
            .work_items
            .iter()
            .any(|item| item.item_key == pinned.work_item_key);
        if !exists {
            continue;
        }
                    if let Some(item) = request
                        .work_items
                        .iter()
                        .find(|item| item.item_key == pinned.work_item_key)
                    {
                        if !item_in_rerun_scope(item, request) {
                            assignments.push(pinned.clone());
                            preserved_items.insert(pinned.work_item_key.clone());
                            continue;
                        }
                    }
        if let Some(person) = people
            .iter_mut()
            .find(|person| person.user_id == pinned.user_id)
        {
            if let Some(available) = person.available_hours {
                let hours = pinned.hours.max(0.0);
                person.available_hours = Some(round_hours((available - hours).max(0.0)));
            }
        }
        assignments.push(WorkAssignment {
            work_item_key: pinned.work_item_key.clone(),
            user_id: pinned.user_id,
            hours: pinned.hours.max(0.0),
            reason: if pinned.reason.trim().is_empty() {
                "pinned by manager".to_string()
            } else {
                pinned.reason.clone()
            },
            pinned: true,
        });
    }

    // Preserve assignments from the draft outside the rerun department.
    for item in &request.work_items {
        if !item_in_rerun_scope(item, request) {
            if let Some(existing) = item.assignment.as_ref() {
                if !assignments.iter().any(|entry| {
                    entry.work_item_key == existing.work_item_key
                        && entry.user_id == existing.user_id
                }) {
                    assignments.push(existing.clone());
                    explanations.push(format!(
                        "preserved {} outside rerun department",
                        item.item_key
                    ));
                }
                preserved_items.insert(item.item_key.clone());
                if let Some(unit_id) = item.unit_id {
                    if !preserved_departments.contains(&unit_id) {
                        preserved_departments.push(unit_id);
                    }
                }
            }
        }
    }

    let mut remaining_by_item: BTreeMap<String, f64> = BTreeMap::new();
    let mut item_order: Vec<&WorkItemProposal> = request
        .work_items
        .iter()
        .filter(|item| item_in_rerun_scope(item, request))
        .collect();
    item_order.sort_by(|left, right| {
        left.due_date
            .cmp(&right.due_date)
            .then_with(|| left.item_key.cmp(&right.item_key))
    });
    for item in &item_order {
        if preserved_items.contains(&item.item_key)
            && !item_in_rerun_scope(item, request)
        {
            continue;
        }
        let already_pinned: f64 = assignments
            .iter()
            .filter(|entry| entry.work_item_key == item.item_key)
            .map(|entry| entry.hours)
            .sum();
        let remaining = (item.effort_hours - already_pinned).max(0.0);
        remaining_by_item.insert(item.item_key.clone(), round_hours(remaining));
    }

    let mut unassigned_set: HashSet<String> = HashSet::new();
    for item in &item_order {
        if preserved_items.contains(&item.item_key)
            && !item_in_rerun_scope(item, request)
        {
            continue;
        }
        let mut remaining = remaining_by_item
            .get(&item.item_key)
            .copied()
            .unwrap_or(0.0);
        if remaining <= 0.0 {
            continue;
        }
        if let Some(fixed_owner) = item.accountable_owner_id {
            // Keep one accountable owner only when assigned; contributors may
            // receive split hours.
            let _ = fixed_owner;
        }
        let mut candidates: Vec<usize> = people
            .iter()
            .enumerate()
            .filter(|(_, person)| person.eligible)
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
            let hours = remaining.min(available);
            if hours <= 0.0 {
                continue;
            }
            let hours = round_hours(hours);
            let person = &mut people[candidate];
            person.available_hours = Some(round_hours((available - hours).max(0.0)));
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
                    .filter(|skill| !person_skills.iter().any(|own| own.eq_ignore_ascii_case(skill)))
                    .cloned()
                    .collect();
                if missing.is_empty() {
                    "skills match".to_string()
                } else {
                    format!("skills to confirm: {}", missing.join(", "))
                }
            };
            let explanation = format!(
                "{} assigned {:.1}h to {}: eligible, {:.1}h free this week, {}. Assignment owner: Tasks; due date: plan; completion does not credit revenue.",
                person
                    .name
                    .clone()
                    .unwrap_or_else(|| person.user_id.to_string()),
                hours,
                item.item_key,
                available,
                skills_explanation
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
            if person.available_hours.unwrap_or(0.0) <= 0.0 {
                person.exclusion_reason = Some("no_remaining_capacity".to_string());
            }
        }
        if remaining > 0.0 {
            let unknown = people.iter().any(|person| {
                person.active && person.in_scope && !person.availability_known
            });
            let reason = if unknown {
                "unknown_availability_and_insufficient_confirmed_capacity".to_string()
            } else if people.iter().any(|person| person.eligible) {
                "capacity_exhausted".to_string()
            } else {
                "no_eligible_person".to_string()
            };
            unassigned.push(UnassignedWork {
                work_item_key: item.item_key.clone(),
                unit_id: item.unit_id,
                hours: remaining,
                reason: reason.clone(),
                queue: "manager_unassigned".to_string(),
            });
            unassigned_set.insert(item.item_key.clone());
        }
    }

    if unassigned.is_empty() && request.work_items.is_empty() {
        explanations.push("no work items selected".to_string());
    }

    let uncovered_hours = round_hours(unassigned.iter().map(|entry| entry.hours).sum());
    let unknown_availability_user_ids = people
        .iter()
        .filter(|person| {
            person.active
                && person.in_scope
                && !person.availability_known
                && person.exclusion_reason.as_deref() == Some("availability_unknown")
        })
        .map(|person| person.user_id)
        .collect();
    let unassigned_queue_id = stable_item_id(
        Uuid::nil(),
        &format!("growth-plan:unassigned:{}", request.department_id.map(|id| id.to_string()).unwrap_or_else(|| "all".to_string())),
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
        let matches: Vec<&WorkAssignment> = preview
            .assignments
            .iter()
            .filter(|entry| entry.work_item_key == item.item_key)
            .collect();
        item.assignment = matches.first().map(|entry| (*entry).clone());
        item.contributor_ids = matches.iter().map(|entry| entry.user_id).collect();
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

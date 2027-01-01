//! Reconcile proposed allocations with this workspace's current directory and calendar.
use super::{assign, live_bookings, live_people, types::*};
use chrono::{NaiveDate, Utc, Weekday};
use diesel::PgConnection;
use std::collections::{BTreeMap, HashSet};

fn monday(date: NaiveDate) -> NaiveDate {
    date.week(Weekday::Mon).first_day()
}

fn work_week(work: &WorkItemProposal) -> NaiveDate {
    monday(work.due_date.unwrap_or_else(|| Utc::now().date_naive()))
}

pub(super) fn refresh(
    conn: &mut PgConnection,
    draft: &GrowthPlanDraft,
    request: &AssignmentRequest,
    previous: &AssignmentPreview,
) -> Result<AssignmentPreview, GrowthPlanError> {
    let mut by_week = BTreeMap::<NaiveDate, Vec<WorkItemProposal>>::new();
    for item in &request.work_items {
        by_week.entry(work_week(item)).or_default().push(item.clone());
    }

    let mut combined = previous.clone();
    if request.rerun_department_id.is_none() {
        combined.people.clear();
        combined.assignments.clear();
        combined.unassigned.clear();
        combined.unknown_availability_user_ids.clear();
        combined.explanations.clear();
        combined.preserved_department_ids.clear();
    }
    combined.department_id = request.department_id;
    combined.rerun_department_id = request.rerun_department_id;
    if by_week.is_empty() {
        if request.rerun_department_id.is_none() {
            combined.uncovered_hours = 0.0;
        }
        return Ok(combined);
    }

    let mut replaced_legacy_people = false;
    let mut capacity_ledger_set = false;
    for (week, items) in by_week {
        if request.rerun_department_id.is_some_and(|unit_id| {
            !items.iter().any(|item| item.unit_id == Some(unit_id))
        }) {
            continue;
        }
        let week_key = week.to_string();
        let mut people = live_people::load(conn, draft, week)?;
        // A manager can narrow the candidate set, never add an unverified person.
        if !request.people.is_empty() {
            people.retain(|person| {
                request
                    .people
                    .iter()
                    .any(|input| input.user_id == person.user_id)
            });
        }
        let mut weekly_request = request.clone();
        weekly_request.work_items = items.clone();
        weekly_request.people = people;
        weekly_request.bookings = live_bookings::load(conn, draft, week)?;
        weekly_request.week_key = Some(week_key.clone());
        let item_keys: HashSet<&str> = items.iter().map(|item| item.item_key.as_str()).collect();
        weekly_request
            .pinned
            .retain(|pin| item_keys.contains(pin.work_item_key.as_str()));

        let weekly_preview = assign::reassign_work(&weekly_request, previous);
        if !capacity_ledger_set {
            // This planning hint is single-week data; keep the earliest
            // affected week's value instead of adding mutually exclusive weeks.
            combined.available_hours_by_unit = weekly_preview.available_hours_by_unit.clone();
            capacity_ledger_set = true;
        }
        merge_week(&mut combined, &items, &week_key, weekly_preview, &mut replaced_legacy_people);
    }
    combined.uncovered_hours = round_uncovered(&combined.unassigned);
    combined.unknown_availability_user_ids.sort_unstable();
    combined.unknown_availability_user_ids.dedup();
    Ok(combined)
}

fn merge_week(
    combined: &mut AssignmentPreview,
    items: &[WorkItemProposal],
    week_key: &str,
    weekly: AssignmentPreview,
    replaced_legacy_people: &mut bool,
) {
    let keys: HashSet<&str> = items.iter().map(|item| item.item_key.as_str()).collect();
    combined
        .assignments
        .retain(|row| !keys.contains(row.work_item_key.as_str()));
    combined
        .assignments
        .extend(weekly.assignments.into_iter());
    combined
        .unassigned
        .retain(|row| !keys.contains(row.work_item_key.as_str()));
    combined.unassigned.extend(weekly.unassigned);
    combined.people.retain(|person| {
        if person.week_key.as_deref() == Some(week_key) {
            false
        } else if person.week_key.is_none() && !*replaced_legacy_people {
            false
        } else {
            true
        }
    });
    *replaced_legacy_people = true;
    combined.people.extend(weekly.people);
    combined
        .unknown_availability_user_ids
        .extend(weekly.unknown_availability_user_ids);
    combined.explanations.extend(weekly.explanations);
    for unit_id in weekly.preserved_department_ids {
        if !combined.preserved_department_ids.contains(&unit_id) {
            combined.preserved_department_ids.push(unit_id);
        }
    }
    if combined.unassigned_queue_id.is_nil() {
        combined.unassigned_queue_id = weekly.unassigned_queue_id;
    }
    combined.ownership_rule = weekly.ownership_rule;
}

fn round_uncovered(rows: &[UnassignedWork]) -> f64 {
    (rows.iter().map(|row| row.hours).sum::<f64>() * 10.0).round() / 10.0
}

pub(super) fn valid(
    conn: &mut PgConnection,
    draft: &GrowthPlanDraft,
) -> Result<bool, GrowthPlanError> {
    let preview = &draft.assignment_preview;
    let mut weeks = BTreeMap::<NaiveDate, Vec<WorkAssignment>>::new();
    for item in &draft.work_items {
        if let Some(primary) = &item.assignment {
            if !preview.assignments.iter().any(|row| {
                row.work_item_key == item.item_key
                    && row.user_id == primary.user_id
                    && row.hours == primary.hours
            }) {
                return Ok(false);
            }
        }
    }
    for row in &preview.assignments {
        let Some(item) = draft
            .work_items
            .iter()
            .find(|w| w.item_key == row.work_item_key)
        else {
            return Ok(false);
        };
        weeks.entry(work_week(item)).or_default().push(row.clone());
    }
    for (week, assignments) in weeks {
        let people = live_people::load(conn, draft, week)?;
        let bookings = live_bookings::load(conn, draft, week)?;
        let key = week.to_string();
        let (people, _) = assign::resolve_availability(&people, &bookings, &key, &[]);
        let mut current = preview.clone();
        current.people = people;
        current.assignments = assignments
            .into_iter()
            .map(|mut row| {
                row.week_key = Some(key.clone());
                row
            })
            .collect();
        if !assign::fits_capacity(&current) {
            return Ok(false);
        }
    }
    Ok(true)
}

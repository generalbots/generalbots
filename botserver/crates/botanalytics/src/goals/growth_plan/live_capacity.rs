//! Reconcile proposed allocations with this workspace's current directory and calendar.
use super::{assign, live_bookings, live_people, types::*};
use chrono::{NaiveDate, Utc, Weekday};
use diesel::PgConnection;
use std::collections::BTreeMap;

fn monday(date: NaiveDate) -> NaiveDate {
    date.week(Weekday::Mon).first_day()
}

fn work_week(work: &WorkItemProposal) -> NaiveDate {
    monday(work.due_date.unwrap_or_else(|| Utc::now().date_naive()))
}

pub(super) fn refresh(
    conn: &mut PgConnection,
    draft: &GrowthPlanDraft,
    request: &mut AssignmentRequest,
) -> Result<(), GrowthPlanError> {
    let week = request
        .work_items
        .iter()
        .filter(|item| {
            request.rerun_department_id.is_none() || item.unit_id == request.rerun_department_id
        })
        .map(work_week)
        .min()
        .unwrap_or_else(|| monday(Utc::now().date_naive()));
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
    request.people = people;
    request.bookings = live_bookings::load(conn, draft, week)?;
    request.week_key = Some(week.to_string());
    Ok(())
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
        current.assignments = assignments;
        if !assign::fits_capacity(&current) {
            return Ok(false);
        }
    }
    Ok(true)
}

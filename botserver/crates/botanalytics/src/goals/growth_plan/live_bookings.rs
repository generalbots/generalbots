//! Read live Tasks and Project work scheduled in a growth-plan week.
//!
//! Tasks are scoped to the verified branch. Project's durable snapshot is
//! scoped to the verified organization because its storage contract is one
//! snapshot per organization. Mirrored Project activities are recognized by
//! their activity key or shared work ID before bookings are returned.

use super::types::{BookingInput, GrowthPlanDraft, GrowthPlanError};
use chrono::{Datelike, Days, NaiveDate, Weekday};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Date, Double, Nullable, Text, Uuid as SqlUuid};
use diesel::PgConnection;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(diesel::QueryableByName)]
struct ScopeCheck {
    #[diesel(sql_type = Bool)]
    valid: bool,
}

#[derive(diesel::QueryableByName)]
struct TaskBookingRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    assignee_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Double>)]
    estimated_hours: Option<f64>,
    #[diesel(sql_type = Nullable<Date>)]
    due_date: Option<NaiveDate>,
    #[diesel(sql_type = Text)]
    description: String,
}

fn verify_scope(conn: &mut PgConnection, draft: &GrowthPlanDraft) -> Result<(), GrowthPlanError> {
    if draft.org_id.is_nil() || draft.branch_id.is_nil() {
        return Err(GrowthPlanError::forbidden("growth_plan_scope_invalid"));
    }
    let scope = diesel::sql_query(
        "SELECT EXISTS (
             SELECT 1 FROM branches
             WHERE id = $1 AND org_id = $2 AND is_active
         ) AS valid",
    )
    .bind::<SqlUuid, _>(draft.branch_id)
    .bind::<SqlUuid, _>(draft.org_id)
    .get_result::<ScopeCheck>(conn)
    .map_err(GrowthPlanError::database)?;
    if !scope.valid {
        return Err(GrowthPlanError::forbidden("growth_plan_scope_invalid"));
    }
    Ok(())
}

fn week_end(week: NaiveDate) -> Option<NaiveDate> {
    week.checked_add_days(Days::new(7))
}

fn activity_key(text: Option<&str>) -> Option<String> {
    let marker = "Project activity:";
    let value = text?.split_once(marker)?.1.lines().next()?.trim();
    (!value.is_empty() && value != "standalone").then(|| value.to_string())
}

pub(super) fn excluded_draft_ids(
    work_items: &[super::types::WorkItemProposal],
) -> (HashSet<Uuid>, HashSet<String>) {
    let mut ids = HashSet::new();
    let mut activities = HashSet::new();
    for work in work_items {
        ids.insert(work.stable_task_id);
        if let Some(id) = work.linked_task_id {
            ids.insert(id);
        }
        if let Some(id) = work.linked_project_task_id {
            ids.insert(id);
        }
        if let Some(key) = work.project_activity_key.as_deref().map(str::trim) {
            if !key.is_empty() {
                activities.insert(key.to_string());
            }
        }
    }
    (ids, activities)
}

fn project_week_hours(
    start: NaiveDate,
    end: NaiveDate,
    week: NaiveDate,
    hours: f64,
) -> Option<f64> {
    let week_end = week_end(week)?;
    if end < start || !hours.is_finite() || hours <= 0.0 {
        return None;
    }
    let overlap_start = start.max(week);
    let overlap_end = end.min(week_end.pred_opt()?);
    if overlap_end < overlap_start {
        return None;
    }
    let total_days = (end - start).num_days() + 1;
    let overlap_days = (overlap_end - overlap_start).num_days() + 1;
    Some(hours * overlap_days as f64 / total_days as f64)
}

fn project_booking_is_mirrored(
    project_task_id: Uuid,
    user_id: Uuid,
    activity: Option<&str>,
    linked_task_ids: &[Uuid],
    task_users: &HashMap<Uuid, Uuid>,
    task_activities: &HashSet<(Uuid, String)>,
) -> bool {
    task_users.get(&project_task_id) == Some(&user_id)
        || linked_task_ids
            .iter()
            .any(|task_id| task_users.get(task_id) == Some(&user_id))
        || activity.is_some_and(|key| task_activities.contains(&(user_id, key.to_string())))
}

/// Loads active, assigned work for the Monday-keyed week in one verified
/// workspace. A task's due date places its full estimate in that week. Project
/// estimates are spread evenly across their inclusive scheduled dates and
/// divided among assigned users. Work already linked through the Tasks app is
/// emitted once; draft-created/reused work is excluded so retries stay stable.
pub(super) fn load(
    conn: &mut PgConnection,
    draft: &GrowthPlanDraft,
    week: NaiveDate,
) -> Result<Vec<BookingInput>, GrowthPlanError> {
    if week.weekday() != Weekday::Mon || week_end(week).is_none() {
        return Err(GrowthPlanError::validation("week_must_be_monday", "week"));
    }
    verify_scope(conn, draft)?;
    let end = week_end(week).expect("checked above");
    let (excluded_ids, excluded_activities) = excluded_draft_ids(&draft.work_items);

    let tasks = diesel::sql_query(
        "SELECT t.id, t.assignee_id, t.estimated_hours, t.due_date::date AS due_date,
                COALESCE(t.description, '') AS description
         FROM tasks t
         JOIN branches b ON b.id = t.branch_id
         WHERE t.branch_id = $1 AND b.org_id = $2 AND b.is_active
           AND t.assignee_id IS NOT NULL
           AND t.estimated_hours > 0
           AND lower(trim(t.status)) NOT IN ('done', 'completed', 'cancelled', 'canceled', 'archived')
         ORDER BY t.id",
    )
    .bind::<SqlUuid, _>(draft.branch_id)
    .bind::<SqlUuid, _>(draft.org_id)
    .load::<TaskBookingRow>(conn)
    .map_err(GrowthPlanError::database)?;

    let mut bookings = Vec::new();
    let mut task_users = HashMap::new();
    let mut task_activities = HashSet::new();
    for task in tasks {
        if excluded_ids.contains(&task.id) {
            continue;
        }
        let Some(user_id) = task.assignee_id else {
            continue;
        };
        let Some(hours) = task
            .estimated_hours
            .filter(|value| value.is_finite() && *value > 0.0)
        else {
            continue;
        };
        if !task.due_date.is_some_and(|due| due >= week && due < end) {
            continue;
        }
        let key = activity_key(Some(&task.description));
        task_users.insert(task.id, user_id);
        if let Some(key) = key.as_ref() {
            task_activities.insert((user_id, key.clone()));
        }
        bookings.push(BookingInput {
            source: "task".to_string(),
            source_id: task.id.to_string(),
            task_id: Some(task.id),
            project_task_id: None,
            project_activity_key: key,
            user_id,
            hours,
            week_key: Some(week.to_string()),
            locked: false,
        });
    }

    let payload = diesel::sql_query(
        "SELECT COALESCE(payload -> 'tasks', '[]'::jsonb) AS tasks
         FROM project_snapshots WHERE org_id = $1",
    )
    .bind::<SqlUuid, _>(draft.org_id)
    .get_result::<ProjectTasksPayload>(conn)
    .optional()
    .map_err(GrowthPlanError::database)?;
    let Some(payload) = payload else {
        return Ok(bookings);
    };
    let project_tasks: Vec<botproject::ProjectTask> =
        serde_json::from_value(payload.tasks).map_err(GrowthPlanError::database)?;
    for task in project_tasks {
        if task.is_milestone
            || task.is_summary
            || task.status == botproject::TaskStatus::Completed
            || task.status == botproject::TaskStatus::Cancelled
            || task.status == botproject::TaskStatus::OnHold
            || excluded_ids.contains(&task.id)
        {
            continue;
        }
        let key = activity_key(task.notes.as_deref())
            .or_else(|| activity_key(task.description.as_deref()));
        if key
            .as_ref()
            .is_some_and(|value| excluded_activities.contains(value))
        {
            continue;
        }
        let raw_hours = task
            .remaining_work_hours
            .map(f64::from)
            .or_else(|| task.estimated_hours.map(f64::from));
        let Some(raw_hours) = raw_hours else { continue };
        let Some(hours) = project_week_hours(task.start_date, task.end_date, week, raw_hours)
        else {
            continue;
        };
        if task.assigned_to.is_empty() {
            continue;
        }
        let per_user = hours / task.assigned_to.len() as f64;
        let linked_task_ids: Vec<Uuid> = task
            .meta
            .timeclock_links
            .iter()
            .filter(|link| link.active && link.activity_id == task.id)
            .map(|link| link.source_task_id)
            .collect();
        for user_id in task.assigned_to {
            // Suppress only the mirrored user's Project row. Additional Project
            // assignees remain represented even when the task is linked.
            if project_booking_is_mirrored(
                task.id,
                user_id,
                key.as_deref(),
                &linked_task_ids,
                &task_users,
                &task_activities,
            ) {
                continue;
            }
            bookings.push(BookingInput {
                source: "project".to_string(),
                source_id: task.id.to_string(),
                task_id: None,
                project_task_id: Some(task.id),
                project_activity_key: key.clone(),
                user_id,
                hours: per_user,
                week_key: Some(week.to_string()),
                locked: false,
            });
        }
    }
    Ok(bookings)
}

#[derive(diesel::QueryableByName)]
struct ProjectTasksPayload {
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    tasks: Value,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::goals::growth_plan::types::WorkItemProposal;

    fn day(value: &str) -> NaiveDate {
        NaiveDate::parse_from_str(value, "%Y-%m-%d").expect("test date")
    }

    #[test]
    fn project_hours_are_limited_to_the_requested_monday_week() {
        let monday = day("2026-02-02");
        assert_eq!(
            project_week_hours(day("2026-02-01"), day("2026-02-08"), monday, 16.0),
            Some(14.0)
        );
        assert_eq!(
            project_week_hours(day("2026-01-20"), day("2026-01-30"), monday, 16.0),
            None
        );
        assert_eq!(
            project_week_hours(day("2026-02-04"), day("2026-02-03"), monday, 16.0),
            None
        );
        assert_eq!(project_week_hours(monday, monday, monday, 0.0), None);
    }

    #[test]
    fn activity_key_is_read_from_linked_task_description() {
        assert_eq!(
            activity_key(Some(
                "Expected: ship\nProject activity: project:p1:activity:a2\nDone"
            )),
            Some("project:p1:activity:a2".to_string())
        );
        assert_eq!(activity_key(Some("Project activity: standalone")), None);
        assert_eq!(activity_key(None), None);
    }

    #[test]
    fn draft_retry_excludes_stable_and_linked_task_ids_and_activity_keys() {
        let work = work_item();
        let (ids, keys) = excluded_draft_ids(std::slice::from_ref(&work));
        assert!(ids.contains(&work.stable_task_id));
        assert!(ids.contains(&work.linked_task_id.expect("linked task id")));
        assert!(ids.contains(&work.linked_project_task_id.expect("project task id")));
        assert!(keys.contains("project:p1:activity:a1"));
    }

    #[test]
    fn linked_project_activity_is_suppressed_only_for_the_matching_task_user() {
        let project_id = Uuid::from_u128(3);
        let task_user = Uuid::from_u128(4);
        let other_user = Uuid::from_u128(5);
        let task_users = HashMap::new();
        let mut activities = HashSet::new();
        activities.insert((task_user, "project:p1:activity:a1".to_string()));
        assert!(project_booking_is_mirrored(
            project_id,
            task_user,
            Some("project:p1:activity:a1"),
            &[],
            &task_users,
            &activities
        ));
        assert!(!project_booking_is_mirrored(
            project_id,
            other_user,
            Some("project:p1:activity:a1"),
            &[],
            &task_users,
            &activities
        ));
        let mut linked_users = HashMap::new();
        linked_users.insert(project_id, other_user);
        assert!(project_booking_is_mirrored(
            project_id,
            other_user,
            None,
            &[],
            &linked_users,
            &activities
        ));
        let mut linked_task_users = HashMap::new();
        linked_task_users.insert(Uuid::from_u128(8), other_user);
        assert!(project_booking_is_mirrored(
            project_id,
            other_user,
            None,
            &[Uuid::from_u128(8)],
            &linked_task_users,
            &activities
        ));
    }

    fn work_item() -> WorkItemProposal {
        WorkItemProposal {
            item_key: "item-1".to_string(),
            stable_task_id: Uuid::from_u128(1),
            title: "Fixture task".to_string(),
            accountable_owner_id: None,
            contributor_ids: Vec::new(),
            expected_output: String::new(),
            acceptance_criteria: Vec::new(),
            required_skills: Vec::new(),
            effort_hours: 1.0,
            due_date: None,
            predecessor_keys: Vec::new(),
            predecessor_task_ids: Vec::new(),
            unit_id: None,
            key_result_key: None,
            initiative_key: None,
            project_activity_key: Some("project:p1:activity:a1".to_string()),
            standalone_allowed: false,
            assignment: None,
            unassigned_reason: None,
            linked_task_id: Some(Uuid::from_u128(2)),
            linked_project_task_id: Some(Uuid::from_u128(3)),
            linked_goal_id: None,
            completion_credits_revenue: false,
            owner_of_assignment: String::new(),
            owner_of_due_date: String::new(),
            owner_of_completion: String::new(),
            make_task_consent: false,
            autotask_consent: false,
            outreach_consent: false,
        }
    }
}

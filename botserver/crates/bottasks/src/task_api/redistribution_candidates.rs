//! #4311 — authoritative task, history and candidate loading for
//! redistribution. Everything used by the pure evaluator is read here from
//! the branch's stored rows, never trusted from the browser payload.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{
    Array, BigInt, Nullable as SqlNullable, Text, Timestamptz, Uuid as SqlUuid,
};
use uuid::Uuid;

use crate::task_api::assignee::{resolve_assignee, AssigneeRejection};
use crate::task_api::deadline_rules::is_risk_eligible;
use crate::task_api::redistribution::{
    remaining_hours, RedistributionCandidateInput, RedistributionTask,
};
use crate::task_api::redistribution_people::{
    all_active_users, custom_field_skills, default_candidate, is_directory_excluded_user,
    load_person, parse_weekly_hours, person_on_leave, person_primary_team, person_skill_names,
    user_email, user_projects,
};

#[derive(Debug, Clone, QueryableByName)]
pub(crate) struct TaskSnapshot {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Text)]
    pub status: String,
    #[diesel(sql_type = SqlNullable<SqlUuid>)]
    pub assignee_id: Option<Uuid>,
    #[diesel(sql_type = SqlNullable<SqlUuid>)]
    pub project_id: Option<Uuid>,
    #[diesel(sql_type = SqlNullable<Timestamptz>)]
    pub due_date: Option<DateTime<Utc>>,
    #[diesel(sql_type = SqlNullable<diesel::sql_types::Float8>)]
    pub estimated_hours: Option<f64>,
    #[diesel(sql_type = SqlNullable<diesel::sql_types::Float8>)]
    pub actual_hours: Option<f64>,
    #[diesel(sql_type = SqlNullable<Array<SqlNullable<Text>>>)]
    pub tags: Option<Vec<Option<String>>>,
    #[diesel(sql_type = SqlNullable<Array<SqlNullable<SqlUuid>>>)]
    pub dependencies: Option<Vec<Option<Uuid>>>,
    #[diesel(sql_type = SqlNullable<Timestamptz>)]
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(QueryableByName)]
struct OwnerEventRow {
    #[diesel(sql_type = SqlNullable<SqlUuid>)]
    from_assignee_id: Option<Uuid>,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
struct TimestampRow {
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    n: i64,
}

#[derive(QueryableByName)]
pub(crate) struct PersonLookupRow {
    #[diesel(sql_type = SqlUuid)]
    pub person_id: Uuid,
    #[diesel(sql_type = SqlNullable<Text>)]
    pub skills_text: Option<String>,
    #[diesel(sql_type = SqlNullable<Text>)]
    pub custom_fields_text: Option<String>,
}

pub(crate) fn load_branch_tasks(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> Result<Vec<TaskSnapshot>, String> {
    diesel::sql_query(
        "SELECT id, status, assignee_id, project_id, due_date, estimated_hours, actual_hours, \
                tags, dependencies, updated_at \
           FROM tasks WHERE branch_id = $1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .load::<TaskSnapshot>(conn)
    .map_err(|error| format!("Task snapshot query error: {error}"))
}

fn dependencies_of(task: &TaskSnapshot) -> Vec<Uuid> {
    task.dependencies
        .clone()
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .collect()
}

fn required_skills_for_snapshot(task: &TaskSnapshot) -> Vec<String> {
    task.tags
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .flatten()
        .filter_map(|tag| tag.strip_prefix("skill:").map(|value| value.trim().to_string()))
        .filter(|value| !value.is_empty())
        .collect()
}

pub(crate) fn build_task(
    snapshot: &TaskSnapshot,
    branch_tasks: &[TaskSnapshot],
    last_owner_response_at: Option<DateTime<Utc>>,
) -> RedistributionTask {
    let dependency_ids = dependencies_of(snapshot);
    let mut dependency_statuses = Vec::new();
    let mut dependency_assignee_ids = Vec::new();
    for dependency in &dependency_ids {
        if let Some(row) = branch_tasks.iter().find(|row| row.id == *dependency) {
            dependency_statuses.push((*dependency, row.status.clone()));
            if let Some(assignee) = row.assignee_id {
                dependency_assignee_ids.push(assignee);
            }
        }
    }
    RedistributionTask {
        id: snapshot.id,
        status: snapshot.status.clone(),
        assignee_id: snapshot.assignee_id,
        project_id: snapshot.project_id,
        due_date: snapshot.due_date,
        estimated_hours: snapshot.estimated_hours,
        actual_hours: snapshot.actual_hours,
        required_skills: required_skills_for_snapshot(snapshot),
        dependency_ids,
        dependency_statuses,
        dependency_assignee_ids,
        last_owner_response_at,
    }
}

pub(crate) fn load_last_owner_response(
    conn: &mut PgConnection,
    task_id: Uuid,
) -> Result<Option<DateTime<Utc>>, String> {
    diesel::sql_query(
        "SELECT created_at FROM task_deadline_responses \
          WHERE task_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind::<SqlUuid, _>(task_id)
    .get_result::<TimestampRow>(conn)
    .optional()
    .map(|row| row.map(|row| row.created_at))
    .map_err(|error| format!("Owner response query error: {error}"))
}

pub(crate) fn recent_owners(
    conn: &mut PgConnection,
    task_id: Uuid,
) -> Result<Vec<(Uuid, DateTime<Utc>)>, String> {
    let rows = diesel::sql_query(
        "SELECT from_assignee_id, created_at FROM task_redistribution_events \
          WHERE task_id = $1 AND decision = 'moved' ORDER BY created_at DESC LIMIT 50",
    )
    .bind::<SqlUuid, _>(task_id)
    .load::<OwnerEventRow>(conn)
    .map_err(|error| format!("Redistribution history query error: {error}"))?;
    Ok(rows
        .into_iter()
        .filter_map(|row| row.from_assignee_id.map(|id| (id, row.created_at)))
        .collect())
}

pub(crate) fn moved_in_window(
    conn: &mut PgConnection,
    task_id: Uuid,
    now: DateTime<Utc>,
    cooldown_days: i64,
) -> Result<i64, String> {
    let cutoff = now - chrono::Duration::days(cooldown_days.max(0));
    let row = diesel::sql_query(
        "SELECT count(*)::bigint AS n FROM task_redistribution_events \
          WHERE task_id = $1 AND decision = 'moved' AND created_at >= $2",
    )
    .bind::<SqlUuid, _>(task_id)
    .bind::<Timestamptz, _>(cutoff)
    .get_result::<CountRow>(conn)
    .map_err(|error| format!("Redistribution move count error: {error}"))?;
    Ok(row.n)
}

/// Recomputes identity, leave, skills, team/project membership, parallel work
/// and capacity from storage for every candidate. Client-supplied workload
/// values are discarded.
pub(crate) fn load_authoritative_candidates(
    conn: &mut PgConnection,
    branch_id: Uuid,
    moving_task_id: Uuid,
    task_due: Option<DateTime<Utc>>,
    dependency_assignee_ids: &[Uuid],
    branch_tasks: &[TaskSnapshot],
    requested: &[RedistributionCandidateInput],
    now: DateTime<Utc>,
) -> Result<Vec<RedistributionCandidateInput>, String> {
    let ids: Vec<Uuid> = if requested.is_empty() {
        all_active_users(conn, branch_id)?
    } else {
        let mut unique = Vec::with_capacity(requested.len());
        for user_id in requested.iter().map(|candidate| candidate.user_id) {
            if unique.contains(&user_id) {
                continue;
            }
            let email = user_email(conn, user_id)?;
            if is_directory_excluded_user(user_id, email.as_deref()) {
                continue;
            }
            unique.push(user_id);
        }
        unique
    };
    let today = now.date_naive();
    let deadline_day = task_due.map(|due| due.date_naive()).unwrap_or(today);
    let mut out = Vec::with_capacity(ids.len());
    for user_id in ids {
        let mut candidate = default_candidate(user_id);
        let input = requested
            .iter()
            .find(|row| row.user_id == user_id)
            .cloned();
        match resolve_assignee(conn, branch_id, user_id) {
            Ok(_) => {
                candidate.active = true;
                candidate.same_branch = Some(true);
            }
            Err(AssigneeRejection::Inactive) => {
                candidate.active = false;
                candidate.same_branch = Some(true);
            }
            Err(AssigneeRejection::Unknown | AssigneeRejection::NotAMember) => {
                candidate.active = false;
                candidate.same_branch = Some(false);
            }
        }
        let person = load_person(conn, branch_id, user_id)?;
        if let Some(person) = person.as_ref() {
            let mut skills = person
                .skills_text
                .as_deref()
                .map(|raw| skills_from_list(raw))
                .unwrap_or_default();
            skills.extend(person_skill_names(conn, person.person_id)?);
            skills.extend(custom_field_skills(person.custom_fields_text.as_deref()));
            skills.sort();
            skills.dedup_by(|left, right| {
                left.as_str().eq_ignore_ascii_case(right.as_str())
            });
            candidate.skills = skills;
            candidate.skills_known = true;
            candidate.weekly_hours =
                parse_weekly_hours(person.custom_fields_text.as_deref());
            candidate.team_id = person_primary_team(conn, person.person_id)?;
            candidate.on_leave = person_on_leave(conn, branch_id, person.person_id, today)?
                || (deadline_day != today
                    && person_on_leave(conn, branch_id, person.person_id, deadline_day)?);
        }
        candidate.project_ids = user_projects(conn, user_id)?;
        let mut committed = 0.0;
        let mut unknown = false;
        for row in branch_tasks {
            if row.id == moving_task_id
                || row.assignee_id != Some(user_id)
                || !is_risk_eligible(&row.status)
            {
                continue;
            }
            match remaining_hours(row.estimated_hours, row.actual_hours) {
                Some(hours) => committed += hours,
                None => unknown = true,
            }
        }
        let available = match candidate.weekly_hours {
            Some(weekly) if weekly.is_finite() && weekly >= 0.0 && !unknown => {
                Some((((weekly.max(0.0) - committed).max(0.0)) * 10.0).round() / 10.0)
            }
            _ => None,
        };
        candidate.committed_hours = if unknown {
            None
        } else {
            Some((committed * 10.0).round() / 10.0)
        };
        candidate.active_work_unknown = unknown;
        candidate.available_hours = available;
        candidate.hours_before_deadline = available;
        candidate.blocked = input.as_ref().is_some_and(|row| row.blocked);
        let owns_successor = branch_tasks.iter().any(|row| {
            row.assignee_id == Some(user_id)
                && row.id != moving_task_id
                && is_risk_eligible(&row.status)
                && dependencies_of(row).contains(&moving_task_id)
        });
        candidate.circular_handoff =
            dependency_assignee_ids.contains(&user_id) || owns_successor;
        out.push(candidate);
    }
    Ok(out)
}

fn skills_from_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect()
}

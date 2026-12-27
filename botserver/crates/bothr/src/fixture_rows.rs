//! #4747 — idempotent row helpers for the HR sample fixture.

use chrono::{DateTime, Utc};
use diesel::{OptionalExtension, RunQueryDsl};
use uuid::Uuid;

use super::fixture::SAMPLE_VACANCY;

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

pub(super) fn find_id(
    conn: &mut diesel::PgConnection,
    sql: &str,
    branch: Uuid,
    key: &str,
) -> Result<Option<Uuid>, String> {
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Text, _>(key)
        .get_result::<IdRow>(conn)
        .optional()
        .map(|row| row.map(|item| item.id))
        .map_err(|error| error.to_string())
}

pub(super) fn ensure_employee(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    spec: &(&str, &str, &str, &str, &str, &str, &str),
) -> Result<Uuid, String> {
    let (name, email, department, role, status, location, employment_type) = *spec;
    if let Some(id) = find_id(
        conn,
        "SELECT id FROM hr_employees WHERE branch_id = $1 AND email = $2 LIMIT 1",
        branch,
        email,
    )? {
        return Ok(id);
    }
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO hr_employees
            (id, name, email, department, role, status, hired_at, created_at, branch_id,
             updated_at, location, employment_type)
         VALUES ($1, $2, $3, $4, $5, $6, NOW() - INTERVAL '180 days', NOW(), $7,
                 NOW(), $8, $9)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(name)
    .bind::<diesel::sql_types::Text, _>(email)
    .bind::<diesel::sql_types::Text, _>(department)
    .bind::<diesel::sql_types::Text, _>(role)
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(location)
    .bind::<diesel::sql_types::Text, _>(employment_type)
    .execute(conn)
    .map_err(|error| error.to_string())?;
    Ok(id)
}

pub(super) fn ensure_vacancy(conn: &mut diesel::PgConnection, branch: Uuid) -> Result<Uuid, String> {
    let (position, department) = SAMPLE_VACANCY;
    if let Some(id) = find_id(
        conn,
        "SELECT id FROM hr_recruitment WHERE branch_id = $1 AND position = $2 LIMIT 1",
        branch,
        position,
    )? {
        return Ok(id);
    }
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO hr_recruitment
            (id, position, department, status, candidates, opened_at, branch_id, updated_at)
         VALUES ($1, $2, $3, 'open', 0, NOW(), $4, NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(position)
    .bind::<diesel::sql_types::Text, _>(department)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(|error| error.to_string())?;
    Ok(id)
}

pub(super) fn ensure_application(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    vacancy: Uuid,
    spec: &(&str, &str, &str),
) -> Result<(), String> {
    let (full_name, email, status) = *spec;
    let existing: Option<IdRow> = diesel::sql_query(
        "SELECT id FROM hr_job_applications
         WHERE branch_id = $1 AND vacancy_id = $2 AND lower(email) = lower($3) LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(vacancy)
    .bind::<diesel::sql_types::Text, _>(email)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|error| error.to_string())?;
    if existing.is_some() {
        return Ok(());
    }
    diesel::sql_query(
        "INSERT INTO hr_job_applications
            (id, vacancy_id, branch_id, full_name, email, status, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, NOW(), NOW())",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(vacancy)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(full_name)
    .bind::<diesel::sql_types::Text, _>(email)
    .bind::<diesel::sql_types::Text, _>(status)
    .execute(conn)
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) fn ensure_attendance(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    employee: Uuid,
) -> Result<(), String> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    let exists = diesel::sql_query(
        "SELECT COUNT(*) AS n FROM hr_attendance
         WHERE branch_id = $1 AND employee_id = $2 AND date = CURRENT_DATE",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(employee)
    .get_result::<CountRow>(conn)
    .map_err(|error| error.to_string())?
    .n;
    if exists > 0 {
        return Ok(());
    }
    diesel::sql_query(
        "INSERT INTO hr_attendance
            (id, employee_id, date, clock_in, clock_out, hours_worked, branch_id)
         VALUES ($1, $2, CURRENT_DATE, CURRENT_DATE::timestamptz + INTERVAL '9 hours',
                 CURRENT_DATE::timestamptz + INTERVAL '17 hours', 8.00, $3)",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(employee)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) fn ensure_time_off(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    employee: Uuid,
) -> Result<(), String> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    let exists = diesel::sql_query(
        "SELECT COUNT(*) AS n FROM hr_time_off_requests
         WHERE branch_id = $1 AND employee_id = $2 AND request_type = 'vacation'
           AND start_date = CURRENT_DATE",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(employee)
    .get_result::<CountRow>(conn)
    .map_err(|error| error.to_string())?
    .n;
    if exists > 0 {
        return Ok(());
    }
    diesel::sql_query(
        "INSERT INTO hr_time_off_requests
            (id, employee_id, branch_id, start_date, end_date, request_type, reason, status)
         VALUES ($1, $2, $3, CURRENT_DATE, CURRENT_DATE + 2, 'vacation',
                 'Sample time-off request', 'pending')",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(employee)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) fn ensure_benefit(conn: &mut diesel::PgConnection, branch: Uuid) -> Result<(), String> {
    if find_id(
        conn,
        "SELECT id FROM hr_benefits WHERE branch_id = $1 AND plan = $2 LIMIT 1",
        branch,
        "Sample Health Plan",
    )?
    .is_some()
    {
        return Ok(());
    }
    diesel::sql_query(
        "INSERT INTO hr_benefits
            (id, plan, provider, type, enrolled, monthly_cost, status, branch_id)
         VALUES ($1, 'Sample Health Plan', 'Sample Benefits', 'health', 5, 250.00, 'active', $2)",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) fn ensure_onboarding(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    employee: Uuid,
) -> Result<(), String> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    let exists = diesel::sql_query(
        "SELECT COUNT(*) AS n FROM hr_onboarding_tasks
         WHERE branch_id = $1 AND employee_id = $2 AND title = 'Complete onboarding checklist'",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(employee)
    .get_result::<CountRow>(conn)
    .map_err(|error| error.to_string())?
    .n;
    if exists > 0 {
        return Ok(());
    }
    diesel::sql_query(
        "INSERT INTO hr_onboarding_tasks
            (id, employee_id, branch_id, title, due_date, status)
         VALUES ($1, $2, $3, 'Complete onboarding checklist', CURRENT_DATE + 7, 'pending')",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(employee)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) struct ParticipantSeed<'a> {
    pub(super) employee: Uuid,
    pub(super) stage: &'a str,
    pub(super) self_text: &'a str,
    pub(super) feedback_text: &'a str,
    pub(super) self_rating: Option<i32>,
    pub(super) manager_rating: Option<i32>,
    pub(super) agreement: &'a str,
    pub(super) acknowledge: bool,
    pub(super) revision: bool,
}

pub(super) fn ensure_participant(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    cycle: Uuid,
    seed: &ParticipantSeed<'_>,
) -> Result<(), String> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    let exists = diesel::sql_query(
        "SELECT COUNT(*) AS n FROM hr_review_participants
         WHERE branch_id = $1 AND cycle_id = $2 AND employee_id = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(cycle)
    .bind::<diesel::sql_types::Uuid, _>(seed.employee)
    .get_result::<CountRow>(conn)
    .map_err(|error| error.to_string())?
    .n;
    if exists > 0 {
        return Ok(());
    }
    let now = Utc::now();
    let self_shared_at: Option<DateTime<Utc>> = (!seed.self_text.is_empty()).then_some(now);
    let feedback_shared_at: Option<DateTime<Utc>> = (!seed.feedback_text.is_empty()).then_some(now);
    let acknowledged_at: Option<DateTime<Utc>> = seed.acknowledge.then_some(now);
    let revision_requested_at: Option<DateTime<Utc>> = seed.revision.then_some(now);
    diesel::sql_query(
        "INSERT INTO hr_review_participants
            (id, branch_id, cycle_id, employee_id, stage, self_draft, self_shared,
             self_shared_at, feedback_draft, feedback_shared, feedback_shared_at,
             acknowledged_at, agreement, revision_requested_at, version, updated_at,
             self_rating, manager_rating)
         VALUES ($1, $2, $3, $4, $5, $6, $6, $7, $8, $8, $9, $10, $11, $12, 1, NOW(), $13, $14)",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(cycle)
    .bind::<diesel::sql_types::Uuid, _>(seed.employee)
    .bind::<diesel::sql_types::Text, _>(seed.stage)
    .bind::<diesel::sql_types::Text, _>(seed.self_text)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(self_shared_at)
    .bind::<diesel::sql_types::Text, _>(seed.feedback_text)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(feedback_shared_at)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(acknowledged_at)
    .bind::<diesel::sql_types::Text, _>(seed.agreement)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(revision_requested_at)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Integer>, _>(seed.self_rating)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Integer>, _>(seed.manager_rating)
    .execute(conn)
    .map_err(|error| error.to_string())?;
    Ok(())
}

pub(super) fn ensure_goal(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    employee: Uuid,
    title: &str,
    completion: i32,
    due_days: i32,
) -> Result<(), String> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    let exists = diesel::sql_query(
        "SELECT COUNT(*) AS n FROM hr_goals
         WHERE branch_id = $1 AND employee_id = $2 AND title = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(employee)
    .bind::<diesel::sql_types::Text, _>(title)
    .get_result::<CountRow>(conn)
    .map_err(|error| error.to_string())?
    .n;
    if exists > 0 {
        return Ok(());
    }
    diesel::sql_query(
        "INSERT INTO hr_goals (id, employee_id, title, completion, due_date, branch_id)
         VALUES ($1, $2, $3, $4, CURRENT_DATE + $5, $6)",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(employee)
    .bind::<diesel::sql_types::Text, _>(title)
    .bind::<diesel::sql_types::Integer, _>(completion)
    .bind::<diesel::sql_types::Integer, _>(due_days)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(conn)
    .map_err(|error| error.to_string())?;
    Ok(())
}


//! Row lookup/insert helpers for the deterministic People fixture.

use super::*;
use crate::fixture::{db_err, fixture_id, IdRow};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Nullable, Text, Uuid as SqlUuid};

fn find_id(
    conn: &mut diesel::PgConnection,
    sql: &str,
    a: Uuid,
    b: &str,
) -> Result<Option<Uuid>, String> {
    sql_query(sql)
        .bind::<SqlUuid, _>(a)
        .bind::<Text, _>(b)
        .get_result::<IdRow>(conn)
        .optional()
        .map(|row| row.map(|r| r.id))
        .map_err(|e| db_err("lookup", e))
}

pub(super) fn ensure_person(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
    user_id: Uuid,
    key: &str,
    first: &str,
    last: &str,
    email: &str,
    title: &str,
    department: &str,
    manager_id: Option<Uuid>,
) -> Result<Uuid, String> {
    if let Some(id) = find_id(
        conn,
        "SELECT id FROM people WHERE branch_id = $1 AND email = $2 LIMIT 1",
        branch_id,
        email,
    )? {
        if let Some(manager_id) = manager_id {
            sql_query(
                "UPDATE people SET manager_id = $3 \
                 WHERE id = $1 AND branch_id = $2 AND manager_id IS NULL",
            )
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(branch_id)
            .bind::<Nullable<SqlUuid>, _>(Some(manager_id))
            .execute(conn)
            .map_err(|e| db_err("person manager", e))?;
        }
        return Ok(id);
    }
    let id = fixture_id(branch_id, "person", key);
    sql_query(
        "INSERT INTO people (id, org_id, bot_id, branch_id, user_id, first_name, last_name, \
         email, phone, job_title, department, manager_id, office_location, hire_date, timezone, \
         locale, skills, social_links, custom_fields, is_active, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, '+1 555 0100', $9, $10, $11, 'Remote', \
                 '2024-03-01', 'UTC', 'en-US', ARRAY['rust']::text[], '{}'::jsonb, '{}'::jsonb, \
                 true, NOW(), NOW()) ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Nullable<SqlUuid>, _>(Some(user_id))
    .bind::<Text, _>(first)
    .bind::<Text, _>(last)
    .bind::<Text, _>(email)
    .bind::<Text, _>(title)
    .bind::<Text, _>(department)
    .bind::<Nullable<SqlUuid>, _>(manager_id)
    .execute(conn)
    .map_err(|e| db_err("person insert", e))?;
    Ok(id)
}

pub(super) fn ensure_department(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
    key: &str,
    name: &str,
    code: &str,
    head_id: Option<Uuid>,
) -> Result<Uuid, String> {
    let existing = find_id(
        conn,
        "SELECT id FROM people_departments WHERE branch_id = $1 AND code = $2 LIMIT 1",
        branch_id,
        code,
    )?;
    if let Some(id) = existing {
        if let Some(head_id) = head_id {
            sql_query(
                "UPDATE people_departments SET head_id = $3 \
                 WHERE id = $1 AND branch_id = $2 AND head_id IS NULL",
            )
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(branch_id)
            .bind::<Nullable<SqlUuid>, _>(Some(head_id))
            .execute(conn)
            .map_err(|e| db_err("department head", e))?;
        }
        return Ok(id);
    }
    let id = fixture_id(branch_id, "department", key);
    sql_query(
        "INSERT INTO people_departments (id, org_id, bot_id, name, description, code, \
         head_id, is_active, created_at, updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, true, NOW(), NOW(), $8) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<Text, _>(name)
    .bind::<Text, _>(format!("{name} department (sample)"))
    .bind::<Text, _>(code)
    .bind::<Nullable<SqlUuid>, _>(head_id)
    .bind::<SqlUuid, _>(branch_id)
    .execute(conn)
    .map_err(|e| db_err("department insert", e))?;
    Ok(id)
}

pub(super) fn ensure_skill(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
    key: &str,
    name: &str,
    category: &str,
) -> Result<Uuid, String> {
    if let Some(id) = find_id(
        conn,
        "SELECT id FROM people_skills WHERE branch_id = $1 AND name = $2 LIMIT 1",
        branch_id,
        name,
    )? {
        return Ok(id);
    }
    let id = fixture_id(branch_id, "skill", key);
    sql_query(
        "INSERT INTO people_skills (id, org_id, bot_id, name, category, description, \
         is_active, created_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, true, NOW(), $7) ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<Text, _>(name)
    .bind::<Text, _>(category)
    .bind::<Text, _>(format!("{name} (sample skill)"))
    .bind::<SqlUuid, _>(branch_id)
    .execute(conn)
    .map_err(|e| db_err("skill insert", e))?;
    Ok(id)
}

pub(super) fn ensure_team(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
    key: &str,
    name: &str,
    description: &str,
    leader_id: Option<Uuid>,
    color: &str,
) -> Result<Uuid, String> {
    if let Some(id) = find_id(
        conn,
        "SELECT id FROM people_teams WHERE branch_id = $1 AND name = $2 LIMIT 1",
        branch_id,
        name,
    )? {
        if let Some(leader_id) = leader_id {
            sql_query(
                "UPDATE people_teams SET leader_id = $3 \
                 WHERE id = $1 AND branch_id = $2 AND leader_id IS NULL",
            )
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(branch_id)
            .bind::<Nullable<SqlUuid>, _>(Some(leader_id))
            .execute(conn)
            .map_err(|e| db_err("team leader", e))?;
        }
        return Ok(id);
    }
    let id = fixture_id(branch_id, "team", key);
    sql_query(
        "INSERT INTO people_teams (id, org_id, bot_id, name, description, leader_id, \
         color, is_active, created_at, updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, true, NOW(), NOW(), $8) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<Text, _>(name)
    .bind::<Text, _>(description)
    .bind::<Nullable<SqlUuid>, _>(leader_id)
    .bind::<Text, _>(color)
    .bind::<SqlUuid, _>(branch_id)
    .execute(conn)
    .map_err(|e| db_err("team insert", e))?;
    Ok(id)
}

pub(super) fn ensure_team_member(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    team_id: Uuid,
    person_id: Uuid,
    role: &str,
    primary: bool,
    key: &str,
) -> Result<(), String> {
    let existing = sql_query(
        "SELECT id FROM people_team_members WHERE team_id = $1 AND person_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(team_id)
    .bind::<SqlUuid, _>(person_id)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|e| db_err("team member lookup", e))?;
    if existing.is_some() {
        return Ok(());
    }
    sql_query(
        "INSERT INTO people_team_members (id, team_id, person_id, role, is_primary, joined_at) \
         VALUES ($1, $2, $3, $4, $5, NOW()) ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(fixture_id(branch_id, "team_member", key))
    .bind::<SqlUuid, _>(team_id)
    .bind::<SqlUuid, _>(person_id)
    .bind::<Text, _>(role)
    .bind::<diesel::sql_types::Bool, _>(primary)
    .execute(conn)
    .map_err(|e| db_err("team member insert", e))?;
    Ok(())
}

pub(super) fn ensure_chart_entry(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
    key: &str,
    person_id: Uuid,
    reports_to_id: Option<Uuid>,
    title: &str,
    level: i32,
    order: i32,
) -> Result<(), String> {
    let existing = sql_query(
        "SELECT id FROM people_org_chart WHERE branch_id = $1 AND person_id = $2 \
         AND is_active = true LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(person_id)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|e| db_err("org chart lookup", e))?;
    if existing.is_some() {
        return Ok(());
    }
    sql_query(
        "INSERT INTO people_org_chart (id, org_id, bot_id, person_id, reports_to_id, \
         position_title, position_level, position_order, is_active, created_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, true, NOW(), $9) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(fixture_id(branch_id, "org_chart", key))
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(person_id)
    .bind::<Nullable<SqlUuid>, _>(reports_to_id)
    .bind::<Text, _>(title)
    .bind::<diesel::sql_types::Int4, _>(level)
    .bind::<diesel::sql_types::Int4, _>(order)
    .bind::<SqlUuid, _>(branch_id)
    .execute(conn)
    .map_err(|e| db_err("org chart insert", e))?;
    Ok(())
}

pub(super) fn ensure_person_skill(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    person_id: Uuid,
    skill_id: Uuid,
    key: &str,
) -> Result<(), String> {
    let existing = sql_query(
        "SELECT id FROM people_person_skills WHERE person_id = $1 AND skill_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(person_id)
    .bind::<SqlUuid, _>(skill_id)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|e| db_err("person skill lookup", e))?;
    if existing.is_some() {
        return Ok(());
    }
    sql_query(
        "INSERT INTO people_person_skills (id, person_id, skill_id, proficiency_level, \
         years_experience, created_at) VALUES ($1, $2, $3, 4, 3.5, NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(fixture_id(branch_id, "person_skill", key))
    .bind::<SqlUuid, _>(person_id)
    .bind::<SqlUuid, _>(skill_id)
    .execute(conn)
    .map_err(|e| db_err("person skill insert", e))?;
    Ok(())
}

pub(super) fn ensure_time_off(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
    key: &str,
    person_id: Uuid,
    status: &str,
    approved_by: Option<Uuid>,
) -> Result<(), String> {
    sql_query(
        "INSERT INTO people_time_off (id, org_id, bot_id, person_id, time_off_type, status, \
         start_date, end_date, hours_requested, reason, approved_by, approved_at, created_at, \
         updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, 'vacation', $5, DATE '2026-08-10', DATE '2026-08-14', \
                 40, 'Sample vacation request', $6, \
                 CASE WHEN $5 = 'approved' THEN TIMESTAMPTZ '2026-07-20 12:00:00+00' ELSE NULL END, \
                 NOW(), NOW(), $7) ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(fixture_id(branch_id, "time_off", key))
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(person_id)
    .bind::<Text, _>(status)
    .bind::<Nullable<SqlUuid>, _>(approved_by)
    .bind::<SqlUuid, _>(branch_id)
    .execute(conn)
    .map_err(|e| db_err("time off insert", e))?;
    Ok(())
}

pub(super) fn ensure_contact(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
    user_id: Uuid,
    key: &str,
    first: &str,
    last: &str,
    email: &str,
    company: &str,
    title: &str,
) -> Result<Uuid, String> {
    if let Some(id) = find_id(
        conn,
        "SELECT id FROM xrm_contacts WHERE branch_id = $1 AND lower(email) = lower($2) LIMIT 1",
        branch_id,
        email,
    )? {
        return Ok(id);
    }
    let id = fixture_id(branch_id, "contact", key);
    sql_query(
        "INSERT INTO xrm_contacts (id, org_id, bot_id, first_name, last_name, email, phone, \
         company, job_title, source, status, tags, custom_fields, notes, owner_id, created_at, \
         updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, '+1 555 1100', $7, $8, 'import', 'active', \
                 ARRAY['gb-sample']::text[], '{}'::jsonb, 'Sample contact', $9, NOW(), NOW(), $10) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<Text, _>(first)
    .bind::<Text, _>(last)
    .bind::<Text, _>(email)
    .bind::<Text, _>(company)
    .bind::<Text, _>(title)
    .bind::<Nullable<SqlUuid>, _>(Some(user_id))
    .bind::<SqlUuid, _>(branch_id)
    .execute(conn)
    .map_err(|e| db_err("contact insert", e))?;
    Ok(id)
}

pub(super) fn ensure_activity(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
    user_id: Uuid,
    key: &str,
    contact_id: Uuid,
    activity_type: &str,
    subject: &str,
    description: &str,
    due_at: Option<&str>,
    completed_at: Option<&str>,
    outcome: Option<&str>,
) -> Result<(), String> {
    sql_query(
        "INSERT INTO xrm_activities (id, org_id, bot_id, contact_id, activity_type, subject, \
         description, due_date, completed_at, outcome, owner_id, created_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $10::timestamptz, $11::timestamptz, $12, $8, \
                 COALESCE($11::timestamptz, $10::timestamptz, \
                          TIMESTAMPTZ '2026-08-01 09:00:00+00'), $9) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(fixture_id(branch_id, "activity", key))
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<Nullable<SqlUuid>, _>(Some(contact_id))
    .bind::<Text, _>(activity_type)
    .bind::<Text, _>(subject)
    .bind::<Text, _>(description)
    .bind::<Nullable<SqlUuid>, _>(Some(user_id))
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Nullable<Text>, _>(due_at)
    .bind::<Nullable<Text>, _>(completed_at)
    .bind::<Nullable<Text>, _>(outcome)
    .execute(conn)
    .map_err(|e| db_err("activity insert", e))?;
    Ok(())
}

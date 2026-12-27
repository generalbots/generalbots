//! Diesel writers for the Goals MVP fixture (#4744).
//!
//! Every write is scoped to the sample tenant's org/branch and guarded by a
//! deterministic id or natural key, so rerunning `seed_goals_pack` converges on
//! the same rows without duplicating check-ins, comments, tasks, projects or
//! entity links.

use chrono::{Duration, NaiveDate};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Array, Date, Double, Nullable, Text, Uuid as SqlUuid};
use uuid::Uuid;

use super::fixture::{
    fixture_id, FIXTURE_PROJECT_DESCRIPTION, FIXTURE_PROJECT_NAME, FIXTURE_TASK_DESCRIPTION,
    FIXTURE_TASK_TITLE,
};
use super::{FixtureCheckIn, KeyResultFixtureState, SeasonWindow};
use crate::db::Scopes;

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

pub(crate) fn lookup_key_result_stored(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    objective_id: Uuid,
    title: &str,
) -> Result<Option<Uuid>, String> {
    sql_query(
        "SELECT id FROM okr_key_results \
          WHERE objective_id = $1 AND org_id = $2 AND branch_id = $3 AND title = $4 LIMIT 1",
    )
    .bind::<SqlUuid, _>(objective_id)
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.branch_id)
    .bind::<Text, _>(title)
    .get_result::<IdRow>(conn)
    .optional()
    .map(|row| row.map(|row| row.id))
    .map_err(|error| format!("key result lookup failed: {error}"))
}

/// Applies the fixture status and due date only while the key result has no
/// check-ins yet. A fresh seed updates the inserted row; rerunning after the
/// check-ins exist never overwrites a human edit.
pub(crate) fn ensure_key_result_fixture_state(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    key_result_id: Uuid,
    state: &KeyResultFixtureState,
) -> Result<(), String> {
    sql_query(
        "UPDATE okr_key_results SET status = $1, due_date = $2 \
          WHERE id = $3 AND org_id = $4 AND branch_id = $5 \
            AND NOT EXISTS (SELECT 1 FROM okr_checkins WHERE key_result_id = $3)",
    )
    .bind::<Text, _>(state.status)
    .bind::<Date, _>(state.due_date)
    .bind::<SqlUuid, _>(key_result_id)
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.branch_id)
    .execute(conn)
    .map_err(|error| format!("key result fixture state update failed: {error}"))?;
    Ok(())
}

fn fixture_date(season: &SeasonWindow, offset_days: i64) -> NaiveDate {
    season.start + Duration::days(offset_days)
}

fn insert_check_in(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    key_result_id: Uuid,
    key_result_title: &str,
    check_in: &FixtureCheckIn,
    season: &SeasonWindow,
) -> Result<(), String> {
    let id = fixture_id(
        "checkin",
        &format!("{}:{}:{}", s.branch_id, key_result_title, check_in.offset_days),
    );
    let created = fixture_date(season, check_in.offset_days);
    sql_query(
        "INSERT INTO okr_checkins (id, org_id, bot_id, key_result_id, user_id, \
                                   previous_value, new_value, note, confidence, blockers, \
                                   source, created_at, branch_id, commitment_revision) \
         VALUES ($1, $2, $3, $4, $5, $6::numeric, $7::numeric, $8, $9, $10, \
                 'manual', ($11::timestamp AT TIME ZONE 'UTC'), $12, 0) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.bot_id)
    .bind::<SqlUuid, _>(key_result_id)
    .bind::<SqlUuid, _>(s.user_id)
    .bind::<Nullable<Double>, _>(Some(check_in.previous_value))
    .bind::<Double, _>(check_in.new_value)
    .bind::<Text, _>(check_in.note)
    .bind::<Text, _>(check_in.confidence)
    .bind::<Nullable<Text>, _>(check_in.blockers)
    .bind::<Date, _>(created)
    .bind::<SqlUuid, _>(s.branch_id)
    .execute(conn)
    .map_err(|error| format!("check-in fixture insert failed: {error}"))?;
    Ok(())
}

pub(crate) fn insert_fixture_check_ins(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    key_result_id: Uuid,
    key_result_title: &str,
    state: &KeyResultFixtureState,
    season: &SeasonWindow,
) -> Result<(), String> {
    for check_in in &state.check_ins {
        insert_check_in(conn, s, key_result_id, key_result_title, check_in, season)?;
    }
    Ok(())
}

pub(crate) fn insert_fixture_comment(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    objective_id: Option<Uuid>,
    key_result_id: Option<Uuid>,
    target_key: &str,
    content: &str,
    offset_days: i64,
    season: &SeasonWindow,
) -> Result<(), String> {
    let id = fixture_id(
        "comment",
        &format!("{}:{}:{}", s.branch_id, target_key, offset_days),
    );
    let created = fixture_date(season, offset_days);
    sql_query(
        "INSERT INTO okr_comments (id, org_id, bot_id, objective_id, key_result_id, \
                                   user_id, content, parent_comment_id, created_at, \
                                   updated_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, \
                 ($8::timestamp AT TIME ZONE 'UTC'), ($8::timestamp AT TIME ZONE 'UTC'), $9) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<SqlUuid, _>(s.bot_id)
    .bind::<Nullable<SqlUuid>, _>(objective_id)
    .bind::<Nullable<SqlUuid>, _>(key_result_id)
    .bind::<SqlUuid, _>(s.user_id)
    .bind::<Text, _>(content)
    .bind::<Date, _>(created)
    .bind::<SqlUuid, _>(s.branch_id)
    .execute(conn)
    .map_err(|error| format!("comment fixture insert failed: {error}"))?;
    Ok(())
}

pub(crate) fn ensure_fixture_task(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    season: &SeasonWindow,
) -> Result<Uuid, String> {
    let existing = sql_query("SELECT id FROM tasks WHERE branch_id = $1 AND title = $2 LIMIT 1")
        .bind::<SqlUuid, _>(s.branch_id)
        .bind::<Text, _>(FIXTURE_TASK_TITLE)
        .get_result::<IdRow>(conn)
        .optional()
        .map_err(|error| format!("fixture task lookup failed: {error}"))?;
    if let Some(row) = existing {
        return Ok(row.id);
    }
    let id = fixture_id("task", &format!("{}:{}", s.branch_id, FIXTURE_TASK_TITLE));
    sql_query(
        "INSERT INTO tasks (id, title, description, status, priority, assignee_id, \
                            reporter_id, due_date, tags, estimated_hours, actual_hours, \
                            progress, created_at, updated_at, branch_id) \
         VALUES ($1, $2, $3, 'in_progress', 'medium', $4, $4, \
                 ($5::timestamp AT TIME ZONE 'UTC'), $6, 8, 2, 25, \
                 NOW(), NOW(), $7) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(FIXTURE_TASK_TITLE)
    .bind::<Text, _>(FIXTURE_TASK_DESCRIPTION)
    .bind::<Nullable<SqlUuid>, _>(Some(s.user_id))
    .bind::<Date, _>(season.end)
    .bind::<Array<Text>, _>(vec!["demo".to_string()])
    .bind::<SqlUuid, _>(s.branch_id)
    .execute(conn)
    .map_err(|error| format!("fixture task insert failed: {error}"))?;
    Ok(id)
}

pub(crate) fn ensure_fixture_project(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
) -> Result<Uuid, String> {
    let existing = sql_query("SELECT id FROM projects WHERE org = $1 AND name = $2 LIMIT 1")
        .bind::<Text, _>(&s.org_str)
        .bind::<Text, _>(FIXTURE_PROJECT_NAME)
        .get_result::<IdRow>(conn)
        .optional()
        .map_err(|error| format!("fixture project lookup failed: {error}"))?;
    if let Some(row) = existing {
        return Ok(row.id);
    }
    let id = fixture_id(
        "project",
        &format!("{}:{}", s.org_id, FIXTURE_PROJECT_NAME),
    );
    sql_query(
        "INSERT INTO projects (id, org, name, project_type, deploy_target, environment, \
                               status, description, created_at, updated_at) \
         VALUES ($1, $2, $3, 'web', 'production', 'dev', 'active', $4, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<Text, _>(&s.org_str)
    .bind::<Text, _>(FIXTURE_PROJECT_NAME)
    .bind::<Text, _>(FIXTURE_PROJECT_DESCRIPTION)
    .execute(conn)
    .map_err(|error| format!("fixture project insert failed: {error}"))?;
    Ok(id)
}

pub(crate) fn ensure_fixture_entity_link(
    conn: &mut diesel::PgConnection,
    s: &Scopes,
    source_kind: &str,
    source_id: Uuid,
    source_title: &str,
    target_title: &str,
    objective_id: Uuid,
) -> Result<(), String> {
    sql_query(
        "INSERT INTO entity_links \
         (org_id, source_kind, source_id, source_title, target_kind, target_id, \
          target_title, created_by) \
         VALUES ($1, $2, $3, $4, 'goal', $5, $6, $7) \
         ON CONFLICT (org_id, source_kind, source_id, target_kind, target_id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(s.org_id)
    .bind::<Text, _>(source_kind)
    .bind::<Text, _>(source_id.to_string())
    .bind::<Text, _>(source_title)
    .bind::<Text, _>(objective_id.to_string())
    .bind::<Text, _>(target_title)
    .bind::<SqlUuid, _>(s.user_id)
    .execute(conn)
    .map_err(|error| format!("fixture entity link insert failed: {error}"))?;
    Ok(())
}

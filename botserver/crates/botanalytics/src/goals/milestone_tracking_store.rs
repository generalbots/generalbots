//! #4270 — small tracking helpers shared by milestone writes.

use super::*;
use diesel::sql_types::{Array, BigInt, Nullable, Text, Uuid as SqlUuid};
use std::collections::HashMap;

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    count: i64,
}

#[derive(QueryableByName)]
struct UserRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    name: String,
}

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

pub(crate) fn load_user_names(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, String>, GoalsError> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = diesel::sql_query(
        "SELECT id, COALESCE(NULLIF(username, ''), email, '') AS name \
           FROM users WHERE id = ANY($1)",
    )
    .bind::<Array<SqlUuid>, _>(ids.to_vec())
    .load::<UserRow>(conn)
    .map_err(|error| GoalsError::Database(error.to_string()))?;
    Ok(rows.into_iter().map(|row| (row.id, row.name)).collect())
}

pub(crate) fn count_milestone_changes(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    key_result_id: Uuid,
) -> Result<i64, GoalsError> {
    diesel::sql_query(
        "SELECT COUNT(*)::bigint AS count FROM okr_checkins \
          WHERE org_id = $1 AND branch_id = $2 AND key_result_id = $3 AND source = 'milestone'",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(key_result_id)
    .get_result::<CountRow>(conn)
    .map(|row| row.count)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn insert_milestone_check_in(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    bot_id: Uuid,
    key_result_id: Uuid,
    user_id: Uuid,
    previous_value: f64,
    new_value: f64,
    note: &str,
) -> Result<Uuid, GoalsError> {
    diesel::sql_query(
        "INSERT INTO okr_checkins \
            (org_id, branch_id, bot_id, key_result_id, user_id, previous_value, \
             new_value, note, confidence, source) \
         VALUES ($1, $2, $3, $4, $5, $6::numeric, $7::numeric, $8, 'high', 'milestone') RETURNING id",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(key_result_id)
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(previous_value.to_string())
    .bind::<Text, _>(new_value.to_string())
    .bind::<Nullable<Text>, _>(Some(note))
    .get_result::<IdRow>(conn)
    .map(|row| row.id)
    .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn update_key_result_value(
    conn: &mut PgConnection,
    key_result_id: Uuid,
    new_value: f64,
    status: &str,
) -> Result<(), GoalsError> {
    diesel::sql_query(
        "UPDATE okr_key_results SET current_value = $2::numeric, status = $3, updated_at = NOW() \
          WHERE id = $1",
    )
    .bind::<SqlUuid, _>(key_result_id)
    .bind::<Text, _>(new_value.to_string())
    .bind::<Text, _>(status)
    .execute(conn)
    .map(|_| ())
    .map_err(|error| GoalsError::Database(error.to_string()))
}

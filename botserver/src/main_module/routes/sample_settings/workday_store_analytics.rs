//! Derived sample analytics and counters (#4244).

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Jsonb, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use super::workday_store_rows::{pool_err, Pool};

#[derive(QueryableByName)]
struct PayloadRow {
    #[diesel(sql_type = Jsonb)]
    payload: Value,
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    n: i64,
}

fn count_query(conn: &mut PgConnection, sql: &str, run_id: Uuid) -> i64 {
    sql_query(sql)
        .bind::<SqlUuid, _>(run_id)
        .get_result::<CountRow>(conn)
        .map(|row| row.n)
        .unwrap_or(0)
}

pub(crate) fn refresh_analytics(pool: &Pool, run_id: Uuid) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    let tracker_payload: Option<Value> = sql_query(
        "SELECT payload FROM sample_workday_records \
         WHERE run_id = $1 AND app_id = 'sheet' AND record_key = 'tracker' LIMIT 1",
    )
    .bind::<SqlUuid, _>(run_id)
    .load::<PayloadRow>(&mut conn)
    .map_err(|error| pool_err(error))?
    .into_iter()
    .next()
    .map(|row| row.payload);
    let (checked, planned) = tracker_payload
        .as_ref()
        .and_then(|payload| payload.get("totals"))
        .map(|totals| {
            (
                totals.get("checked").and_then(Value::as_i64).unwrap_or(0),
                totals.get("planned").and_then(Value::as_i64).unwrap_or(0),
            )
        })
        .unwrap_or((0, 0));
    let tasks_completed = count_query(
        &mut conn,
        "SELECT count(*)::bigint AS n FROM sample_workday_records \
         WHERE run_id = $1 AND app_id = 'tasks' AND payload->>'status' IN ('done', 'completed')",
        run_id,
    );
    let tasks_pending = count_query(
        &mut conn,
        "SELECT count(*)::bigint AS n FROM sample_workday_records \
         WHERE run_id = $1 AND app_id = 'tasks' AND payload->>'status' NOT IN ('done', 'completed', 'cancelled')",
        run_id,
    );
    let approvals_pending = count_query(
        &mut conn,
        "SELECT count(*)::bigint AS n FROM sample_workday_records \
         WHERE run_id = $1 AND app_id = 'approvals' AND payload->>'status' = 'pending'",
        run_id,
    );
    let approvals_returned = count_query(
        &mut conn,
        "SELECT count(*)::bigint AS n FROM sample_workday_records \
         WHERE run_id = $1 AND app_id = 'approvals' AND payload->>'status' = 'returned'",
        run_id,
    );
    let approvals_approved = count_query(
        &mut conn,
        "SELECT count(*)::bigint AS n FROM sample_workday_records \
         WHERE run_id = $1 AND app_id = 'approvals' AND payload->>'status' = 'approved'",
        run_id,
    );
    let mail_unread = count_query(
        &mut conn,
        "SELECT count(*)::bigint AS n FROM sample_workday_records \
         WHERE run_id = $1 AND app_id = 'mail' AND payload->>'folder' = 'INBOX' \
           AND COALESCE((payload->>'read')::boolean, false) = false",
        run_id,
    );
    let files = count_query(
        &mut conn,
        "SELECT count(*)::bigint AS n FROM sample_workday_drive_objects WHERE run_id = $1",
        run_id,
    );
    let id = Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("sample-workday-record:{run_id}:analytics:dashboard").as_bytes(),
    );
    let payload = json!({
        "title": "Sample analytics",
        "checked": checked,
        "planned": planned,
        "pending": planned - checked,
        "tasks_completed": tasks_completed,
        "tasks_pending": tasks_pending,
        "approvals_pending": approvals_pending,
        "approvals_returned": approvals_returned,
        "approvals_approved": approvals_approved,
        "mail_unread": mail_unread,
        "files": files,
        "derived_from_records": true,
        "sample": true
    });
    sql_query(
        "INSERT INTO sample_workday_records \
         (id, run_id, app_id, group_id, record_key, record_type, payload, version, created_at, updated_at) \
         VALUES ($1, $2, 'analytics', 'operations', 'dashboard', 'analytics.dashboard', $3, 1, NOW(), NOW()) \
         ON CONFLICT (run_id, app_id, record_key) DO UPDATE SET \
         payload = EXCLUDED.payload, updated_at = NOW()",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(run_id)
    .bind::<Jsonb, _>(&payload)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    Ok(())
}


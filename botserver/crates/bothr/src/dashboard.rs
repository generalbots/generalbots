use axum::{
    http::{header, HeaderMap, StatusCode},
    Json,
};
use botcore::shared::tenant::{branch_from_request, org_from_request};
use chrono::{DateTime, Utc};
use diesel::{
    sql_types::{BigInt, Jsonb, Nullable, Timestamptz},
    OptionalExtension, RunQueryDsl,
};
use serde_json::{json, Value};
use crate::{db, storage::ensure_schema_sync};

#[derive(diesel::QueryableByName)]
struct Snapshot {
    #[diesel(sql_type = BigInt)]
    headcount: i64,
    #[diesel(sql_type = BigInt)]
    on_leave: i64,
    #[diesel(sql_type = BigInt)]
    open_requisitions: i64,
    #[diesel(sql_type = Nullable<Jsonb>)]
    active_cycle: Option<Value>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    source_updated_at: Option<DateTime<Utc>>,
}

type DashboardResponse = ([(header::HeaderName, &'static str); 1], Json<Value>);

pub(crate) async fn load(headers: HeaderMap) -> Result<DashboardResponse, (StatusCode, String)> {
    let denied = || (StatusCode::FORBIDDEN, "Authorized HR branch required".to_string());
    ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|error| {
        log::error!("HR summary database connection failed: {error}");
        (StatusCode::INTERNAL_SERVER_ERROR, "HR summary unavailable".to_string())
    })?;
    // Cookie/opaque suite sessions carry no JWT branch claim; resolve their
    // organization and first active branch through the shared tenant helpers.
    let org = org_from_request(&headers)
        .filter(|id| !id.is_nil())
        .ok_or_else(denied)?;
    let branch = branch_from_request(&headers, &mut conn)
        .filter(|id| !id.is_nil())
        .ok_or_else(denied)?;

    // Headcount and vacancies are current branch-wide counts. Review counts
    // belong to the active cycle covering the current date (latest start wins).
    // Use one statement so all fields see the same database snapshot.
    let snapshot = diesel::sql_query(
        "WITH scope AS (
            SELECT id FROM branches WHERE id = $1 AND org_id = $2 AND is_active
         ), employees AS (
            SELECT status, updated_at FROM hr_employees WHERE branch_id = (SELECT id FROM scope)
         ), requisitions AS (
            SELECT status, updated_at FROM hr_recruitment WHERE branch_id = (SELECT id FROM scope)
         ), cycle AS (
            SELECT id, name, start_date, end_date, completed, total, updated_at
            FROM hr_review_cycles WHERE branch_id = (SELECT id FROM scope)
              AND status = 'active' AND CURRENT_DATE BETWEEN start_date AND end_date
            ORDER BY start_date DESC, updated_at DESC NULLS LAST, id LIMIT 1
         ), source_changes AS (
            SELECT updated_at FROM employees
            UNION ALL SELECT updated_at FROM requisitions
            UNION ALL SELECT updated_at FROM cycle
         )
         SELECT
            (SELECT count(*) FROM employees WHERE status IN ('active', 'on_leave')) AS headcount,
            (SELECT count(*) FROM employees WHERE status = 'on_leave') AS on_leave,
            (SELECT count(*) FROM requisitions WHERE status = 'open') AS open_requisitions,
            (SELECT jsonb_build_object('id', id, 'name', name, 'start_date', start_date,
                'end_date', end_date, 'completed', completed, 'total', total) FROM cycle) AS active_cycle,
            (SELECT CASE WHEN count(*) = count(updated_at) THEN max(updated_at) END
                FROM source_changes) AS source_updated_at
         FROM scope",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(org)
    .get_result::<Snapshot>(&mut conn)
    .optional()
    .map_err(db::map_diesel_err)?
    .ok_or_else(denied)?;

    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "scope": { "org_id": org, "branch_id": branch },
            "headcount": snapshot.headcount,
            "on_leave": snapshot.on_leave,
            "open_requisitions": snapshot.open_requisitions,
            "active_cycle": snapshot.active_cycle,
            "source_updated_at": snapshot.source_updated_at,
        })),
    ))
}

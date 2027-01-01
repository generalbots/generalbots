//! Persistence for accepted task attribution events (#4532).
//!
//! Events are append-only and idempotent by their stable source event id.
//! Reconciliation always reads the stored events for one employee workday
//! together with the accepted punch log; attendance and attribution remain
//! independent records.

use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use diesel::sql_types::{Date, Nullable, Timestamptz, Uuid as SqlUuid};
use diesel::RunQueryDsl;
use uuid::Uuid;

use crate::allocation_reconcile::TaskAttributionEvent;
use crate::db;
use crate::storage::ensure_schema_sync;

#[derive(diesel::QueryableByName)]
struct AttributionRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    employee_id: Uuid,
    #[diesel(sql_type = Date)]
    workday: NaiveDate,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    task_id: Option<Uuid>,
    #[diesel(sql_type = Timestamptz)]
    ts: DateTime<Utc>,
}

impl AttributionRow {
    fn into_event(self) -> TaskAttributionEvent {
        TaskAttributionEvent {
            branch_id: self.branch_id,
            employee_id: self.employee_id,
            workday: self.workday,
            source_event_id: self.id,
            task_id: self.task_id,
            at: self.ts,
        }
    }
}

const SELECT_COLUMNS: &str = "id, branch_id, employee_id, workday, task_id, ts";

fn connect() -> Result<diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>, (StatusCode, String)> {
    let pool = db::pool()?;
    pool.get()
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {error}")))
}

/// Loads every stored attribution event for one employee workday, oldest first.
pub fn load_attributions(
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
) -> Result<Vec<TaskAttributionEvent>, (StatusCode, String)> {
    if branch_id.is_nil() || employee_id.is_nil() {
        return Ok(Vec::new());
    }
    ensure_schema_sync()?;
    let mut conn = connect()?;
    load_attributions_on(&mut conn, branch_id, employee_id, workday)
}

pub(crate) fn load_attributions_on(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
) -> Result<Vec<TaskAttributionEvent>, (StatusCode, String)> {
    if branch_id.is_nil() || employee_id.is_nil() {
        return Ok(Vec::new());
    }
    let rows: Vec<AttributionRow> = diesel::sql_query(format!(
        "SELECT {SELECT_COLUMNS} FROM timeclock_task_attributions
         WHERE branch_id = $1 AND employee_id = $2 AND workday = $3
         ORDER BY ts ASC, id ASC"
    ))
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(employee_id)
    .bind::<Date, _>(workday)
    .load(conn)
    .map_err(db::map_diesel_err)?;
    Ok(rows.into_iter().map(AttributionRow::into_event).collect())
}

/// Inserts an attribution event once; replaying the same source id is a no-op.
/// Returns `true` when a new row was written.
pub fn insert_attribution(
    event: &TaskAttributionEvent,
    created_by: Option<Uuid>,
) -> Result<bool, (StatusCode, String)> {
    if event.branch_id.is_nil() || event.employee_id.is_nil() || event.source_event_id.is_nil() {
        return Err((
            StatusCode::BAD_REQUEST,
            "A branch, employee and source event id are required.".to_string(),
        ));
    }
    ensure_schema_sync()?;
    let mut conn = connect()?;
    insert_attribution_on(&mut conn, event, created_by)
}

pub(crate) fn insert_attribution_on(
    conn: &mut diesel::PgConnection,
    event: &TaskAttributionEvent,
    created_by: Option<Uuid>,
) -> Result<bool, (StatusCode, String)> {
    if event.branch_id.is_nil() || event.employee_id.is_nil() || event.source_event_id.is_nil() {
        return Err((
            StatusCode::BAD_REQUEST,
            "A branch, employee and source event id are required.".to_string(),
        ));
    }
    let affected = diesel::sql_query(
        "INSERT INTO timeclock_task_attributions
         (id, branch_id, employee_id, workday, task_id, ts, created_by, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(event.source_event_id)
    .bind::<SqlUuid, _>(event.branch_id)
    .bind::<SqlUuid, _>(event.employee_id)
    .bind::<Date, _>(event.workday)
    .bind::<Nullable<SqlUuid>, _>(event.task_id)
    .bind::<Timestamptz, _>(event.at)
    .bind::<Nullable<SqlUuid>, _>(created_by)
    .execute(conn)
    .map_err(db::map_diesel_err)?;
    Ok(affected > 0)
}

use axum::http::StatusCode;
use diesel::RunQueryDsl;

use crate::db;

const TIME_CLOCK_DDL: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS timeclock_events (
        id UUID PRIMARY KEY,
        employee_id UUID NOT NULL,
        kind VARCHAR(20) NOT NULL,
        ts TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        notes TEXT,
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
    )",
    "CREATE TABLE IF NOT EXISTS timeclock_records (
        id UUID PRIMARY KEY,
        employee_id UUID NOT NULL,
        date DATE NOT NULL,
        clock_in TIMESTAMPTZ NOT NULL,
        clock_out TIMESTAMPTZ,
        hours_worked NUMERIC(8,2) NOT NULL DEFAULT 0,
        status VARCHAR(30) NOT NULL DEFAULT 'open',
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
    )",
    "CREATE TABLE IF NOT EXISTS timeclock_overtime (
        id UUID PRIMARY KEY,
        employee_id UUID NOT NULL,
        date DATE NOT NULL,
        hours NUMERIC(8,2) NOT NULL DEFAULT 0,
        reason TEXT NOT NULL DEFAULT '',
        status VARCHAR(30) NOT NULL DEFAULT 'pending',
        approved_by UUID,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
    )",
    "CREATE TABLE IF NOT EXISTS timeclock_reports (
        id UUID PRIMARY KEY,
        period TEXT NOT NULL,
        total_hours NUMERIC(10,2) NOT NULL DEFAULT 0,
        overtime_hours NUMERIC(10,2) NOT NULL DEFAULT 0,
        employees BIGINT NOT NULL DEFAULT 0,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
    )",
    "CREATE TABLE IF NOT EXISTS timeclock_allocations (
        id UUID PRIMARY KEY,
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        source_task_id UUID NOT NULL,
        employee_id UUID NOT NULL,
        workday DATE NOT NULL,
        minutes INTEGER NOT NULL DEFAULT 0,
        revision BIGINT NOT NULL DEFAULT 1,
        status VARCHAR(20) NOT NULL DEFAULT 'confirmed',
        updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "CREATE TABLE IF NOT EXISTS timeclock_task_attributions (
        id UUID PRIMARY KEY,
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        employee_id UUID NOT NULL,
        workday DATE NOT NULL,
        task_id UUID,
        ts TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        created_by UUID,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "CREATE INDEX IF NOT EXISTS timeclock_task_attributions_day
        ON timeclock_task_attributions (branch_id, employee_id, workday, ts)",
    "CREATE TABLE IF NOT EXISTS timeclock_task_source_totals (
        branch_id UUID NOT NULL,
        task_id UUID NOT NULL,
        source_hours DOUBLE PRECISION NOT NULL DEFAULT 0,
        updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        PRIMARY KEY (branch_id, task_id)
    )",
];

/// Creates the app-local tables on an existing connection (used by the
/// fixture seeding path, which already owns a connection).
pub(crate) fn ensure_schema_sync_conn(
    conn: &mut diesel::PgConnection,
) -> Result<(), diesel::result::Error> {
    for sql in TIME_CLOCK_DDL {
        diesel::sql_query(*sql).execute(conn)?;
    }
    Ok(())
}

pub fn ensure_schema_sync() -> Result<(), (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    ensure_schema_sync_conn(&mut conn).map_err(db::map_diesel_err)?;
    Ok(())
}

//! Runtime reconciliation → persisted Timeclock allocations (#4532).
//!
//! Reconciled workday segments are mirrored into `timeclock_allocations`, the
//! confirmed-workday boundary consumed by Project (#4533). Each task row keeps
//! a deterministic id across revisions so Project can replace only that source
//! contribution without double-counting. Tasks `actual_hours` is derived from
//! confirmed slices while preserving distinct manual or imported work.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use axum::http::StatusCode;
use chrono::NaiveDate;
use diesel::sql_types::{BigInt, Date, Double, Nullable, Text, Uuid as SqlUuid};
use diesel::{Connection, OptionalExtension, RunQueryDsl};
use uuid::Uuid;

use crate::allocation::{AllocationStatus, MAX_WORKDAY_MINUTES};
use crate::allocation_reconcile::AllocationReconciliation;
use crate::db;
use crate::storage::ensure_schema_sync;

#[derive(diesel::QueryableByName)]
struct ExistingRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    source_task_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    minutes: i32,
    #[diesel(sql_type = BigInt)]
    revision: i64,
    #[diesel(sql_type = Text)]
    status: String,
}

fn connect() -> Result<
    diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>,
    (StatusCode, String),
> {
    let pool = db::pool()?;
    pool.get()
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {error}")))
}

fn load_rows(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
) -> Result<Vec<ExistingRow>, (StatusCode, String)> {
    diesel::sql_query(
        "SELECT id, source_task_id, minutes, revision, status
         FROM timeclock_allocations
         WHERE branch_id = $1 AND employee_id = $2 AND workday = $3
         ORDER BY source_task_id ASC, id ASC",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(employee_id)
    .bind::<Date, _>(workday)
    .load(conn)
    .map_err(db::map_diesel_err)
}

fn desired_map(reconciliation: &AllocationReconciliation) -> BTreeMap<Uuid, (u32, AllocationStatus)> {
    reconciliation
        .allocations
        .iter()
        .map(|allocation| {
            (
                allocation.task_id,
                (
                    allocation.minutes.min(MAX_WORKDAY_MINUTES),
                    allocation.status,
                ),
            )
        })
        .collect()
}

/// True when the persisted allocation rows already match the reconciled view.
pub fn workday_allocations_synced(
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    reconciliation: &AllocationReconciliation,
) -> Result<bool, (StatusCode, String)> {
    ensure_schema_sync()?;
    let mut conn = connect()?;
    workday_allocations_synced_on(&mut conn, branch_id, employee_id, workday, reconciliation)
}

pub(crate) fn workday_allocations_synced_on(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    reconciliation: &AllocationReconciliation,
) -> Result<bool, (StatusCode, String)> {
    let rows = load_rows(conn, branch_id, employee_id, workday)?;
    let desired = desired_map(reconciliation);
    let mut seen: HashSet<Uuid> = HashSet::new();
    for row in &rows {
        if !seen.insert(row.source_task_id) {
            return Ok(false);
        }
        let minutes = row.minutes.max(0) as u32;
        match desired.get(&row.source_task_id) {
            Some((target_minutes, target_status)) => {
                if minutes != *target_minutes || row.status != target_status.as_str() {
                    return Ok(false);
                }
            }
            None => {
                if minutes != 0 || row.status != "confirmed" {
                    return Ok(false);
                }
            }
        }
    }
    if !desired.keys().all(|task_id| seen.contains(task_id)) {
        return Ok(false);
    }
    source_totals_match(conn, branch_id, &desired, &rows)
}

fn desired_id(branch_id: Uuid, employee_id: Uuid, workday: NaiveDate, task_id: Uuid) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("timeclock-allocation:{branch_id}:{employee_id}:{workday}:{task_id}").as_bytes(),
    )
}

fn apply_row_update(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    row: &ExistingRow,
    minutes: u32,
    status: AllocationStatus,
    revision: u64,
) -> Result<(), (StatusCode, String)> {
    diesel::sql_query(
        "UPDATE timeclock_allocations
         SET minutes = $2, revision = $3, status = $4, updated_at = NOW()
         WHERE id = $1 AND branch_id = $5",
    )
    .bind::<SqlUuid, _>(row.id)
    .bind::<diesel::sql_types::Integer, _>(minutes.min(MAX_WORKDAY_MINUTES) as i32)
    .bind::<BigInt, _>(revision as i64)
    .bind::<Text, _>(status.as_str())
    .bind::<SqlUuid, _>(branch_id)
    .execute(conn)
    .map_err(db::map_diesel_err)?;
    Ok(())
}

fn insert_row(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    task_id: Uuid,
    minutes: u32,
    status: AllocationStatus,
    revision: u64,
) -> Result<(), (StatusCode, String)> {
    let id = desired_id(branch_id, employee_id, workday, task_id);
    diesel::sql_query(
        "INSERT INTO timeclock_allocations
         (id, branch_id, source_task_id, employee_id, workday, minutes, revision, status, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW())
         ON CONFLICT (id) DO UPDATE SET
           minutes = EXCLUDED.minutes,
           revision = EXCLUDED.revision,
           status = EXCLUDED.status,
           updated_at = NOW()",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(task_id)
    .bind::<SqlUuid, _>(employee_id)
    .bind::<Date, _>(workday)
    .bind::<diesel::sql_types::Integer, _>(minutes.min(MAX_WORKDAY_MINUTES) as i32)
    .bind::<BigInt, _>(revision as i64)
    .bind::<Text, _>(status.as_str())
    .execute(conn)
    .map_err(db::map_diesel_err)?;
    Ok(())
}

#[derive(diesel::QueryableByName)]
struct SourceTotalRow {
    #[diesel(sql_type = Double)]
    source_hours: f64,
}

#[derive(diesel::QueryableByName)]
struct TaskHoursRow {
    #[diesel(sql_type = Nullable<Double>)]
    actual_hours: Option<f64>,
}

#[derive(diesel::QueryableByName)]
struct ConfirmedMinutesRow {
    #[diesel(sql_type = BigInt)]
    minutes: i64,
}

fn update_task_total(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    task_id: Uuid,
) -> Result<(), (StatusCode, String)> {
    // Lock the task before summing. Different employees can finish work on
    // the same task concurrently. The caller visits tasks in stable ID order.
    let task: Option<TaskHoursRow> = diesel::sql_query(
        "SELECT actual_hours FROM tasks WHERE id = $1 AND branch_id = $2 FOR UPDATE",
    )
    .bind::<SqlUuid, _>(task_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result(conn)
    .optional()
    .map_err(db::map_diesel_err)?;
    let total: ConfirmedMinutesRow = diesel::sql_query(
        "SELECT COALESCE(SUM(minutes), 0)::bigint AS minutes
         FROM timeclock_allocations
         WHERE branch_id = $1 AND source_task_id = $2 AND status = 'confirmed'",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(task_id)
    .get_result(conn)
    .map_err(db::map_diesel_err)?;
    let source_hours = total.minutes.max(0) as f64 / 60.0;
    let previous: Option<SourceTotalRow> = diesel::sql_query(
        "SELECT source_hours FROM timeclock_task_source_totals
         WHERE branch_id = $1 AND task_id = $2",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(task_id)
    .get_result(conn)
    .optional()
    .map_err(db::map_diesel_err)?;
    let previous_hours = previous.map(|row| row.source_hours.max(0.0)).unwrap_or(0.0);
    if source_hours <= 0.0 && previous_hours <= 0.0 {
        return Ok(());
    }
    if let Some(task) = task {
        let existing = task.actual_hours.unwrap_or(0.0).max(0.0);
        let manual_base = (existing - previous_hours).max(0.0);
        let next_hours = manual_base + source_hours;
        if (next_hours - existing).abs() > 0.0005
            || (task.actual_hours.is_none() && source_hours > 0.0)
        {
            diesel::sql_query(
                "UPDATE tasks SET actual_hours = $1 WHERE id = $2 AND branch_id = $3",
            )
            .bind::<Double, _>(next_hours)
            .bind::<SqlUuid, _>(task_id)
            .bind::<SqlUuid, _>(branch_id)
            .execute(conn)
            .map_err(db::map_diesel_err)?;
        }
    }
    diesel::sql_query(
        "INSERT INTO timeclock_task_source_totals
         (branch_id, task_id, source_hours, updated_at)
         VALUES ($1, $2, $3, NOW())
         ON CONFLICT (branch_id, task_id) DO UPDATE SET
           source_hours = EXCLUDED.source_hours,
           updated_at = NOW()",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(task_id)
    .bind::<Double, _>(source_hours)
    .execute(conn)
    .map_err(db::map_diesel_err)?;
    Ok(())
}

fn update_task_totals(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    task_ids: &BTreeSet<Uuid>,
) -> Result<(), (StatusCode, String)> {
    for task_id in task_ids {
        update_task_total(conn, branch_id, *task_id)?;
    }
    Ok(())
}

struct SyncError((StatusCode, String));

impl From<diesel::result::Error> for SyncError {
    fn from(error: diesel::result::Error) -> Self {
        Self(db::map_diesel_err(error))
    }
}

/// Mirrors one reconciled workday into `timeclock_allocations` and updates the
/// task totals. Returns the highest stored revision for the employee workday.
pub fn sync_reconciled_allocations(
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    reconciliation: &AllocationReconciliation,
) -> Result<u64, (StatusCode, String)> {
    ensure_schema_sync()?;
    let mut conn = connect()?;
    sync_on_connection(&mut conn, branch_id, employee_id, workday, reconciliation)
}

pub(crate) fn sync_on_connection(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    reconciliation: &AllocationReconciliation,
) -> Result<u64, (StatusCode, String)> {
    // Source punches and switch events are already durable. If a downstream
    // write fails, roll back the entire projection so a retry cannot count
    // a partial contribution twice or overwrite manual hours.
    conn.transaction::<_, SyncError, _>(|conn| {
        lock_worker_on(conn, branch_id, employee_id).map_err(SyncError)?;
        project_workday(conn, branch_id, employee_id, workday, reconciliation).map_err(SyncError)
    })
    .map_err(|error| error.0)
}

pub(crate) fn lock_worker_on(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
) -> Result<(), (StatusCode, String)> {
    diesel::sql_query(
        "SELECT pg_advisory_xact_lock(hashtextextended($1::text || ':' || $2::text, 4531))",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(employee_id)
    .execute(conn)
    .map_err(db::map_diesel_err)?;
    Ok(())
}

fn project_workday(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    reconciliation: &AllocationReconciliation,
) -> Result<u64, (StatusCode, String)> {
    let existing = load_rows(conn, branch_id, employee_id, workday)?;
    let desired = desired_map(reconciliation);
    let max_existing = existing
        .iter()
        .map(|row| row.revision.max(0) as u64)
        .max()
        .unwrap_or(0)
        .max(1);
    let mut seen: HashSet<Uuid> = HashSet::new();
    let mut affected: BTreeSet<Uuid> = BTreeSet::new();
    for row in &existing {
        affected.insert(row.source_task_id);
    }
    let mut highest_revision = 1u64;

    for row in &existing {
        let revision = row.revision.max(0) as u64;
        if !seen.insert(row.source_task_id) {
            if row.minutes != 0 || row.status != "confirmed" {
                let next_revision = revision.saturating_add(1).max(1);
                apply_row_update(
                    conn,
                    branch_id,
                    row,
                    0,
                    AllocationStatus::Confirmed,
                    next_revision,
                )?;
                highest_revision = highest_revision.max(next_revision);
            } else {
                highest_revision = highest_revision.max(revision.max(1));
            }
            continue;
        }
        let minutes = row.minutes.max(0) as u32;
        match desired.get(&row.source_task_id) {
            Some((target_minutes, target_status)) => {
                if minutes != *target_minutes || row.status != target_status.as_str() {
                    let next_revision = revision.saturating_add(1).max(1);
                    apply_row_update(
                        conn,
                        branch_id,
                        row,
                        *target_minutes,
                        *target_status,
                        next_revision,
                    )?;
                    highest_revision = highest_revision.max(next_revision);
                    affected.insert(row.source_task_id);
                } else {
                    highest_revision = highest_revision.max(revision.max(1));
                }
            }
            None => {
                if minutes != 0 || row.status != "confirmed" {
                    let next_revision = revision.saturating_add(1).max(1);
                    apply_row_update(
                        conn,
                        branch_id,
                        row,
                        0,
                        AllocationStatus::Confirmed,
                        next_revision,
                    )?;
                    highest_revision = highest_revision.max(next_revision);
                    affected.insert(row.source_task_id);
                } else {
                    highest_revision = highest_revision.max(revision.max(1));
                }
            }
        }
    }

    for (task_id, (minutes, status)) in &desired {
        affected.insert(*task_id);
        if seen.contains(task_id) {
            continue;
        }
        let revision = max_existing.saturating_add(1).max(2);
        insert_row(
            conn,
            branch_id,
            employee_id,
            workday,
            *task_id,
            *minutes,
            *status,
            revision,
        )?;
        highest_revision = highest_revision.max(revision);
    }

    update_task_totals(conn, branch_id, &affected)?;
    Ok(highest_revision.max(1))
}

fn source_totals_match(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    desired: &BTreeMap<Uuid, (u32, AllocationStatus)>,
    existing: &[ExistingRow],
) -> Result<bool, (StatusCode, String)> {
    let mut expected: BTreeMap<Uuid, f64> = desired
        .iter()
        .map(|(task_id, (minutes, _))| (*task_id, f64::from(*minutes) / 60.0))
        .collect();
    for row in existing {
        expected.entry(row.source_task_id).or_insert(0.0);
    }
    for (task_id, expected_hours) in expected {
        let stored: Option<SourceTotalRow> = diesel::sql_query(
            "SELECT source_hours FROM timeclock_task_source_totals
             WHERE branch_id = $1 AND task_id = $2",
        )
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlUuid, _>(task_id)
        .get_result(conn)
        .optional()
        .map_err(db::map_diesel_err)?;
        let matches = match stored {
            Some(row) => (row.source_hours.max(0.0) - expected_hours).abs() <= 0.0005,
            None => expected_hours <= 0.0005,
        };
        if !matches {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Highest stored allocation revision for one employee workday.
pub fn workday_revision(
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
) -> Result<u64, (StatusCode, String)> {
    ensure_schema_sync()?;
    let mut conn = connect()?;
    workday_revision_on(&mut conn, branch_id, employee_id, workday)
}

pub(crate) fn workday_revision_on(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
) -> Result<u64, (StatusCode, String)> {
    let rows = load_rows(conn, branch_id, employee_id, workday)?;
    let max = rows
        .iter()
        .map(|row| row.revision.max(0) as u64)
        .max()
        .unwrap_or(0);
    Ok(max.max(1))
}

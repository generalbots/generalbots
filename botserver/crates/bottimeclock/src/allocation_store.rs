//! Persistence for confirmed Timeclock allocations (#4532/#4533).

use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use diesel::{OptionalExtension, RunQueryDsl};
use uuid::Uuid;

use crate::allocation::{
    validate_upsert, AllocationStatus, AllocationUpsertRequest, TimeclockAllocation,
};
use crate::{db, storage::ensure_schema_sync};

#[derive(diesel::QueryableByName)]
struct AllocationRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    branch_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    source_task_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    employee_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Date)]
    workday: NaiveDate,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    minutes: i32,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    revision: i64,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    updated_at: DateTime<Utc>,
}

impl AllocationRow {
    fn into_allocation(self) -> Result<TimeclockAllocation, (StatusCode, String)> {
        let status = AllocationStatus::from_db(&self.status).ok_or_else(|| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Stored allocation has an unsupported status".to_string(),
            )
        })?;
        Ok(TimeclockAllocation {
            id: self.id,
            branch_id: self.branch_id,
            source_task_id: self.source_task_id,
            employee_id: self.employee_id,
            workday: self.workday,
            minutes: self.minutes.max(0) as u32,
            revision: self.revision.max(0) as u64,
            status,
            updated_at: self.updated_at,
        })
    }
}

const SELECT_COLUMNS: &str =
    "id, branch_id, source_task_id, employee_id, workday, minutes, revision, status, updated_at";

/// Lists branch-scoped allocations, optionally narrowed to one workday.
pub(crate) fn employee_allocations(
    branch: Uuid,
    employee: Uuid,
    workday: Option<NaiveDate>,
) -> Result<Vec<TimeclockAllocation>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let mut conn = db::pool()?.get()
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Workspace unavailable".to_string()))?;
    let rows = diesel::sql_query(format!(
        "SELECT {SELECT_COLUMNS} FROM timeclock_allocations
         WHERE branch_id = $1 AND employee_id = $2 AND ($3::date IS NULL OR workday = $3)
         ORDER BY workday ASC, id ASC"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(employee)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(workday)
    .load::<AllocationRow>(&mut conn)
    .map_err(db::map_diesel_err)?;
    rows.into_iter().map(AllocationRow::into_allocation).collect()
}

// A Tasks record may be unassigned, but never borrow work from another
// project. Use the same predicate for confirmation, preview and apply.
const PROJECT_SOURCE: &str =
    "SELECT id FROM tasks WHERE branch_id = $1 AND (project_id IS NULL OR project_id = $2)";

pub fn project_source_exists(
    branch: Uuid,
    project: Uuid,
    source: Uuid,
) -> Result<bool, (StatusCode, String)> {
    #[derive(diesel::QueryableByName)]
    struct Source {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        present: bool,
    }

    let mut conn = db::pool()?.get()
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Workspace unavailable".to_string()))?;
    diesel::sql_query(format!("SELECT EXISTS({PROJECT_SOURCE} AND id = $3) AS present"))
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(project)
        .bind::<diesel::sql_types::Uuid, _>(source)
        .get_result::<Source>(&mut conn)
        .map(|row| row.present)
        .map_err(db::map_diesel_err)
}

pub fn project_allocations(
    branch: Uuid,
    project: Uuid,
    workday: Option<NaiveDate>,
) -> Result<Vec<TimeclockAllocation>, (StatusCode, String)> {
    if branch.is_nil() || project.is_nil() {
        return Err((StatusCode::FORBIDDEN, "Project scope required".to_string()));
    }
    ensure_schema_sync()?;
    let mut conn = db::pool()?.get()
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "Workspace unavailable".to_string()))?;
    let rows = diesel::sql_query(format!(
        "SELECT {SELECT_COLUMNS} FROM timeclock_allocations
         WHERE branch_id = $1 AND source_task_id IN ({PROJECT_SOURCE})
           AND ($3::date IS NULL OR workday = $3)
         ORDER BY workday ASC, id ASC"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(project)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(workday)
    .load::<AllocationRow>(&mut conn)
    .map_err(db::map_diesel_err)?;
    rows.into_iter().map(AllocationRow::into_allocation).collect()
}

/// Creates or revises one allocation. Same revision + same values is an
/// idempotent read; a stale revision is refused with 409 so a correction must
/// carry a newer revision.
pub fn upsert_allocation(
    branch: Uuid,
    request: &AllocationUpsertRequest,
) -> Result<TimeclockAllocation, (StatusCode, String)> {
    if branch.is_nil() {
        return Err((
            StatusCode::FORBIDDEN,
            "A validated workspace branch is required.".to_string(),
        ));
    }
    ensure_schema_sync()?;
    let (revision, status) =
        validate_upsert(request).map_err(|message| (StatusCode::BAD_REQUEST, message))?;
    let id = request.id.unwrap_or_else(Uuid::new_v4);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {error}")))?;

    let existing: Option<AllocationRow> = diesel::sql_query(format!(
        "SELECT {SELECT_COLUMNS} FROM timeclock_allocations WHERE id = $1"
    ))
    .bind::<diesel::sql_types::Uuid, _>(id)
    .get_result(&mut conn)
    .optional()
    .map_err(db::map_diesel_err)?;

    if let Some(row) = existing {
        if row.branch_id != branch {
            return Err((StatusCode::FORBIDDEN, "Allocation is out of scope".to_string()));
        }
        let current = row.into_allocation()?;
        if current.revision > revision
            || (current.revision == revision
                && (current.minutes != request.minutes
                    || current.status != status
                    || current.source_task_id != request.source_task_id
                    || current.employee_id != request.employee_id
                    || current.workday != request.workday))
        {
            return Err((
                StatusCode::CONFLICT,
                "Allocation revision is stale or conflicts with the existing revision".to_string(),
            ));
        }
        if current.revision == revision {
            return Ok(current);
        }
        let updated: AllocationRow = diesel::sql_query(
            "UPDATE timeclock_allocations
             SET source_task_id = $2, employee_id = $3, workday = $4, minutes = $5,
                 revision = $6, status = $7, updated_at = NOW()
             WHERE id = $1 AND branch_id = $8
             RETURNING id, branch_id, source_task_id, employee_id, workday, minutes,
                       revision, status, updated_at",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(request.source_task_id)
        .bind::<diesel::sql_types::Uuid, _>(request.employee_id)
        .bind::<diesel::sql_types::Date, _>(request.workday)
        .bind::<diesel::sql_types::Integer, _>(request.minutes as i32)
        .bind::<diesel::sql_types::BigInt, _>(revision as i64)
        .bind::<diesel::sql_types::Text, _>(status.as_str())
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result(&mut conn)
        .map_err(db::map_diesel_err)?;
        return updated.into_allocation();
    }

    let now = Utc::now();
    diesel::sql_query(
        "INSERT INTO timeclock_allocations
         (id, branch_id, source_task_id, employee_id, workday, minutes, revision, status, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(request.source_task_id)
    .bind::<diesel::sql_types::Uuid, _>(request.employee_id)
    .bind::<diesel::sql_types::Date, _>(request.workday)
    .bind::<diesel::sql_types::Integer, _>(request.minutes as i32)
    .bind::<diesel::sql_types::BigInt, _>(revision as i64)
    .bind::<diesel::sql_types::Text, _>(status.as_str())
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;

    Ok(TimeclockAllocation {
        id,
        branch_id: branch,
        source_task_id: request.source_task_id,
        employee_id: request.employee_id,
        workday: request.workday,
        minutes: request.minutes,
        revision,
        status,
        updated_at: now,
    })
}

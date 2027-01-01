//! Persistence side of the workday timeline (#3534).
//!
//! The fragment and the live clock action both need the same answers: which
//! punches happened on a day, what the reconciled totals are, which punch is
//! valid next, and how `timeclock_records` follows the event log.

use axum::http::StatusCode;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use diesel::RunQueryDsl;
use uuid::Uuid;

use botclock::punch::PunchKind;
use botclock::workday::{WorkdayPunch, WorkdayTimeline};

use crate::db;
use crate::workday_reconcile::{reconcile_workday, SourcePunch, WorkdayReconciliation};

/// One row of `timeclock_events` with the punch kind already parsed.
#[derive(Debug, Clone)]
pub struct StoredEvent {
    /// Event id.
    pub id: Uuid,
    /// Employee id.
    pub employee_id: Uuid,
    /// Parsed punch kind.
    pub kind: PunchKind,
    /// Recorded timestamp (UTC).
    pub at: DateTime<Utc>,
    /// Optional note.
    pub notes: Option<String>,
}

fn day_bounds(date: NaiveDate) -> Result<(DateTime<Utc>, DateTime<Utc>), (StatusCode, String)> {
    // Fetch a wide window so the `Out` of an overnight run (or a late `In` on
    // the previous day) is visible; `select_workday` below then keeps only the
    // runs that start on `date`, so one shift is never split at UTC midnight.
    let start = (date - Duration::days(1))
        .and_hms_opt(0, 0, 0)
        .map(|naive| naive.and_utc())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, format!("Invalid date '{date}'")))?;
    let end = (date + Duration::days(2))
        .and_hms_opt(0, 0, 0)
        .map(|naive| naive.and_utc())
        .ok_or_else(|| (StatusCode::BAD_REQUEST, format!("Invalid date '{date}'")))?;
    Ok((start, end))
}

fn events_between(
    branch: Uuid,
    employee_id: Uuid,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<StoredEvent>, (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    events_between_on(&mut conn, branch, employee_id, start, end)
}

fn events_between_on(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    employee_id: Uuid,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<Vec<StoredEvent>, (StatusCode, String)> {

    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        employee_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        kind: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        ts: DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        notes: Option<String>,
    }

    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, employee_id, kind, ts, notes FROM timeclock_events
         WHERE branch_id = $1 AND employee_id = $2 AND ts >= $3 AND ts < $4
         ORDER BY ts ASC, id ASC",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(employee_id)
    .bind::<diesel::sql_types::Timestamptz, _>(start)
    .bind::<diesel::sql_types::Timestamptz, _>(end)
    .load(conn)
    .map_err(db::map_diesel_err)?;

    Ok(rows
        .into_iter()
        .filter_map(|row| {
            PunchKind::from_kind_str(&row.kind).map(|kind| StoredEvent {
                id: row.id,
                employee_id: row.employee_id,
                kind,
                at: row.ts,
                notes: row.notes,
            })
        })
        .collect())
}

/// Keeps only the runs that clock in on `date`, so an overnight interval is
/// reconciled as one shift on its starting day (#3534).
fn select_workday(events: Vec<StoredEvent>, date: NaiveDate) -> Vec<StoredEvent> {
    botclock::workday::group_ordered_runs(events, |event| event.kind)
        .into_iter()
        .filter(|run| {
            run.first()
                .map(|event| event.at.date_naive() == date)
                .unwrap_or(false)
        })
        .flatten()
        .collect()
}

/// Loads the punches of one employee on one calendar day, oldest first.
pub fn events_for_day(
    branch: Uuid,
    employee_id: Uuid,
    date: NaiveDate,
) -> Result<Vec<StoredEvent>, (StatusCode, String)> {
    let (start, end) = day_bounds(date)?;
    let events = events_between(branch, employee_id, start, end)?;
    Ok(select_workday(events, date))
}

/// Loads the punches of one employee on one calendar day using an existing connection.
pub fn events_for_day_on(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    employee_id: Uuid,
    date: NaiveDate,
) -> Result<Vec<StoredEvent>, (StatusCode, String)> {
    let (start, end) = day_bounds(date)?;
    let events = events_between_on(conn, branch, employee_id, start, end)?;
    Ok(select_workday(events, date))
}

/// Resolves the workday `now` belongs to, so an overnight shift keeps its
/// starting day after midnight instead of being split (#3534).
pub fn workday_date_for(
    branch: Uuid,
    employee_id: Uuid,
    now: DateTime<Utc>,
) -> Result<NaiveDate, (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    workday_date_for_on(&mut conn, branch, employee_id, now)
}

/// Resolves the workday `now` belongs to using an existing connection.
pub fn workday_date_for_on(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    employee_id: Uuid,
    now: DateTime<Utc>,
) -> Result<NaiveDate, (StatusCode, String)> {
    let events = events_between_on(
        conn,
        branch,
        employee_id,
        now - Duration::days(2),
        now + Duration::days(1),
    )?;
    let punches: Vec<WorkdayPunch> = events
        .iter()
        .map(|event| WorkdayPunch::new(event.kind, event.at))
        .collect();
    Ok(botclock::workday::workday_date(&punches, now))
}

/// Reconciles the day's punches into a timeline up to `now`.
pub fn timeline_for_day(
    branch: Uuid,
    employee_id: Uuid,
    date: NaiveDate,
) -> Result<WorkdayTimeline, (StatusCode, String)> {
    let events = events_for_day(branch, employee_id, date)?;
    let punches: Vec<WorkdayPunch> = events
        .iter()
        .map(|event| WorkdayPunch::new(event.kind, event.at))
        .collect();
    Ok(WorkdayTimeline::reconcile_at(&punches, Utc::now()))
}

/// Reconciles the stored day's punches into half-open intervals with stable
/// source event ids (#4531), carrying the same workday rules as the timeline.
pub fn workday_intervals_for_day(
    branch: Uuid,
    employee_id: Uuid,
    date: NaiveDate,
    now: DateTime<Utc>,
) -> Result<WorkdayReconciliation, (StatusCode, String)> {
    let events = events_for_day(branch, employee_id, date)?;
    let punches: Vec<SourcePunch> = events
        .iter()
        .map(|event| {
            SourcePunch::new(
                branch,
                employee_id,
                event.id,
                event.kind,
                event.at,
            )
        })
        .collect();
    Ok(reconcile_workday(
        branch,
        employee_id,
        date,
        &punches,
        now,
    ))
}

/// The last punch of an employee, across days, used to reject an invalid
/// sequence before it reaches the event log.
pub fn last_punch_kind(
    branch: Uuid,
    employee_id: Uuid,
) -> Result<Option<PunchKind>, (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;

    last_punch_kind_on(&mut conn, branch, employee_id)
}

fn last_punch_kind_on(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    employee_id: Uuid,
) -> Result<Option<PunchKind>, (StatusCode, String)> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Text)]
        kind: String,
    }

    let rows: Vec<Row> = diesel::sql_query(
        "SELECT kind FROM timeclock_events
         WHERE branch_id = $1 AND employee_id = $2
         ORDER BY ts DESC, id DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(employee_id)
    .load(conn)
    .map_err(db::map_diesel_err)?;

    Ok(rows
        .first()
        .and_then(|row| PunchKind::from_kind_str(&row.kind)))
}

/// Rejects a punch that cannot follow the employee's last punch.
pub fn ensure_next_punch(
    branch: Uuid,
    employee_id: Uuid,
    kind: PunchKind,
) -> Result<(), (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool.get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    ensure_next_punch_on(&mut conn, branch, employee_id, kind)
}

pub(crate) fn ensure_next_punch_on(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    employee_id: Uuid,
    kind: PunchKind,
) -> Result<(), (StatusCode, String)> {
    let last = last_punch_kind_on(conn, branch, employee_id)?;
    if WorkdayTimeline::is_valid_next(last, kind) {
        return Ok(());
    }
    let next = WorkdayTimeline::valid_next_kinds(last).0.as_str();
    Err((
        StatusCode::CONFLICT,
        format!(
            "Invalid punch '{}' for employee {employee_id}; next valid punch is '{next}'",
            kind.as_str()
        ),
    ))
}

/// Rewrites the day's `timeclock_records` row from its event log, so the
/// Records tab and the dashboard cannot disagree.
pub fn reconcile_record(
    branch: Uuid,
    employee_id: Uuid,
    date: NaiveDate,
) -> Result<(), (StatusCode, String)> {
    let events = events_for_day(branch, employee_id, date)?;
    if events.is_empty() {
        return Ok(());
    }

    let punches: Vec<WorkdayPunch> = events
        .iter()
        .map(|event| WorkdayPunch::new(event.kind, event.at))
        .collect();
    let timeline = WorkdayTimeline::reconcile_at(&punches, Utc::now());

    let clock_in = events
        .iter()
        .find(|event| event.kind == PunchKind::In)
        .map(|event| event.at)
        .or_else(|| events.first().map(|event| event.at));
    let Some(clock_in) = clock_in else {
        return Ok(());
    };
    // A day may contain more than one run. The record is complete only when
    // the last punch of the day is an exit; a later clock-in reopens it.
    let last_kind = events.last().map(|event| event.kind);
    let status = match last_kind {
        Some(PunchKind::Out) => "complete",
        Some(_) => "open",
        None => return Ok(()),
    };
    let clock_out = if status == "complete" {
        events.last().map(|event| event.at)
    } else {
        None
    };
    let hours = rust_decimal::Decimal::from(timeline.worked_min.max(0))
        / rust_decimal::Decimal::from(60);
    let hours = hours.round_dp(2);

    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;

    let updated = diesel::sql_query(
        "UPDATE timeclock_records
         SET clock_in = $1, clock_out = $2, hours_worked = $3, status = $4
         WHERE employee_id = $5 AND date = $6 AND branch_id = $7",
    )
    .bind::<diesel::sql_types::Timestamptz, _>(clock_in)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(clock_out)
    .bind::<diesel::sql_types::Numeric, _>(hours)
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Uuid, _>(employee_id)
    .bind::<diesel::sql_types::Date, _>(date)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;

    if updated == 0 {
        diesel::sql_query(
            "INSERT INTO timeclock_records
             (id, employee_id, date, clock_in, clock_out, hours_worked, status, branch_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
        .bind::<diesel::sql_types::Uuid, _>(employee_id)
        .bind::<diesel::sql_types::Date, _>(date)
        .bind::<diesel::sql_types::Timestamptz, _>(clock_in)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(clock_out)
        .bind::<diesel::sql_types::Numeric, _>(hours)
        .bind::<diesel::sql_types::Text, _>(status)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(&mut conn)
        .map_err(db::map_diesel_err)?;
    }

    Ok(())
}

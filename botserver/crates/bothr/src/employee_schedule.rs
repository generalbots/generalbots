//! Employee shift and break lookup for Timeclock reconciliation (#4531).
//!
//! Reads the tenant's `hr_schedules` rows through the employee branch scope
//! and builds deterministic shift/break windows, including overnight shifts
//! that cross midnight. Scheduled breaks are advisory; allocation bounds always
//! come from accepted punches.

use axum::http::StatusCode;
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Timelike, Utc};
use diesel::sql_types::{Bool, Date, Integer, Nullable, Text, Uuid as SqlUuid};
use diesel::RunQueryDsl;
use uuid::Uuid;

use crate::db;
use crate::storage::ensure_schema_on;

type Error = (StatusCode, String);

/// Explicit scheduled break anchor (minute precision).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShiftBreakSpec {
    pub start: NaiveTime,
    pub duration_minutes: u32,
}

/// Concrete scheduled break window in UTC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledBreakWindow {
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
    pub unpaid_minutes: u32,
}

impl ScheduledBreakWindow {
    pub fn exact_seconds(&self) -> i64 {
        (self.end - self.start).num_seconds().max(0)
    }
}

/// One recurring schedule template row for an employee.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShiftSchedule {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub weekday: i32,
    pub start_time: NaiveTime,
    pub end_time: NaiveTime,
    pub break_minutes: i32,
    pub effective_from: NaiveDate,
    pub effective_until: Option<NaiveDate>,
}

/// Scheduled shift and its break windows for one workday.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmployeeShift {
    pub schedule_id: Uuid,
    pub employee_id: Uuid,
    pub workday: NaiveDate,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub break_minutes: u32,
    pub breaks: Vec<ScheduledBreakWindow>,
    pub effective_from: NaiveDate,
    pub effective_until: Option<NaiveDate>,
    pub scheduled_work_minutes: u32,
}

impl EmployeeShift {
    pub fn crosses_midnight(&self) -> bool {
        self.starts_at.date_naive() != self.ends_at.date_naive()
    }
}

/// Matches the stored weekday. Monday=1..Sunday=7 is canonical; Sunday=0 is
/// accepted for rows written with PostgreSQL `EXTRACT(DOW)`.
pub fn weekday_matches(stored: i32, workday: NaiveDate) -> bool {
    let canonical = workday.weekday().num_days_from_monday() as i32 + 1;
    stored == canonical || (stored == 0 && canonical == 7)
}

/// Builds break windows inside `[start, end)`. Explicit anchors are used when
/// supplied; otherwise the total unpaid `break_minutes` is placed at the
/// midpoint of the shift, clamped to the shift end.
pub fn break_windows(
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    break_minutes: u32,
    explicit: &[ShiftBreakSpec],
) -> Vec<ScheduledBreakWindow> {
    if end <= start {
        return Vec::new();
    }
    let mut windows: Vec<ScheduledBreakWindow> = Vec::new();
    for spec in explicit {
        if spec.duration_minutes == 0 {
            continue;
        }
        let day = start.date_naive();
        let mut candidate = day
            .and_hms_opt(
                spec.start.hour(),
                spec.start.minute(),
                spec.start.second(),
            )
            .map(|naive| naive.and_utc());
        if let Some(value) = candidate {
            if value < start {
                candidate = (day + Duration::days(1))
                    .and_hms_opt(
                        spec.start.hour(),
                        spec.start.minute(),
                        spec.start.second(),
                    )
                    .map(|naive| naive.and_utc());
            }
        }
        if let Some(break_start) = candidate {
            let break_end = break_start + Duration::minutes(i64::from(spec.duration_minutes));
            let clipped_end = if break_end > end { end } else { break_end };
            if break_start >= start && clipped_end > break_start {
                let minutes = ((clipped_end - break_start).num_minutes().max(0)) as u32;
                windows.push(ScheduledBreakWindow {
                    start: break_start,
                    end: clipped_end,
                    unpaid_minutes: minutes,
                });
            }
        }
    }
    if windows.is_empty() && break_minutes > 0 {
        let gross_minutes = ((end - start).num_minutes().max(0)) as u32;
        let minutes = break_minutes.min(gross_minutes);
        if minutes > 0 {
            let midpoint = start + Duration::minutes(i64::from(gross_minutes / 2));
            let break_end = midpoint + Duration::minutes(i64::from(minutes));
            let clipped_end = if break_end > end { end } else { break_end };
            if clipped_end > midpoint {
                let effective = ((clipped_end - midpoint).num_minutes().max(0)) as u32;
                windows.push(ScheduledBreakWindow {
                    start: midpoint,
                    end: clipped_end,
                    unpaid_minutes: effective,
                });
            }
        }
    }
    windows.sort_by_key(|window| window.start);
    windows
}

/// Pure builder for one schedule row on `workday`.
pub fn build_employee_shift(schedule: &ShiftSchedule, workday: NaiveDate) -> Option<EmployeeShift> {
    if schedule.id.is_nil() || schedule.employee_id.is_nil() {
        return None;
    }
    if !weekday_matches(schedule.weekday, workday) {
        return None;
    }
    if workday < schedule.effective_from {
        return None;
    }
    if schedule
        .effective_until
        .is_some_and(|until| workday > until)
    {
        return None;
    }
    if schedule.start_time == schedule.end_time {
        return None;
    }
    let starts_at = workday
        .and_hms_opt(
            schedule.start_time.hour(),
            schedule.start_time.minute(),
            schedule.start_time.second(),
        )
        .map(|naive| naive.and_utc())?;
    let end_day = if schedule.end_time < schedule.start_time {
        workday + Duration::days(1)
    } else {
        workday
    };
    let ends_at = end_day
        .and_hms_opt(
            schedule.end_time.hour(),
            schedule.end_time.minute(),
            schedule.end_time.second(),
        )
        .map(|naive| naive.and_utc())?;
    if ends_at <= starts_at {
        return None;
    }
    let gross_minutes = ((ends_at - starts_at).num_minutes().max(0)) as u32;
    let break_minutes = schedule.break_minutes.max(0) as u32;
    let breaks = break_windows(starts_at, ends_at, break_minutes, &[]);
    let scheduled_break: u32 = breaks.iter().map(|window| window.unpaid_minutes).sum();
    let scheduled_work_minutes = gross_minutes.saturating_sub(scheduled_break);
    Some(EmployeeShift {
        schedule_id: schedule.id,
        employee_id: schedule.employee_id,
        workday,
        starts_at,
        ends_at,
        break_minutes: scheduled_break,
        breaks,
        effective_from: schedule.effective_from,
        effective_until: schedule.effective_until,
        scheduled_work_minutes,
    })
}

fn parse_time(raw: &str) -> Option<NaiveTime> {
    let trimmed = raw.trim();
    NaiveTime::parse_from_str(trimmed, "%H:%M:%S")
        .or_else(|_| NaiveTime::parse_from_str(trimmed, "%H:%M"))
        .or_else(|_| NaiveTime::parse_from_str(trimmed, "%H:%M:%S%.f"))
        .ok()
}

#[derive(diesel::QueryableByName)]
struct ExistsRow {
    #[diesel(sql_type = Bool)]
    found: bool,
}

#[derive(diesel::QueryableByName)]
struct ScheduleRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    person_id: Uuid,
    #[diesel(sql_type = Integer)]
    weekday: i32,
    #[diesel(sql_type = Text)]
    start_time: String,
    #[diesel(sql_type = Text)]
    end_time: String,
    #[diesel(sql_type = Integer)]
    break_minutes: i32,
    #[diesel(sql_type = Date)]
    effective_from: NaiveDate,
    #[diesel(sql_type = Nullable<Date>)]
    effective_until: Option<NaiveDate>,
}

fn employee_in_branch(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
) -> Result<bool, Error> {
    let row: ExistsRow = diesel::sql_query(
        "SELECT EXISTS(
             SELECT 1 FROM hr_employees WHERE id = $1 AND branch_id = $2
         ) AS found",
    )
    .bind::<SqlUuid, _>(employee_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result(conn)
    .map_err(db::map_diesel_err)?;
    Ok(row.found)
}

/// Looks up the effective shift and scheduled breaks for one employee/workday
/// inside the authenticated branch. Employees outside the branch return `None`
/// without reading another tenant's schedule.
pub fn employee_shift_for_day(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    bot_id: Option<Uuid>,
) -> Result<Option<EmployeeShift>, Error> {
    if branch_id.is_nil() || employee_id.is_nil() {
        return Ok(None);
    }
    ensure_schema_on(conn)?;
    if !employee_in_branch(conn, branch_id, employee_id)? {
        return Ok(None);
    }
    let rows: Vec<ScheduleRow> = match bot_id.filter(|id| !id.is_nil()) {
        Some(bot) => diesel::sql_query(
            "SELECT id, person_id, weekday, start_time::text AS start_time,
                    end_time::text AS end_time, break_minutes, effective_from, effective_until
             FROM hr_schedules
             WHERE person_id = $1 AND bot_id = $3
               AND effective_from <= $2
               AND (effective_until IS NULL OR effective_until >= $2)
             ORDER BY effective_from DESC, id ASC
             LIMIT 32",
        )
        .bind::<SqlUuid, _>(employee_id)
        .bind::<Date, _>(workday)
        .bind::<SqlUuid, _>(bot)
        .load(conn)
        .map_err(db::map_diesel_err)?,
        None => diesel::sql_query(
            "SELECT id, person_id, weekday, start_time::text AS start_time,
                    end_time::text AS end_time, break_minutes, effective_from, effective_until
             FROM hr_schedules
             WHERE person_id = $1
               AND effective_from <= $2
               AND (effective_until IS NULL OR effective_until >= $2)
             ORDER BY effective_from DESC, id ASC
             LIMIT 32",
        )
        .bind::<SqlUuid, _>(employee_id)
        .bind::<Date, _>(workday)
        .load(conn)
        .map_err(db::map_diesel_err)?,
    };
    for row in rows {
        if !weekday_matches(row.weekday, workday) {
            continue;
        }
        let Some(start_time) = parse_time(&row.start_time) else {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "Employee schedule is invalid.".to_string(),
            ));
        };
        let Some(end_time) = parse_time(&row.end_time) else {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "Employee schedule is invalid.".to_string(),
            ));
        };
        let schedule = ShiftSchedule {
            id: row.id,
            employee_id: row.person_id,
            weekday: row.weekday,
            start_time,
            end_time,
            break_minutes: row.break_minutes,
            effective_from: row.effective_from,
            effective_until: row.effective_until,
        };
        if let Some(shift) = build_employee_shift(&schedule, workday) {
            return Ok(Some(shift));
        }
    }
    Ok(None)
}

/// Convenience lookup returning only scheduled break windows.
pub fn employee_breaks_for_day(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    employee_id: Uuid,
    workday: NaiveDate,
    bot_id: Option<Uuid>,
) -> Result<Vec<ScheduledBreakWindow>, Error> {
    Ok(employee_shift_for_day(conn, branch_id, employee_id, workday, bot_id)?
        .map(|shift| shift.breaks)
        .unwrap_or_default())
}


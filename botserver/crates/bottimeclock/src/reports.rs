//! Monthly report generation for the Time Clock app (#4782).

use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use chrono::{Datelike, NaiveDate, Utc};
use diesel::sql_types::{BigInt, Date, Numeric, Text, Timestamptz, Uuid as SqlUuid};
use diesel::{PgConnection, RunQueryDsl};
use rust_decimal::Decimal;
use serde::Deserialize;
use uuid::Uuid;

use crate::db;
use crate::handlers::Report;
use crate::storage::ensure_schema_sync;

fn resolve_branch(headers: &HeaderMap) -> Uuid {
    botcore::shared::tenant::branch_from_claims(headers).unwrap_or_else(Uuid::nil)
}

#[derive(Debug, Default, Deserialize)]
pub struct GenerateReportRequest {
    pub period: Option<String>,
}

/// Converts `YYYY-MM` into the half-open `[start, next_month)` date range.
pub fn period_bounds(period: &str) -> Option<(NaiveDate, NaiveDate)> {
    let period = period.trim();
    if period.len() != 7 {
        return None;
    }
    let start = NaiveDate::parse_from_str(&format!("{period}-01"), "%Y-%m-%d").ok()?;
    let (year, month) = if start.month() == 12 {
        (start.year().checked_add(1)?, 1)
    } else {
        (start.year(), start.month() + 1)
    };
    let end = NaiveDate::from_ymd_opt(year, month, 1)?;
    Some((start, end))
}

fn resolve_period(
    raw: Option<String>,
) -> Result<(String, NaiveDate, NaiveDate), (StatusCode, String)> {
    let period = raw
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| Utc::now().format("%Y-%m").to_string());
    let (start, end) = period_bounds(&period).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("Invalid period '{period}': expected YYYY-MM"),
        )
    })?;
    Ok((period, start, end))
}

#[derive(diesel::QueryableByName)]
struct TotalRow {
    #[diesel(sql_type = Numeric)]
    total: Decimal,
    #[diesel(sql_type = BigInt)]
    employees: i64,
}

#[derive(diesel::QueryableByName)]
struct OvertimeRow {
    #[diesel(sql_type = Numeric)]
    overtime: Decimal,
}

#[derive(diesel::QueryableByName)]
struct ReportRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    period: String,
    #[diesel(sql_type = Numeric)]
    total_hours: Decimal,
    #[diesel(sql_type = Numeric)]
    overtime_hours: Decimal,
    #[diesel(sql_type = BigInt)]
    employees: i64,
    #[diesel(sql_type = Timestamptz)]
    created_at: chrono::DateTime<Utc>,
}

fn aggregate(
    conn: &mut PgConnection,
    branch: Uuid,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<(Decimal, Decimal, i64), (StatusCode, String)> {
    let totals: TotalRow = diesel::sql_query(
        "SELECT COALESCE(SUM(hours_worked), 0) AS total,
                COUNT(DISTINCT employee_id) AS employees
         FROM timeclock_records
         WHERE branch_id = $1 AND date >= $2 AND date < $3",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<Date, _>(start)
    .bind::<Date, _>(end)
    .get_result(conn)
    .map_err(db::map_diesel_err)?;

    let overtime: OvertimeRow = diesel::sql_query(
        "SELECT COALESCE(SUM(hours), 0) AS overtime
         FROM timeclock_overtime
         WHERE branch_id = $1 AND date >= $2 AND date < $3 AND status = 'approved'",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<Date, _>(start)
    .bind::<Date, _>(end)
    .get_result(conn)
    .map_err(db::map_diesel_err)?;

    let employees: TotalRow = diesel::sql_query(
        "SELECT 0::numeric AS total, COUNT(DISTINCT employee_id) AS employees
         FROM (
             SELECT employee_id FROM timeclock_records
             WHERE branch_id = $1 AND date >= $2 AND date < $3
             UNION
             SELECT employee_id FROM timeclock_overtime
             WHERE branch_id = $1 AND date >= $2 AND date < $3 AND status = 'approved'
         ) AS scoped",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<Date, _>(start)
    .bind::<Date, _>(end)
    .get_result(conn)
    .map_err(db::map_diesel_err)?;

    Ok((totals.total, overtime.overtime, employees.employees))
}

fn persist_report(
    conn: &mut PgConnection,
    branch: Uuid,
    period: &str,
    total: Decimal,
    overtime: Decimal,
    employees: i64,
) -> Result<ReportRow, (StatusCode, String)> {
    let updated = diesel::sql_query(
        "UPDATE timeclock_reports
         SET total_hours = $3, overtime_hours = $4, employees = $5, created_at = NOW()
         WHERE branch_id = $1 AND period = $2",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(period)
    .bind::<Numeric, _>(total)
    .bind::<Numeric, _>(overtime)
    .bind::<BigInt, _>(employees)
    .execute(conn)
    .map_err(db::map_diesel_err)?;

    if updated == 0 {
        diesel::sql_query(
            "INSERT INTO timeclock_reports
             (id, period, total_hours, overtime_hours, employees, created_at, branch_id)
             VALUES ($1, $2, $3, $4, $5, NOW(), $6)",
        )
        .bind::<SqlUuid, _>(Uuid::new_v4())
        .bind::<Text, _>(period)
        .bind::<Numeric, _>(total)
        .bind::<Numeric, _>(overtime)
        .bind::<BigInt, _>(employees)
        .bind::<SqlUuid, _>(branch)
        .execute(conn)
        .map_err(db::map_diesel_err)?;
    }

    diesel::sql_query(
        "SELECT id, period, total_hours, overtime_hours, employees, created_at
         FROM timeclock_reports
         WHERE branch_id = $1 AND period = $2
         ORDER BY created_at DESC
         LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(period)
    .get_result::<ReportRow>(conn)
    .map_err(db::map_diesel_err)
}

/// Generates (or refreshes) the branch's report for one `YYYY-MM` period.
pub async fn generate_report(
    headers: HeaderMap,
    Json(req): Json<GenerateReportRequest>,
) -> Result<Json<Report>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let (period, start, end) = resolve_period(req.period)?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let (total, overtime, employees) = aggregate(&mut conn, branch, start, end)?;
    let row = persist_report(&mut conn, branch, &period, total, overtime, employees)?;
    Ok(Json(Report {
        id: row.id,
        period: row.period,
        total_hours: row.total_hours.to_string(),
        overtime_hours: row.overtime_hours.to_string(),
        employees: row.employees,
        created_at: row.created_at,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_bounds_cover_a_month_and_year_rollover() {
        assert_eq!(
            period_bounds("2026-12"),
            NaiveDate::from_ymd_opt(2026, 12, 1).zip(NaiveDate::from_ymd_opt(2027, 1, 1))
        );
        assert_eq!(
            period_bounds("2026-02"),
            NaiveDate::from_ymd_opt(2026, 2, 1).zip(NaiveDate::from_ymd_opt(2026, 3, 1))
        );
        assert!(period_bounds("2026-13").is_none());
        assert!(period_bounds("2026-1").is_none());
        assert!(period_bounds("not-a-month").is_none());
    }

    #[test]
    fn default_period_is_the_current_month() {
        let (period, start, end) = match resolve_period(None) {
            Ok(value) => value,
            Err(_) => {
                assert!(false, "default period resolves");
                return;
            }
        };
        assert_eq!(period, Utc::now().format("%Y-%m").to_string());
        assert_eq!(start.format("%Y-%m").to_string(), period);
        assert!(end > start);
    }
}

use axum::extract::{Json, Path, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use diesel::{Connection, OptionalExtension, RunQueryDsl};

use botclock::punch::PunchKind;

use crate::db;
use crate::reconcile;
use crate::storage::ensure_schema_sync;

use botcore::shared::tenant::{branch_from_claims, org_from_request, user_id_from_request};

/// An opaque session can resolve its verified organization only if there is
/// exactly one active branch. Never choose the first of several branches.
pub fn resolve_branch(headers: &HeaderMap) -> Result<Uuid, (StatusCode, String)> {
    if let Some(branch) = branch_from_claims(headers).filter(|id| !id.is_nil()) {
        return Ok(branch);
    }
    if let Some(org) = org_from_request(headers).filter(|id| !id.is_nil()) {
        #[derive(diesel::QueryableByName)]
        struct Branch {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
        }
        let mut conn = db::pool()?.get().map_err(|_| {
            (StatusCode::SERVICE_UNAVAILABLE, "Workspace unavailable".to_string())
        })?;
        let rows = diesel::sql_query(
            "SELECT id FROM branches WHERE org_id = $1 AND is_active LIMIT 2",
        )
        .bind::<diesel::sql_types::Uuid, _>(org)
        .load::<Branch>(&mut conn)
        .map_err(db::map_diesel_err)?;
        if let [branch] = rows.as_slice() {
            if !branch.id.is_nil() {
                return Ok(branch.id);
            }
        }
    }
    Err((
        StatusCode::FORBIDDEN,
        "A verified workspace branch is required for Timeclock access".to_string(),
    ))
}

/// CLT band split of a requested overtime, owned by `botclock` (#1502).
struct OvertimeBands {
    first_rate_min: u32,
    rest_rate_min: u32,
    first_rate_bps: u32,
    rest_rate_bps: u32,
}

/// Converts a requested overtime in hours to whole minutes and splits it into
/// the first band (50%, up to two hours) and the rest band (100%). Returns
/// `None` when the value is negative or exceeds whole-minute precision, so the
/// caller answers 400 instead of silently recording zero minutes.
fn overtime_bands(hours: rust_decimal::Decimal) -> Option<OvertimeBands> {
    if hours <= rust_decimal::Decimal::ZERO {
        return None;
    }
    let rules = botclock::rules::WorkdayRules::brazil_clt();
    let minutes = (hours * rust_decimal::Decimal::from(60))
        .round_dp(0)
        .to_u32()?;
    let summary = botclock::payroll::compute_summary(
        String::new(),
        Uuid::nil(),
        rules.max_daily_min.saturating_add(minutes),
        &rules,
    );
    Some(OvertimeBands {
        first_rate_min: summary.overtime.first_rate_min,
        rest_rate_min: summary.overtime.rest_rate_min,
        first_rate_bps: rules.overtime_first_rate_bps,
        rest_rate_bps: rules.overtime_rest_rate_bps,
    })
}

fn normalized_overtime_reason(raw: &str) -> Option<&str> {
    let reason = raw.trim();
    if reason.is_empty() { None } else { Some(reason) }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClockEvent {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub kind: String,
    pub timestamp: chrono::DateTime<Utc>,
    pub notes: Option<String>,
}

enum PunchTransactionError {
    Api((StatusCode, String)),
    Database(diesel::result::Error),
}

impl From<diesel::result::Error> for PunchTransactionError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Database(error)
    }
}

impl PunchTransactionError {
    fn into_api(self) -> (StatusCode, String) {
        match self {
            Self::Api(error) => error,
            Self::Database(error) => db::map_diesel_err(error),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeRecord {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub date: chrono::NaiveDate,
    pub clock_in: chrono::DateTime<Utc>,
    pub clock_out: Option<chrono::DateTime<Utc>>,
    pub hours_worked: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OvertimeRequest {
    pub id: Uuid,
    pub employee_id: Uuid,
    pub date: chrono::NaiveDate,
    pub hours: String,
    pub reason: String,
    pub status: String,
    pub approved_by: Option<Uuid>,
    pub created_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub id: Uuid,
    pub period: String,
    pub total_hours: String,
    pub overtime_hours: String,
    pub employees: i64,
    pub created_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct NewClockEvent {
    pub employee_id: Uuid,
    pub kind: String,
    pub notes: Option<String>,
}

/// Treat an identical punch as a retry only when its recorded timestamp is
/// recent and not in the future. Imported rows or a clock correction can leave
/// a future punch in the log; that must not suppress a new punch indefinitely.
fn is_recent_duplicate(
    last_kind: PunchKind,
    last_at: chrono::DateTime<Utc>,
    requested_kind: PunchKind,
    now: chrono::DateTime<Utc>,
) -> bool {
    let elapsed = now.signed_duration_since(last_at);
    last_kind == requested_kind
        && elapsed >= chrono::Duration::zero()
        && elapsed <= chrono::Duration::seconds(120)
}

pub async fn clock_in_out(headers: HeaderMap, Json(req): Json<NewClockEvent>) -> Result<Json<ClockEvent>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let kind = PunchKind::from_kind_str(&req.kind).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!("Invalid punch kind '{}'", req.kind),
        )
    })?;
    // The process mutex reduces local contention. The advisory transaction
    // lock below is the cross-gateway serialization boundary.
    let _worker = crate::worker_lock::acquire(branch, req.employee_id);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let (event, inserted_day) = conn
        .transaction::<_, PunchTransactionError, _>(|conn| {
            crate::allocation_sync::lock_worker_on(conn, branch, req.employee_id)
                .map_err(PunchTransactionError::Api)?;
            let now = Utc::now();
            let day = reconcile::workday_date_for_on(conn, branch, req.employee_id, now)
                .map_err(PunchTransactionError::Api)?;
            let events = reconcile::events_for_day_on(conn, branch, req.employee_id, day)
                .map_err(PunchTransactionError::Api)?;
            if let Some(last) = events.last() {
                if is_recent_duplicate(last.kind, last.at, kind, now) {
                    return Ok((
                        ClockEvent {
                            id: last.id,
                            employee_id: req.employee_id,
                            kind: last.kind.as_str().to_string(),
                            timestamp: last.at,
                            notes: last.notes.clone(),
                        },
                        None,
                    ));
                }
            }
            reconcile::ensure_next_punch_on(conn, branch, req.employee_id, kind)
                .map_err(PunchTransactionError::Api)?;
            let id = Uuid::new_v4();
            diesel::sql_query(
                "INSERT INTO timeclock_events (id, employee_id, kind, ts, notes, branch_id)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(req.employee_id)
            .bind::<diesel::sql_types::Text, _>(kind.as_str())
            .bind::<diesel::sql_types::Timestamptz, _>(now)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.notes.as_deref())
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .execute(conn)?;
            Ok((
                ClockEvent {
                    id,
                    employee_id: req.employee_id,
                    kind: kind.as_str().to_string(),
                    timestamp: now,
                    notes: req.notes.clone(),
                },
                Some(day),
            ))
        })
        .map_err(PunchTransactionError::into_api)?;
    drop(conn);
    if let Some(day) = inserted_day {
        // Keep the Records tab in step with the event log (#3534).
        reconcile::reconcile_record(branch, req.employee_id, day)?;
        // Mirror the accepted punch into reconciled task allocations (#4532).
        // Downstream failure stays pending and never blocks the attendance punch.
        if let Err(error) = crate::workday_service::sync_after_punch(branch, req.employee_id, day) {
            log::warn!("Timeclock allocation reconciliation after punch failed: {error}");
        }
    }
    Ok(Json(event))
}

#[derive(Debug, Deserialize)]
pub struct EventQuery {
    pub employee_id: Option<Uuid>,
    pub date: Option<String>,
}

/// Lists the punches of one employee on one day (`YYYY-MM-DD`, default today).
pub async fn list_events(
    headers: HeaderMap,
    Query(q): Query<EventQuery>,
) -> Result<Json<Vec<ClockEvent>>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let Some(employee_id) = q.employee_id else {
        return Ok(Json(Vec::new()));
    };
    let date = match q.date.as_deref() {
        Some(value) => chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
            .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid date: {e}")))?,
        None => reconcile::workday_date_for(branch, employee_id, Utc::now())?,
    };
    let events = reconcile::events_for_day(branch, employee_id, date)?;
    Ok(Json(events.into_iter().map(|event| ClockEvent {
        id: event.id,
        employee_id: event.employee_id,
        kind: event.kind.as_str().to_string(),
        timestamp: event.at,
        notes: event.notes,
    }).collect()))
}

pub async fn list_records(headers: HeaderMap) -> Result<Json<Vec<TimeRecord>>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)] employee_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Date)] date: chrono::NaiveDate,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] clock_in: chrono::DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)] clock_out: Option<chrono::DateTime<Utc>>,
        #[diesel(sql_type = diesel::sql_types::Numeric)] hours_worked: rust_decimal::Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, employee_id, date, clock_in, clock_out, hours_worked, status
         FROM timeclock_records WHERE branch_id = $1 ORDER BY date DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(rows.into_iter().map(|r| TimeRecord {
        id: r.id, employee_id: r.employee_id, date: r.date, clock_in: r.clock_in,
        clock_out: r.clock_out, hours_worked: r.hours_worked.to_string(), status: r.status,
    }).collect()))
}

pub async fn list_overtime(headers: HeaderMap) -> Result<Json<Vec<OvertimeRequest>>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)] employee_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Date)] date: chrono::NaiveDate,
        #[diesel(sql_type = diesel::sql_types::Numeric)] hours: rust_decimal::Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)] reason: String,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)] approved_by: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, employee_id, date, hours, reason, status, approved_by, created_at
         FROM timeclock_overtime WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(rows.into_iter().map(|r| OvertimeRequest {
        id: r.id, employee_id: r.employee_id, date: r.date, hours: r.hours.to_string(),
        reason: r.reason, status: r.status, approved_by: r.approved_by, created_at: r.created_at,
    }).collect()))
}

pub async fn approve_overtime(headers: HeaderMap, Path(id): Path<String>) -> Result<Json<OvertimeRequest>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id '{id}': {e}")))?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let approver = user_id_from_request(&headers)
        .and_then(|value| Uuid::parse_str(value.trim()).ok());
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)] employee_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Date)] date: chrono::NaiveDate,
        #[diesel(sql_type = diesel::sql_types::Numeric)] hours: rust_decimal::Decimal,
        #[diesel(sql_type = diesel::sql_types::Text)] reason: String,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)] approved_by: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<Utc>,
    }
    let select_sql = "SELECT id, employee_id, date, hours, reason, status, approved_by, created_at
         FROM timeclock_overtime WHERE id = $1 AND branch_id = $2";
    let current: Option<Row> = diesel::sql_query(select_sql)
        .bind::<diesel::sql_types::Uuid, _>(parsed)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<Row>(&mut conn)
        .optional()
        .map_err(db::map_diesel_err)?;
    let Some(current) = current else {
        return Err((StatusCode::NOT_FOUND, format!("Overtime {id} not found")));
    };
    if current.status != "approved" {
        diesel::sql_query(
            "UPDATE timeclock_overtime SET status = 'approved', approved_by = COALESCE(approved_by, $3) WHERE id = $1 AND branch_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(parsed)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(approver)
        .execute(&mut conn)
        .map_err(db::map_diesel_err)?;
    }
    let row: Row = diesel::sql_query(select_sql)
        .bind::<diesel::sql_types::Uuid, _>(parsed)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .get_result::<Row>(&mut conn)
        .map_err(db::map_diesel_err)?;
    Ok(Json(OvertimeRequest {
        id: row.id,
        employee_id: row.employee_id,
        date: row.date,
        hours: row.hours.to_string(),
        reason: row.reason,
        status: row.status,
        approved_by: row.approved_by,
        created_at: row.created_at,
    }))
}

fn approver_id_from_claim(claim: Option<String>) -> Result<Uuid, (StatusCode, String)> {
    claim
        .and_then(|subject| Uuid::parse_str(&subject).ok())
        .ok_or_else(|| {
            (
                StatusCode::FORBIDDEN,
                "A verified user UUID is required to approve overtime".to_string(),
            )
        })
}

#[derive(Debug, Deserialize)]
pub struct NewOvertimeRequest {
    pub employee_id: Uuid,
    pub date: String,
    pub hours: String,
    pub reason: String,
}

pub async fn create_overtime(
    headers: HeaderMap,
    Json(req): Json<NewOvertimeRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let reason = normalized_overtime_reason(&req.reason).ok_or_else(|| {
        (StatusCode::BAD_REQUEST, "An overtime request reason is required".to_string())
    })?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let date = chrono::NaiveDate::parse_from_str(&req.date, "%Y-%m-%d")
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid date: {e}")))?;
    let hours = req
        .hours
        .parse::<rust_decimal::Decimal>()
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid hours: {e}")))?;
    let id = Uuid::new_v4();
    // CLT policy (#1502): the overtime splits into the first band (50%, up to
    // 2h) and the rest band (100%); `botclock` owns the thresholds.
    let bands = overtime_bands(hours).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            format!(
                "Invalid hours '{}': must be a positive number of hours",
                req.hours
            ),
        )
    })?;
    diesel::sql_query(
        "INSERT INTO timeclock_overtime (id, employee_id, date, hours, reason, status, branch_id)
         VALUES ($1, $2, $3, $4, $5, 'pending', $6)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(req.employee_id)
    .bind::<diesel::sql_types::Date, _>(date)
    .bind::<diesel::sql_types::Numeric, _>(hours)
    .bind::<diesel::sql_types::Text, _>(reason)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(serde_json::json!({
        "ok": true,
        "id": id,
        "overtime_first_rate_min": bands.first_rate_min,
        "overtime_rest_rate_min": bands.rest_rate_min,
        "overtime_first_rate_bps": bands.first_rate_bps,
        "overtime_rest_rate_bps": bands.rest_rate_bps,
    })))
}

pub async fn get_reports(headers: HeaderMap) -> Result<Json<Vec<Report>>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] period: String,
        #[diesel(sql_type = diesel::sql_types::Numeric)] total_hours: rust_decimal::Decimal,
        #[diesel(sql_type = diesel::sql_types::Numeric)] overtime_hours: rust_decimal::Decimal,
        #[diesel(sql_type = diesel::sql_types::BigInt)] employees: i64,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, period, total_hours, overtime_hours, employees, created_at
         FROM timeclock_reports WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(rows.into_iter().map(|r| Report {
        id: r.id, period: r.period, total_hours: r.total_hours.to_string(),
        overtime_hours: r.overtime_hours.to_string(), employees: r.employees, created_at: r.created_at,
    }).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;

    fn bands(hours: &str) -> Option<OvertimeBands> {
        match hours.parse::<Decimal>() {
            Ok(value) => overtime_bands(value),
            Err(_) => None,
        }
    }

    #[test]
    fn overtime_within_first_band_uses_fifty_percent_only() {
        let split = bands("1.5").expect("1.5h overtime is valid");
        assert_eq!(split.first_rate_min, 90);
        assert_eq!(split.rest_rate_min, 0);
    }

    #[test]
    fn overtime_beyond_two_hours_splits_into_both_bands() {
        let split = bands("3").expect("3h overtime is valid");
        assert_eq!(split.first_rate_min, 120);
        assert_eq!(split.rest_rate_min, 60);
        assert!(split.rest_rate_bps > split.first_rate_bps);
    }

    #[test]
    fn negative_hours_are_rejected_and_fractions_round_to_minutes() {
        assert!(bands("-1").is_none());
        let half_hour = bands("0.5").expect("0.5h overtime is valid");
        assert_eq!(half_hour.first_rate_min, 30);
    }

    #[test]
    fn overtime_approver_must_be_a_verified_user_uuid() {
        let actor = Uuid::from_u128(7);
        assert_eq!(approver_id_from_claim(Some(actor.to_string())), Ok(actor));
        assert_eq!(
            approver_id_from_claim(None).map_err(|(status, _)| status),
            Err(StatusCode::FORBIDDEN)
        );
        assert_eq!(
            approver_id_from_claim(Some("not-a-uuid".to_string())).map_err(|(status, _)| status),
            Err(StatusCode::FORBIDDEN)
        );
    }

    #[test]
    fn overtime_reason_must_contain_non_whitespace_text() {
        assert_eq!(normalized_overtime_reason("  Medical appointment  "), Some("Medical appointment"));
        assert_eq!(normalized_overtime_reason("   \n\t"), None);
    }

    #[test]
    fn future_punch_is_not_treated_as_a_recent_retry() {
        let now = Utc::now();
        let future = now + chrono::Duration::seconds(1);
        assert!(!is_recent_duplicate(PunchKind::In, future, PunchKind::In, now));
        assert!(is_recent_duplicate(
            PunchKind::In,
            now - chrono::Duration::seconds(120),
            PunchKind::In,
            now
        ));
        assert!(!is_recent_duplicate(
            PunchKind::In,
            now - chrono::Duration::seconds(121),
            PunchKind::In,
            now
        ));
        assert!(!is_recent_duplicate(
            PunchKind::In,
            now,
            PunchKind::Out,
            now
        ));
    }
}

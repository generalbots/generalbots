//! Optional read tracking (#3468/#3469).
//!
//! Two facts drive this module:
//!
//! * A remote image request does not prove that a person read the message. The
//!   pixel is off unless an administrator configured an HTTPS public origin and
//!   the sender explicitly opted in for that message.
//! * A tracking token is a revocable capability. Status, list, stats, revoke and
//!   delete are scoped to the authenticated sender, the mailbox and the tenant.
//!
//! Raw requests are recorded as classifications with no IP and no user agent;
//! only an eligible class advances the estimated-open counter. Everything else
//! is shown to the sender as unknown activity, never as a read.

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use crate::models::{extract_user_from_session, AppState, EmailError};
use crate::tracking_guard::{
    classify, estimate, is_duplicate, is_signed_or_encrypted, pixel_url, token_state,
    validate_public_origin, LoadClass, TokenState, TOKEN_TTL_DAYS,
};
use crate::tracking_notify::{notify_possible_open, NotifyOutcome};
use crate::types::{
    ApiResponse, EmailTrackingParams, ListTrackingQuery, TrackingPreviewResponse,
    TrackingStatsResponse, TrackingStatusResponse,
};

const TRACKING_PIXEL: [u8; 43] = [
    0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00, 0x01, 0x00, 0x80, 0x00, 0x00, 0xFF, 0xFF, 0xFF,
    0x00, 0x00, 0x00, 0x21, 0xF9, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00, 0x2C, 0x00, 0x00, 0x00, 0x00,
    0x01, 0x00, 0x01, 0x00, 0x00, 0x02, 0x02, 0x44, 0x01, 0x00, 0x3B,
];

pub struct TrackingError(pub StatusCode, pub &'static str);

impl IntoResponse for TrackingError {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

fn unauthenticated() -> TrackingError {
    TrackingError(StatusCode::UNAUTHORIZED, "Authentication required")
}

fn forbidden() -> TrackingError {
    TrackingError(StatusCode::NOT_FOUND, "Tracking record not found")
}

/// Administrator-controlled public origin. `email-tracking-origin` wins; an
/// older deployment that only has `server-url` is accepted when it is a clean
/// HTTPS origin. Anything else disables tracking instead of producing a URL a
/// recipient cannot load or a plain-text link.
pub fn configured_origin(state: &Arc<AppState>) -> Option<String> {
    for key in ["email-tracking-origin", "server-url"] {
        if let Ok(raw) = (state.secrets_provider)(key) {
            match validate_public_origin(&raw) {
                Ok(origin) => return Some(origin),
                Err(error) => log::warn!("Mail tracking origin from {key} unusable: {error}"),
            }
        }
    }
    None
}

fn tracking_enabled(state: &Arc<AppState>, bot_id: Option<Uuid>) -> bool {
    let key = match bot_id {
        Some(id) => format!("email-read-pixel:{id}"),
        None => "email-read-pixel".to_string(),
    };
    (state.secrets_provider)(&key).map(|value| value.to_lowercase() == "true").unwrap_or(false)
}

/// `off` (default) or `opt-in`: with `off`, even a master-enabled deployment
/// does not inject a pixel; the sender's per-message choice is the only switch.
fn tracking_mode_allows_choice(state: &Arc<AppState>) -> bool {
    (state.secrets_provider)("email-tracking-mode")
        .map(|value| value.trim().eq_ignore_ascii_case("opt-in"))
        .unwrap_or(false)
}

/// Whether this send may carry a pixel at all.
pub fn tracking_allowed(
    state: &Arc<AppState>,
    bot_id: Option<Uuid>,
    requested: bool,
    disclosed: bool,
    is_html: bool,
    body: &str,
) -> bool {
    requested
        && disclosed
        && is_html
        && !body.trim().is_empty()
        && !is_signed_or_encrypted(body)
        && tracking_enabled(state, bot_id)
        && tracking_mode_allows_choice(state)
        && configured_origin(state).is_some()
}

/// Returns the body with the pixel appended, or `None` when tracking is not
/// usable — a misconfigured origin, a plain-text message or a signed payload.
pub fn inject_tracking_pixel(
    html_body: &str,
    tracking_id: &str,
    state: &Arc<AppState>,
) -> Option<String> {
    let origin = configured_origin(state)?;
    if is_signed_or_encrypted(html_body) {
        return None;
    }
    let image = format!(
        r#"<img src="{}" width="1" height="1" style="display:none;visibility:hidden;width:1px;height:1px;border:0;" alt="" />"#,
        pixel_url(&origin, tracking_id)
    );
    Some(match closing_body_offset(html_body) {
        Some(index) => {
            let mut out = String::with_capacity(html_body.len() + image.len());
            out.push_str(&html_body[..index]);
            out.push_str(&image);
            out.push_str(&html_body[index..]);
            out
        }
        None => format!("{html_body}{image}"),
    })
}

/// Byte offset of the first `</body>` tag, matched case-insensitively.
fn closing_body_offset(html: &str) -> Option<usize> {
    html.to_ascii_lowercase().find("</body>")
}

pub fn save_email_tracking_record(
    pool: Arc<crate::models::DbPool>,
    params: EmailTrackingParams,
) -> Result<(), String> {
    let mut db_conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
    let now = Utc::now();
    diesel::sql_query(
        "INSERT INTO sent_email_tracking
        (id, tracking_id, bot_id, account_id, from_email, to_email, cc, bcc, subject, sent_at, read_count, is_read, notify_opens, public_origin)
        VALUES ($1, $2, $3, $4, $5, $6, $7, NULL, $8, $9, 0, false, $10, $11)",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(params.tracking_id)
    .bind::<diesel::sql_types::Uuid, _>(params.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(params.account_id)
    .bind::<diesel::sql_types::Text, _>(params.from_email)
    .bind::<diesel::sql_types::Text, _>(params.to_email)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(params.cc)
    .bind::<diesel::sql_types::Text, _>(params.subject)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Bool, _>(params.notify_opens)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(params.public_origin)
    .execute(&mut db_conn)
    .map_err(|error| format!("Failed to save tracking record: {error}"))?;
    // Bcc is intentionally not stored: it is private to the sender and is not
    // needed to estimate opens.
    Ok(())
}

#[derive(QueryableByName)]
struct TokenRow {
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    sent_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    revoked_at: Option<DateTime<Utc>>,
}

fn token_row(
    conn: &mut PgConnection,
    tracking_id: Uuid,
) -> Result<Option<TokenRow>, diesel::result::Error> {
    diesel::sql_query("SELECT sent_at, revoked_at FROM sent_email_tracking WHERE tracking_id = $1")
        .bind::<diesel::sql_types::Uuid, _>(tracking_id)
        .get_result(conn)
        .optional()
}

#[derive(QueryableByName)]
struct LastEventRow {
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    received_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    classification: String,
}

fn last_event(
    conn: &mut PgConnection,
    tracking_id: Uuid,
) -> Option<(DateTime<Utc>, LoadClass)> {
    let row: LastEventRow = diesel::sql_query(
        "SELECT received_at, classification FROM sent_email_tracking_events \
         WHERE tracking_id = $1 ORDER BY received_at DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(tracking_id)
    .get_result(conn)
    .optional()
    .ok()??;
    let class = match row.classification.as_str() {
        "human" => LoadClass::Human,
        "automated" => LoadClass::Automated,
        "preview" => LoadClass::Preview,
        "proxy" => LoadClass::Proxy,
        _ => LoadClass::Unknown,
    };
    Some((row.received_at, class))
}

fn record_event(
    conn: &mut PgConnection,
    tracking_id: Uuid,
    class: LoadClass,
    eligible: bool,
    duplicate: bool,
    now: DateTime<Utc>,
) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO sent_email_tracking_events \
         (tracking_id, received_at, classification, eligible) VALUES ($1, $2, $3, $4)",
    )
    .bind::<diesel::sql_types::Uuid, _>(tracking_id)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Text, _>(class.as_str())
    .bind::<diesel::sql_types::Bool, _>(eligible)
    .execute(conn)
    .map_err(|error| format!("tracking event insert failed: {error}"))?;
    if duplicate {
        return Ok(());
    }
    if eligible {
        diesel::sql_query(
            "UPDATE sent_email_tracking SET \
             is_read = true, read_count = read_count + 1, eligible_read_count = eligible_read_count + 1, \
             read_at = COALESCE(read_at, $2), last_activity_at = $2, updated_at = $2 \
             WHERE tracking_id = $1 AND revoked_at IS NULL",
        )
        .bind::<diesel::sql_types::Uuid, _>(tracking_id)
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .execute(conn)
        .map_err(|error| format!("tracking update failed: {error}"))?;
    } else {
        diesel::sql_query(
            "UPDATE sent_email_tracking SET \
             read_count = read_count + 1, last_activity_at = $2, updated_at = $2 \
             WHERE tracking_id = $1 AND revoked_at IS NULL",
        )
        .bind::<diesel::sql_types::Uuid, _>(tracking_id)
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .execute(conn)
        .map_err(|error| format!("tracking activity update failed: {error}"))?;
    }
    Ok(())
}

pub async fn serve_tracking_pixel(
    Path(tracking_id): Path<String>,
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let parsed = Uuid::parse_str(&tracking_id).ok();
    let user_agent = headers.get("user-agent").and_then(|value| value.to_str().ok());
    let purpose = headers
        .get("purpose")
        .or_else(|| headers.get("sec-purpose"))
        .and_then(|value| value.to_str().ok());
    let accepts_images = headers
        .get("accept")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.contains("image/"))
        .unwrap_or(false);
    let class = classify(user_agent, purpose, accepts_images);

    if let Some(tracking_uuid) = parsed {
        let pool = state.pool.clone();
        match tokio::task::spawn_blocking(move || -> Result<bool, String> {
            let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
            let row = match token_row(&mut conn, tracking_uuid) {
                Ok(Some(row)) => row,
                Ok(None) => return Ok(false),
                Err(error) => return Err(format!("token lookup failed: {error}")),
            };
            let now = Utc::now();
            // A revoked or expired token is answered with the same image and no
            // event: the sender gets no signal and an attacker learns nothing.
            if matches!(
                token_state(row.sent_at, row.revoked_at, now),
                TokenState::Revoked | TokenState::Expired
            ) {
                return Ok(false);
            }
            let duplicate = is_duplicate(last_event(&mut conn, tracking_uuid), now, class);
            let eligible = class.is_eligible() && !duplicate;
            record_event(&mut conn, tracking_uuid, class, eligible, duplicate, now)?;
            Ok(eligible)
        })
        .await
        {
            Ok(Ok(eligible)) => {
                if eligible {
                    let pool = state.pool.clone();
                    let notified = tokio::task::spawn_blocking(move || {
                        notify_possible_open(&pool, tracking_uuid)
                    })
                    .await;
                    match notified {
                        Ok(NotifyOutcome::Delivered) => {
                            botlog::safe_info!("Possible-open notification delivered")
                        }
                        Ok(_) => {}
                        Err(error) => log::warn!("Possible-open notification task failed: {error}"),
                    }
                }
                botlog::safe_info!(
                    "Mail tracking load recorded (eligible: {eligible}, class: {})",
                    class.as_str()
                );
            }
            Ok(Err(error)) => log::warn!("Mail tracking load skipped: {error}"),
            Err(error) => log::warn!("Mail tracking task failed: {error}"),
        }
    }

    (
        StatusCode::OK,
        [
            ("content-type", "image/gif"),
            ("cache-control", "no-store, no-cache, must-revalidate, max-age=0"),
            ("pragma", "no-cache"),
            ("expires", "0"),
        ],
        TRACKING_PIXEL.to_vec(),
    )
}

pub async fn get_tracking_status(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(tracking_id): Path<String>,
) -> Result<Json<ApiResponse<TrackingStatusResponse>>, TrackingError> {
    let user_id = extract_user_from_session(&headers).map_err(|_| unauthenticated())?;
    let tracking_uuid =
        Uuid::parse_str(&tracking_id).map_err(|_| forbidden())?;
    let pool = state.pool.clone();
    let record = tokio::task::spawn_blocking(move || get_tracking_record(pool, user_id, tracking_uuid))
        .await
        .map_err(|error| {
            log::warn!("Tracking status task failed: {error}");
            TrackingError(StatusCode::INTERNAL_SERVER_ERROR, "Tracking lookup failed")
        })?
        .map_err(|error| {
            log::warn!("Tracking status query failed: {error}");
            forbidden()
        })?;
    botlog::safe_info!("Mail tracking status lookup authorised");
    Ok(Json(ApiResponse { success: true, data: Some(record), message: None }))
}

/// Kept as one string so the offline guard can verify the owner join (#GHSA-r5vx-4997-379x).
const TRACKING_RECORD_SQL: &str =
    "SELECT t.tracking_id, t.account_id, t.to_email, t.subject, t.sent_at, t.read_at, t.read_count, \
     t.eligible_read_count, t.last_activity_at, t.revoked_at \
     FROM sent_email_tracking t \
     JOIN user_email_accounts a ON a.id = t.account_id \
     WHERE t.tracking_id = $1 AND a.user_id = $2 AND a.is_active = true";

pub(crate) fn get_tracking_record(
    pool: Arc<crate::models::DbPool>,
    user_id: Uuid,
    tracking_id: Uuid,
) -> Result<TrackingStatusResponse, String> {
    let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        tracking_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        account_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        to_email: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        subject: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        sent_at: DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
        read_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        read_count: i32,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        eligible_read_count: i32,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
        last_activity_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
        revoked_at: Option<DateTime<Utc>>,
    }
    let row: Row = diesel::sql_query(TRACKING_RECORD_SQL)
        .bind::<diesel::sql_types::Uuid, _>(tracking_id)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result(&mut conn)
        .map_err(|error| format!("Tracking record not found: {error}"))?;
    Ok(status_from_row(TrackingFacts {
        tracking_id: row.tracking_id,
        account_id: row.account_id,
        to_email: row.to_email,
        subject: row.subject,
        sent_at: row.sent_at,
        read_at: row.read_at,
        read_count: row.read_count,
        eligible_read_count: row.eligible_read_count,
        last_activity_at: row.last_activity_at,
        revoked_at: row.revoked_at,
    }))
}

struct TrackingFacts {
    tracking_id: Uuid,
    account_id: Uuid,
    to_email: String,
    subject: String,
    sent_at: DateTime<Utc>,
    read_at: Option<DateTime<Utc>>,
    read_count: i32,
    eligible_read_count: i32,
    last_activity_at: Option<DateTime<Utc>>,
    revoked_at: Option<DateTime<Utc>>,
}

fn status_from_row(facts: TrackingFacts) -> TrackingStatusResponse {
    let summary = estimate(i64::from(facts.read_count), i64::from(facts.eligible_read_count));
    TrackingStatusResponse {
        tracking_id: facts.tracking_id.to_string(),
        account_id: facts.account_id.to_string(),
        to_email: facts.to_email,
        subject: facts.subject,
        sent_at: facts.sent_at.to_rfc3339(),
        is_read: facts.eligible_read_count > 0,
        read_at: facts.read_at.map(|at| at.to_rfc3339()),
        read_count: facts.read_count,
        eligible_read_count: facts.eligible_read_count,
        estimated_opens: summary.estimated_opens,
        unknown_loads: summary.unknown_loads,
        confidence: summary.confidence,
        uncertain: summary.uncertain,
        last_activity_at: facts.last_activity_at.map(|at| at.to_rfc3339()),
        expires_at: Some(
            (facts.sent_at + chrono::Duration::days(TOKEN_TTL_DAYS)).to_rfc3339(),
        ),
        revoked_at: facts.revoked_at.map(|at| at.to_rfc3339()),
    }
}

pub async fn list_sent_emails_tracking(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<ListTrackingQuery>,
) -> Result<Json<ApiResponse<Vec<TrackingStatusResponse>>>, TrackingError> {
    let user_id = extract_user_from_session(&headers).map_err(|_| unauthenticated())?;
    let pool = state.pool.clone();
    let records = tokio::task::spawn_blocking(move || list_tracking_records(pool, user_id, query))
        .await
        .map_err(|error| {
            log::warn!("Tracking list task failed: {error}");
            TrackingError(StatusCode::INTERNAL_SERVER_ERROR, "Tracking list failed")
        })?
        .map_err(|error| {
            log::warn!("Tracking list query failed: {error}");
            TrackingError(StatusCode::INTERNAL_SERVER_ERROR, "Tracking list failed")
        })?;
    botlog::safe_info!("Mail tracking list lookup authorised");
    Ok(Json(ApiResponse { success: true, data: Some(records), message: None }))
}

/// Kept as one string so the offline guard can verify the bind order (#3029).
///
/// `narrowed_to_account` appends a fourth placeholder, `$4`, so a caller can
/// restrict the page to one of its own mailboxes. The owner join and
/// `a.user_id = $1` stay in every spelling: the filter only narrows rows the
/// caller already owns, it never widens the scope.
pub(crate) fn tracking_list_sql(read_filter: &str, narrowed_to_account: bool) -> String {
    let account_filter = if narrowed_to_account {
        " AND t.account_id = $4"
    } else {
        ""
    };
    format!(
        "SELECT t.tracking_id, t.account_id, t.to_email, t.subject, t.sent_at, t.read_at, t.read_count, \
                t.eligible_read_count, t.last_activity_at, t.revoked_at \
         FROM sent_email_tracking t \
         JOIN user_email_accounts a ON a.id = t.account_id \
         WHERE a.user_id = $1 AND a.is_active = true{read_filter}{account_filter} \
         ORDER BY t.sent_at DESC LIMIT $2 OFFSET $3"
    )
}

pub(crate) fn list_tracking_records(
    pool: Arc<crate::models::DbPool>,
    user_id: Uuid,
    query: ListTrackingQuery,
) -> Result<Vec<TrackingStatusResponse>, String> {
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let offset = query.offset.unwrap_or(0).max(0);
    let read_filter = match query.filter.as_deref() {
        Some("read") => " AND t.is_read = true",
        Some("unread") => " AND t.is_read = false",
        Some("unknown") => " AND t.eligible_read_count = 0 AND t.read_count > 0",
        _ => "",
    };
    // `account_id` narrows an already owner-scoped page. A malformed id cannot
    // match a mailbox, so it answers an empty page instead of falling back to
    // every mailbox the caller owns.
    let account_scope = match query.account_id.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) => match Uuid::parse_str(raw) {
            Ok(account_id) => Some(account_id),
            Err(_) => return Ok(Vec::new()),
        },
    };
    let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        tracking_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        account_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        to_email: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        subject: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        sent_at: DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
        read_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        read_count: i32,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        eligible_read_count: i32,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
        last_activity_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
        revoked_at: Option<DateTime<Utc>>,
    }
    let sql = tracking_list_sql(read_filter, account_scope.is_some());
    let rows: Vec<Row> = match account_scope {
        Some(account_id) => diesel::sql_query(sql)
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .bind::<diesel::sql_types::BigInt, _>(limit)
            .bind::<diesel::sql_types::BigInt, _>(offset)
            .bind::<diesel::sql_types::Uuid, _>(account_id)
            .load(&mut conn)
            .map_err(|error| format!("Query failed: {error}"))?,
        None => diesel::sql_query(sql)
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .bind::<diesel::sql_types::BigInt, _>(limit)
            .bind::<diesel::sql_types::BigInt, _>(offset)
            .load(&mut conn)
            .map_err(|error| format!("Query failed: {error}"))?,
    };
    Ok(rows
        .into_iter()
        .map(|row| {
            status_from_row(TrackingFacts {
                tracking_id: row.tracking_id,
                account_id: row.account_id,
                to_email: row.to_email,
                subject: row.subject,
                sent_at: row.sent_at,
                read_at: row.read_at,
                read_count: row.read_count,
                eligible_read_count: row.eligible_read_count,
                last_activity_at: row.last_activity_at,
                revoked_at: row.revoked_at,
            })
        })
        .collect())
}

pub async fn get_tracking_stats(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<TrackingStatsResponse>>, TrackingError> {
    let user_id = extract_user_from_session(&headers).map_err(|_| unauthenticated())?;
    let pool = state.pool.clone();
    let stats = tokio::task::spawn_blocking(move || calculate_tracking_stats(pool, user_id))
        .await
        .map_err(|error| {
            log::warn!("Tracking stats task failed: {error}");
            TrackingError(StatusCode::INTERNAL_SERVER_ERROR, "Tracking stats failed")
        })?
        .map_err(|error| {
            log::warn!("Tracking stats query failed: {error}");
            TrackingError(StatusCode::INTERNAL_SERVER_ERROR, "Tracking stats failed")
        })?;
    Ok(Json(ApiResponse { success: true, data: Some(stats), message: None }))
}

/// Kept as one string so the offline guard can verify the owner join (#GHSA-r5vx-4997-379x).
const TRACKING_STATS_SQL: &str = "SELECT COUNT(*) AS total_sent, \
                COUNT(*) FILTER (WHERE t.is_read = true) AS total_read, \
                COALESCE(SUM(t.eligible_read_count), 0) AS total_estimated, \
                CAST(AVG(EXTRACT(EPOCH FROM (t.read_at - t.sent_at)) / 3600) \
                    FILTER (WHERE t.is_read = true) AS DOUBLE PRECISION) \
                    AS avg_time_hours \
         FROM sent_email_tracking t \
         JOIN user_email_accounts a ON a.id = t.account_id \
         WHERE a.user_id = $1 AND a.is_active = true";

fn calculate_tracking_stats(
    pool: Arc<crate::models::DbPool>,
    user_id: Uuid,
) -> Result<TrackingStatsResponse, String> {
    let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
    #[derive(QueryableByName)]
    struct StatsRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        total_sent: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        total_read: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        total_estimated: i64,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Double>)]
        avg_time_hours: Option<f64>,
    }
    let stats: StatsRow = diesel::sql_query(TRACKING_STATS_SQL)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result(&mut conn)
        .map_err(|error| format!("Stats query failed: {error}"))?;
    let read_rate = if stats.total_sent > 0 {
        (stats.total_read as f64 / stats.total_sent as f64) * 100.0
    } else {
        0.0
    };
    Ok(TrackingStatsResponse {
        total_sent: stats.total_sent,
        total_read: stats.total_read,
        read_rate,
        avg_time_to_read_hours: stats.avg_time_hours,
        estimated_opens: stats.total_estimated,
        uncertain: true,
    })
}

/// Administrator preview: says whether the origin is usable and shows the
/// shape of the URL with a placeholder token, never a real one.
pub async fn preview_tracking(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<ApiResponse<TrackingPreviewResponse>>, TrackingError> {
    extract_user_from_session(&headers).map_err(|_| unauthenticated())?;
    let origin = configured_origin(&state);
    let mode = (state.secrets_provider)("email-tracking-mode")
        .unwrap_or_else(|_| "off".to_string());
    let mut blockers: Vec<String> = Vec::new();
    if origin.is_none() {
        blockers.push("The public HTTPS origin is not configured.".to_string());
    }
    if !tracking_enabled(&state, None) {
        blockers.push("The read-tracking feature is switched off.".to_string());
    }
    if !mode.trim().eq_ignore_ascii_case("opt-in") {
        blockers.push("The deployment does not allow the per-message choice.".to_string());
    }
    let sample = origin.as_deref().map(|value| {
        pixel_url(value, "00000000-0000-0000-0000-000000000000")
    });
    Ok(Json(ApiResponse {
        success: true,
        data: Some(TrackingPreviewResponse {
            enabled: blockers.is_empty(),
            origin,
            mode,
            sample_url: sample,
            blockers,
        }),
        message: None,
    }))
}

pub async fn revoke_tracking(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(tracking_id): Path<String>,
) -> Result<Json<ApiResponse<()>>, TrackingError> {
    let user_id = extract_user_from_session(&headers).map_err(|_| unauthenticated())?;
    let tracking_uuid = Uuid::parse_str(&tracking_id).map_err(|_| forbidden())?;
    let pool = state.pool.clone();
    let affected = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
        diesel::sql_query(
            "UPDATE sent_email_tracking t SET revoked_at = NOW(), updated_at = NOW() \
             FROM user_email_accounts a \
             WHERE t.tracking_id = $1 AND a.id = t.account_id AND a.user_id = $2 \
               AND t.revoked_at IS NULL",
        )
        .bind::<diesel::sql_types::Uuid, _>(tracking_uuid)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .execute(&mut conn)
        .map_err(|error| format!("revoke failed: {error}"))
    })
    .await
    .map_err(|error| {
        log::warn!("Tracking revoke task failed: {error}");
        TrackingError(StatusCode::INTERNAL_SERVER_ERROR, "Tracking revoke failed")
    })?
    .map_err(|error| {
        log::warn!("Tracking revoke query failed: {error}");
        TrackingError(StatusCode::INTERNAL_SERVER_ERROR, "Tracking revoke failed")
    })?;
    if affected == 0 {
        return Err(forbidden());
    }
    botlog::safe_info!("Mail tracking token revoked");
    Ok(Json(ApiResponse { success: true, data: None, message: None }))
}

pub async fn delete_tracking(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(tracking_id): Path<String>,
) -> Result<Json<ApiResponse<()>>, TrackingError> {
    let user_id = extract_user_from_session(&headers).map_err(|_| unauthenticated())?;
    let tracking_uuid = Uuid::parse_str(&tracking_id).map_err(|_| forbidden())?;
    let pool = state.pool.clone();
    let affected = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|error| format!("DB connection error: {error}"))?;
        let deleted = diesel::sql_query(
            "DELETE FROM sent_email_tracking t USING user_email_accounts a \
             WHERE t.tracking_id = $1 AND a.id = t.account_id AND a.user_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(tracking_uuid)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .execute(&mut conn)
        .map_err(|error| format!("delete failed: {error}"))?;
        if deleted > 0 {
            // The retained events go with the record; nothing survives a
            // deletion the sender asked for.
            diesel::sql_query("DELETE FROM sent_email_tracking_events WHERE tracking_id = $1")
                .bind::<diesel::sql_types::Uuid, _>(tracking_uuid)
                .execute(&mut conn)
                .map_err(|error| format!("event delete failed: {error}"))?;
        }
        Ok::<_, String>(deleted)
    })
    .await
    .map_err(|error| {
        log::warn!("Tracking delete task failed: {error}");
        TrackingError(StatusCode::INTERNAL_SERVER_ERROR, "Tracking delete failed")
    })?
    .map_err(|error| {
        log::warn!("Tracking delete query failed: {error}");
        TrackingError(StatusCode::INTERNAL_SERVER_ERROR, "Tracking delete failed")
    })?;
    if affected == 0 {
        return Err(forbidden());
    }
    botlog::safe_info!("Mail tracking record deleted");
    Ok(Json(ApiResponse { success: true, data: None, message: None }))
}

pub async fn get_latest_email(State(_state): State<Arc<AppState>>) -> Result<Json<serde_json::Value>, EmailError> {
    Ok(Json(serde_json::json!({ "success": false, "message": "Please use the new /api/email/list endpoint with account_id" })))
}

pub async fn get_email(Path(_campaign_id): Path<String>, State(_state): State<Arc<AppState>>) -> Result<Json<serde_json::Value>, EmailError> {
    Ok(Json(serde_json::json!({ "success": false, "message": "Please use the new /api/email/list endpoint with account_id" })))
}

pub async fn track_click(
    Path((campaign_id, email)): Path<(String, String)>,
    State(_state): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>, EmailError> {
    // Campaign clicks are not read receipts; keep the endpoint but do not log
    // the address or link it to an open (#3468). Only the path lengths are
    // recorded so a malformed route stays diagnosable.
    log::debug!(
        "Campaign click recorded (campaign={} chars, address={} chars)",
        campaign_id.len(),
        email.len()
    );
    Ok(Json(serde_json::json!({ "success": true, "message": "Click tracked successfully" })))
}

#[cfg(test)]
#[path = "tracking_tests.rs"]
mod tracking_tests;

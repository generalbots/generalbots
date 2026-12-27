//! Settings → App permissions: the signed-in person's stored agent grants.
//!
//! The consent gate keeps grants in `app_permissions` (unique per user, app
//! and action class). Settings lists them and can revoke one; revoking deletes
//! the row so the next action asks for consent again. Another user's grant is
//! never addressable because every query includes `user_id = caller`.

use std::sync::Arc;

use axum::extract::{Json, Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json as AxumJson;
use chrono::{DateTime, Datelike, TimeZone, Utc};
use diesel::sql_types::{Bool, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use diesel::RunQueryDsl;
use serde_json::{json, Value};
use uuid::Uuid;

use botcore::shared::state::AppState;

use super::settings_api::{get_conn, resolve_user_id};

struct Reply(StatusCode, AxumJson<Value>);

impl IntoResponse for Reply {
    fn into_response(self) -> Response {
        let mut response = (self.0, self.1).into_response();
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, no-store"),
        );
        response
    }
}

fn error(status: StatusCode, code: &str) -> Reply {
    Reply(status, AxumJson(json!({ "error": code })))
}

type Conn = diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>;

fn person(state: &Arc<AppState>, headers: &HeaderMap) -> Result<(Conn, Uuid), Reply> {
    let user_id = resolve_user_id(state, headers)
        .map_err(|(status, _)| error(status, "session_required"))?;
    let conn = get_conn(state)
        .ok_or_else(|| error(StatusCode::INTERNAL_SERVER_ERROR, "database_unavailable"))?;
    Ok((conn, user_id))
}

#[derive(Debug, diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct PermissionRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    app_id: String,
    #[diesel(sql_type = Text)]
    action_class: String,
    #[diesel(sql_type = Text)]
    scope: String,
    #[diesel(sql_type = Bool)]
    granted: bool,
    #[diesel(sql_type = Text)]
    granted_via: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    expires_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Timestamptz)]
    granted_at: DateTime<Utc>,
}

/// Last instant of the UTC month that contains `now` (first instant of the
/// next month). Matches `botconsent::store::end_of_month_utc` without adding a
/// dependency from Settings to the consent crate.
pub fn end_of_month_utc(now: DateTime<Utc>) -> DateTime<Utc> {
    let (year, month) = (now.year(), now.month());
    let (next_year, next_month) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    match Utc.with_ymd_and_hms(next_year, next_month, 1, 0, 0, 0) {
        chrono::LocalResult::Single(t) => t,
        _ => now,
    }
}

/// Effective expiry shown to the person. `None` means the grant never expires
/// (or is revoked); sensitive `payment` grants are capped to the end of the
/// month they were created in, mirroring the consent gate.
pub fn effective_expires_at(
    granted: bool,
    action_class: &str,
    granted_at: DateTime<Utc>,
    expires_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    if !granted {
        return None;
    }
    if action_class == "payment" {
        let cycle_end = end_of_month_utc(now);
        let grant_cycle_end = end_of_month_utc(granted_at).min(cycle_end);
        return Some(expires_at.map_or(grant_cycle_end, |raw| raw.min(cycle_end)));
    }
    expires_at
}

/// Whether a grant is effective now. Sensitive `payment` grants are capped to
/// the end of the month they were created in, mirroring the consent gate.
pub fn is_effective(
    granted: bool,
    action_class: &str,
    granted_at: DateTime<Utc>,
    expires_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> bool {
    if !granted {
        return false;
    }
    effective_expires_at(granted, action_class, granted_at, expires_at, now)
        .map_or(true, |at| at > now)
}

/// GET `/api/user/app-permissions` -> `{ permissions: [...] }`.
pub async fn list(State(state): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    let (mut conn, user_id) = match person(&state, &headers) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    let rows = match diesel::sql_query(
        "SELECT id, app_id::text AS app_id, action_class::text AS action_class, \
                scope::text AS scope, granted, granted_via::text AS granted_via, \
                expires_at, granted_at \
         FROM app_permissions WHERE user_id = $1 \
         ORDER BY granted_at DESC LIMIT 200",
    )
    .bind::<SqlUuid, _>(user_id)
    .load::<PermissionRow>(&mut conn)
    {
        Ok(rows) => rows,
        Err(failure) => {
            log::warn!("app permissions list failed: {failure}");
            return error(StatusCode::INTERNAL_SERVER_ERROR, "permissions_unavailable");
        }
    };
    let now = Utc::now();
    let permissions: Vec<Value> = rows
        .into_iter()
        .map(|row| {
            let scope = serde_json::from_str::<Value>(&row.scope).unwrap_or(Value::Null);
            let effective = is_effective(
                row.granted,
                &row.action_class,
                row.granted_at,
                row.expires_at,
                now,
            );
            let effective_expiry = effective_expires_at(
                row.granted,
                &row.action_class,
                row.granted_at,
                row.expires_at,
                now,
            );
            json!({
                "id": row.id,
                "app_id": row.app_id,
                "action_class": row.action_class,
                "scope": scope,
                "granted": row.granted,
                "granted_via": row.granted_via,
                "expires_at": row.expires_at,
                "effective_expires_at": effective_expiry,
                "granted_at": row.granted_at,
                "effective": effective,
            })
        })
        .collect();
    Reply(StatusCode::OK, AxumJson(json!({ "permissions": permissions })))
}

/// DELETE `/api/user/app-permissions/:permission_id` -> `{ success, removed }`.
pub async fn revoke(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(permission_id): Path<Uuid>,
) -> impl IntoResponse {
    let (mut conn, user_id) = match person(&state, &headers) {
        Ok(found) => found,
        Err(reply) => return reply,
    };
    let deleted = match diesel::sql_query(
        "DELETE FROM app_permissions WHERE id = $1 AND user_id = $2",
    )
    .bind::<SqlUuid, _>(permission_id)
    .bind::<SqlUuid, _>(user_id)
    .execute(&mut conn)
    {
        Ok(count) => count,
        Err(failure) => {
            log::warn!("app permission revoke failed: {failure}");
            return error(StatusCode::INTERNAL_SERVER_ERROR, "permission_revoke_failed");
        }
    };
    if deleted == 0 {
        return error(StatusCode::NOT_FOUND, "permission_not_found");
    }
    Reply(
        StatusCode::OK,
        AxumJson(json!({ "success": true, "removed": deleted })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(raw: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(raw)
            .map(|parsed| parsed.with_timezone(&Utc))
            .unwrap_or(DateTime::<Utc>::MIN_UTC)
    }

    #[test]
    fn active_expired_and_revoked_grants_are_distinct() {
        let now = at("2026-07-15T12:00:00Z");
        assert!(is_effective(true, "read", now, None, now));
        assert!(is_effective(
            true,
            "read",
            now,
            Some(at("2026-08-01T00:00:00Z")),
            now
        ));
        assert!(!is_effective(
            true,
            "read",
            now,
            Some(at("2026-07-01T00:00:00Z")),
            now
        ));
        assert!(!is_effective(false, "read", now, None, now));
    }

    #[test]
    fn payment_grants_do_not_outlive_their_cycle() {
        let granted_at = at("2026-06-20T12:00:00Z");
        let june = at("2026-06-25T12:00:00Z");
        let july = at("2026-07-02T12:00:00Z");
        assert!(is_effective(true, "payment", granted_at, None, june));
        assert!(!is_effective(true, "payment", granted_at, None, july));
        assert_eq!(
            effective_expires_at(true, "payment", granted_at, None, june),
            Some(at("2026-07-01T00:00:00Z"))
        );
        assert_eq!(
            effective_expires_at(true, "read", granted_at, None, june),
            None
        );
    }

    #[test]
    fn month_boundary_is_utc_first_of_next_month() {
        let now = at("2026-12-31T23:59:59Z");
        assert_eq!(end_of_month_utc(now), at("2027-01-01T00:00:00Z"));
    }
}

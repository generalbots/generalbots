//! #3370 / #3603 — the in-app notification feed.
//!
//! The shell bell (`GBToasts`) used to read only `localStorage`, so a grant
//! created on another machine never reached the recipient. These endpoints are
//! the server side of the feed: one authenticated caller, their own rows only.
//!
//! Three states are tracked independently (#3603):
//!
//! | State | Column | Written by |
//! |---|---|---|
//! | delivered | `created_at` | the share/notify path that inserted the row |
//! | seen | `read_at` | an explicit mark-read/unread action |
//! | acted | `acted_at` | following the item's deep link or action |
//!
//! A transient toast is presentation only: it never marks a row seen. Delivery
//! deduplication is the unique index on `(user_id, kind, resource_type,
//! resource_id)` plus `created_at`, so a repeated share updates nothing and is
//! never announced twice. A dismissed toast leaves an unreviewed row in the
//! feed and in the badge count.
//!
//! The routes are static siblings of `/api/notifications/push/*`; no listing
//! endpoint exposes another user's rows, and no row carries a credential.

use super::*;

/// Rows per page. Small enough that the bell can poll cheaply.
const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 100;

#[derive(Debug, Deserialize)]
pub struct NotificationsQuery {
    /// When true, only rows that are neither seen nor acted are returned.
    #[serde(default)]
    pub unread: Option<bool>,
    /// `delivered`, `seen` or `acted`; an unknown value means every state.
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct MarkReadBody {
    /// Mark every unseen row instead of naming ids.
    #[serde(default)]
    pub all: bool,
    #[serde(default)]
    pub ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ClearBody {
    /// Remove every seen or acted row instead of naming ids.
    #[serde(default)]
    pub all: bool,
    #[serde(default)]
    pub ids: Vec<String>,
}

#[derive(QueryableByName)]
struct NotificationRow {
    #[diesel(sql_type = SqlUuid)]
    id: uuid::Uuid,
    #[diesel(sql_type = Text)]
    kind: String,
    #[diesel(sql_type = Text)]
    title: String,
    #[diesel(sql_type = Text)]
    body: String,
    #[diesel(sql_type = Text)]
    resource_type: String,
    #[diesel(sql_type = Text)]
    resource_id: String,
    #[diesel(sql_type = Nullable<Text>)]
    deep_app: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    deep_params: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    created_at: chrono::DateTime<chrono::Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    read_at: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    acted_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(QueryableByName)]
struct UnreadRow {
    #[diesel(sql_type = BigInt)]
    total: i64,
}

fn unreviewed_count(
    conn: &mut PgConnection,
    user_id: uuid::Uuid,
) -> Result<i64, diesel::result::Error> {
    Ok(diesel::sql_query(
        "SELECT COUNT(*)::bigint AS total FROM user_notifications \
         WHERE user_id = $1 AND read_at IS NULL AND acted_at IS NULL",
    )
    .bind::<SqlUuid, _>(user_id)
    .get_result::<UnreadRow>(conn)?
    .total)
}

fn parse_ids(ids: &[String]) -> Vec<uuid::Uuid> {
    ids.iter()
        .filter_map(|raw| uuid::Uuid::parse_str(raw).ok())
        .collect()
}

/// `GET /api/notifications?unread=true&state=&limit=` — the caller's feed,
/// newest first, together with the badge count of rows still unreviewed.
pub async fn list_notifications(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<NotificationsQuery>,
    request_locale: botcore::i18n::RequestLocale,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let only_unread = query.unread.unwrap_or(false);
    let state_filter = match query.state.as_deref() {
        Some("delivered") => " AND read_at IS NULL AND acted_at IS NULL",
        Some("seen") => " AND read_at IS NOT NULL AND acted_at IS NULL",
        Some("acted") => " AND acted_at IS NOT NULL",
        _ => "",
    };
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let unread = unreviewed_count(&mut conn, user.user_id)
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let sql = format!(
        "SELECT id, kind, title, body, resource_type, resource_id, deep_app, \
                deep_params::text AS deep_params, created_at, read_at, acted_at \
         FROM user_notifications \
         WHERE user_id = $1 AND ($2::boolean = false OR (read_at IS NULL AND acted_at IS NULL)){state_filter} \
         ORDER BY created_at DESC LIMIT $3"
    );
    let rows = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(user.user_id)
        .bind::<Bool, _>(only_unread)
        .bind::<BigInt, _>(limit)
        .load::<NotificationRow>(&mut conn)
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|row| {
            let params = row
                .deep_params
                .as_deref()
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
                .unwrap_or_else(|| serde_json::json!({}));
            let acted = row.acted_at.is_some();
            let seen = acted || row.read_at.is_some();
            let item_state = if acted {
                "acted"
            } else if row.read_at.is_some() {
                "seen"
            } else {
                "delivered"
            };
            serde_json::json!({
                "id": row.id.to_string(),
                "key": format!("{}:{}:{}", row.kind, row.resource_type, row.resource_id),
                "kind": row.kind,
                "title": row.title,
                "body": row.body,
                "resource_type": row.resource_type,
                "resource_id": row.resource_id,
                "deep_app": row.deep_app,
                "deep_params": params,
                "state": item_state,
                "delivered": true,
                "seen": seen,
                "acted": acted,
                // Kept for older clients: "read" is the seen state.
                "read": seen,
                "delivered_at": row.created_at.to_rfc3339(),
                "seen_at": row.read_at.map(|value| value.to_rfc3339()),
                "acted_at": row.acted_at.map(|value| value.to_rfc3339()),
            })
        })
        .collect();

    Ok(Json(serde_json::json!({
        "unread": unread,
        "items": items,
    })))
}

/// `POST /api/notifications/read` — explicitly mark named rows (or every
/// unreviewed row) as seen. A toast appearing is not a read acknowledgement.
pub async fn mark_notifications_read(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    Json(body): Json<MarkReadBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let marked = if body.all {
        diesel::sql_query(
            "UPDATE user_notifications SET read_at = NOW() \
             WHERE user_id = $1 AND read_at IS NULL AND acted_at IS NULL",
        )
        .bind::<SqlUuid, _>(user.user_id)
        .execute(&mut conn)
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
    } else {
        let mut total = 0usize;
        for id in parse_ids(&body.ids) {
            total += diesel::sql_query(
                "UPDATE user_notifications SET read_at = NOW() \
                 WHERE id = $1 AND user_id = $2 AND read_at IS NULL AND acted_at IS NULL",
            )
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(user.user_id)
            .execute(&mut conn)
            .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
        }
        total
    };

    Ok(Json(serde_json::json!({
        "success": true,
        "marked": marked,
        "unread": unreviewed_count(&mut conn, user.user_id)
            .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?,
    })))
}

/// `POST /api/notifications/unread` — return an explicitly seen row to the
/// unreviewed state. An acted row stays acted: a resolved request must not
/// promote its original action again.
pub async fn mark_notifications_unread(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    Json(body): Json<MarkReadBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let cleared = if body.all {
        diesel::sql_query(
            "UPDATE user_notifications SET read_at = NULL \
             WHERE user_id = $1 AND read_at IS NOT NULL AND acted_at IS NULL",
        )
        .bind::<SqlUuid, _>(user.user_id)
        .execute(&mut conn)
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
    } else {
        let mut total = 0usize;
        for id in parse_ids(&body.ids) {
            total += diesel::sql_query(
                "UPDATE user_notifications SET read_at = NULL \
                 WHERE id = $1 AND user_id = $2 AND read_at IS NOT NULL AND acted_at IS NULL",
            )
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(user.user_id)
            .execute(&mut conn)
            .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
        }
        total
    };

    Ok(Json(serde_json::json!({
        "success": true,
        "marked": cleared,
        "unread": unreviewed_count(&mut conn, user.user_id)
            .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?,
    })))
}

/// `POST /api/notifications/acted` — record that the recipient followed the
/// item's action. This also marks the row seen and is idempotent.
pub async fn mark_notifications_acted(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    Json(body): Json<MarkReadBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let mut marked = 0usize;
    for id in parse_ids(&body.ids) {
        marked += diesel::sql_query(
            "UPDATE user_notifications \
             SET read_at = COALESCE(read_at, NOW()), acted_at = COALESCE(acted_at, NOW()) \
             WHERE id = $1 AND user_id = $2",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(user.user_id)
        .execute(&mut conn)
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    }

    Ok(Json(serde_json::json!({
        "success": true,
        "marked": marked,
        "unread": unreviewed_count(&mut conn, user.user_id)
            .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?,
    })))
}

/// `POST /api/notifications/clear` — remove rows the recipient has already seen
/// or acted on. An unreviewed row is never removed here: dismissing a toast
/// must leave an important request discoverable.
pub async fn clear_notifications(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    Json(body): Json<ClearBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let removed = if body.all {
        diesel::sql_query(
            "DELETE FROM user_notifications \
             WHERE user_id = $1 AND (read_at IS NOT NULL OR acted_at IS NOT NULL)",
        )
        .bind::<SqlUuid, _>(user.user_id)
        .execute(&mut conn)
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
    } else {
        let mut total = 0usize;
        for id in parse_ids(&body.ids) {
            total += diesel::sql_query(
                "DELETE FROM user_notifications \
                 WHERE id = $1 AND user_id = $2 AND (read_at IS NOT NULL OR acted_at IS NOT NULL)",
            )
            .bind::<SqlUuid, _>(id)
            .bind::<SqlUuid, _>(user.user_id)
            .execute(&mut conn)
            .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
        }
        total
    };

    Ok(Json(serde_json::json!({
        "success": true,
        "removed": removed,
        "unread": unreviewed_count(&mut conn, user.user_id)
            .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?,
    })))
}

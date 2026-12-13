//! #3370 — the in-app notification feed.
//!
//! The shell bell (`GBToasts`) used to read only `localStorage`, so a grant
//! created on another machine never reached the recipient. These endpoints are
//! the server side of the feed: one authenticated caller, their own rows only,
//! and a read state that persists across devices.
//!
//! The routes are static siblings of `/api/notifications/push/*`; no listing
//! endpoint exposes another user's rows, and no row carries a credential.

use super::*;

/// Rows per page. Small enough that the bell can poll cheaply.
const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 100;

#[derive(Debug, Deserialize)]
pub struct NotificationsQuery {
    /// When true, only unread rows are returned.
    #[serde(default)]
    pub unread: Option<bool>,
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct MarkReadBody {
    /// Mark every unread row instead of naming ids.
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
}

#[derive(QueryableByName)]
struct UnreadRow {
    #[diesel(sql_type = BigInt)]
    total: i64,
}

fn unread_count(conn: &mut PgConnection, user_id: uuid::Uuid) -> Result<i64, diesel::result::Error> {
    Ok(diesel::sql_query(
        "SELECT COUNT(*)::bigint AS total FROM user_notifications \
         WHERE user_id = $1 AND read_at IS NULL",
    )
    .bind::<SqlUuid, _>(user_id)
    .get_result::<UnreadRow>(conn)?
    .total)
}

/// `GET /api/notifications?unread=true&limit=` — the caller's feed, newest
/// first, together with the unread badge count.
pub async fn list_notifications(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<NotificationsQuery>,
    request_locale: botcore::i18n::RequestLocale,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let only_unread = query.unread.unwrap_or(false);
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let unread = unread_count(&mut conn, user.user_id)
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let rows = diesel::sql_query(
        "SELECT id, kind, title, body, resource_type, resource_id, deep_app, \
                deep_params::text AS deep_params, created_at, read_at \
         FROM user_notifications \
         WHERE user_id = $1 AND ($2::boolean = false OR read_at IS NULL) \
         ORDER BY created_at DESC LIMIT $3",
    )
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
            serde_json::json!({
                "id": row.id.to_string(),
                "kind": row.kind,
                "title": row.title,
                "body": row.body,
                "resource_type": row.resource_type,
                "resource_id": row.resource_id,
                "deep_app": row.deep_app,
                "deep_params": params,
                "read": row.read_at.is_some(),
                "created_at": row.created_at.to_rfc3339(),
            })
        })
        .collect();

    Ok(Json(serde_json::json!({
        "unread": unread,
        "items": items,
    })))
}

/// `POST /api/notifications/read` — mark named rows (or every unread row) as
/// read. Only the caller's own rows are matched, so an id from another tenant
/// updates nothing.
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
             WHERE user_id = $1 AND read_at IS NULL",
        )
        .bind::<SqlUuid, _>(user.user_id)
        .execute(&mut conn)
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
    } else {
        let mut total = 0usize;
        for id in body.ids.iter().filter_map(|raw| uuid::Uuid::parse_str(raw).ok()) {
            total += diesel::sql_query(
                "UPDATE user_notifications SET read_at = NOW() \
                 WHERE id = $1 AND user_id = $2 AND read_at IS NULL",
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
        "unread": unread_count(&mut conn, user.user_id)
            .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?,
    })))
}

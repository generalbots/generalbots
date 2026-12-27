//! Saved read-only queries for the Database app (#4736).
//!
//! Saved queries are tenant-scoped by the verified workspace branch AND the
//! resolved bot: every read, update and delete filters on both columns, and a
//! caller only sees their own rows plus queries explicitly marked shared.
//! Mutations require the administrator gate and only read-only SQL is stored
//! (the same `sql_policy::classify_read` used by the runner).

use super::*;
use diesel::sql_types::{Bool, Nullable, Text, Uuid as SqlUuid};
use diesel::OptionalExtension;

#[derive(Debug, Clone, Copy)]
pub(super) struct RequestScope {
    pub branch_id: uuid::Uuid,
    pub user_id: uuid::Uuid,
}

#[derive(Debug, Serialize)]
pub struct SavedQuery {
    pub id: uuid::Uuid,
    pub bot_id: uuid::Uuid,
    pub user_id: uuid::Uuid,
    pub name: String,
    pub query_text: String,
    pub description: Option<String>,
    pub is_shared: Option<bool>,
    pub created_at: String,
    pub updated_at: String,
    pub branch_id: uuid::Uuid,
}

#[derive(QueryableByName)]
struct SavedQueryRow {
    #[diesel(sql_type = SqlUuid)]
    id: uuid::Uuid,
    #[diesel(sql_type = SqlUuid)]
    bot_id: uuid::Uuid,
    #[diesel(sql_type = SqlUuid)]
    user_id: uuid::Uuid,
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Text)]
    query_text: String,
    #[diesel(sql_type = Nullable<Text>)]
    description: Option<String>,
    #[diesel(sql_type = Nullable<Bool>)]
    is_shared: Option<bool>,
    #[diesel(sql_type = Text)]
    created_at: String,
    #[diesel(sql_type = Text)]
    updated_at: String,
    #[diesel(sql_type = SqlUuid)]
    branch_id: uuid::Uuid,
}

impl From<SavedQueryRow> for SavedQuery {
    fn from(row: SavedQueryRow) -> Self {
        Self {
            id: row.id,
            bot_id: row.bot_id,
            user_id: row.user_id,
            name: row.name,
            query_text: row.query_text,
            description: row.description,
            is_shared: row.is_shared,
            created_at: row.created_at,
            updated_at: row.updated_at,
            branch_id: row.branch_id,
        }
    }
}

#[derive(Serialize)]
pub struct SavedQueryList {
    pub queries: Vec<SavedQuery>,
}

#[derive(Deserialize)]
pub struct SaveSavedQueryRequest {
    pub name: String,
    pub query_text: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub is_shared: Option<bool>,
}

#[derive(Deserialize)]
pub struct UpdateSavedQueryRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub query_text: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub is_shared: Option<bool>,
}

#[derive(QueryableByName)]
struct BotBranchRow {
    #[diesel(sql_type = SqlUuid)]
    branch_id: uuid::Uuid,
}

#[derive(QueryableByName)]
struct UserByIdRow {
    #[diesel(sql_type = SqlUuid)]
    id: uuid::Uuid,
}

const SAVED_QUERY_RETURNING: &str =
    "RETURNING id, bot_id, user_id, name, query_text, description, is_shared, \
     created_at::text AS created_at, updated_at::text AS updated_at, branch_id";

pub(super) fn main_conn() -> Result<
    diesel::r2d2::PooledConnection<
        diesel::r2d2::ConnectionManager<diesel::PgConnection>,
    >,
    (StatusCode, Json<serde_json::Value>),
> {
    let pool = db::pool().map_err(|(code, msg)| {
        (
            code,
            Json(serde_json::json!({ "error": msg })),
        )
    })?;
    pool.get().map_err(|error| {
        internal_error(&format!("Main DB connection error: {error}"))
    })
}

/// Resolves the workspace branch and user UUID that own saved queries for the
/// already-authorized `bot_id`.
pub(super) fn resolve_scope(
    headers: &HeaderMap,
    bot_id: uuid::Uuid,
    conn: &mut diesel::PgConnection,
) -> Result<RequestScope, (StatusCode, Json<serde_json::Value>)> {
    let bot_branch = sql_query(
        "SELECT branch_id FROM bots WHERE id = $1 AND is_active = true",
    )
    .bind::<SqlUuid, _>(bot_id)
    .get_result::<BotBranchRow>(&mut *conn)
    .optional()
    .map_err(|error| internal_error(&format!("Scope lookup failed: {error}")))?
    .map(|row| row.branch_id)
    .ok_or_else(|| error_response("Bot not found or inactive"))?;

    let claimed_branch =
        botcore::shared::tenant::branch_from_request(headers, &mut *conn);
    if let Some(claimed) = claimed_branch {
        if !claimed.is_nil() && claimed != bot_branch {
            return Err((
                StatusCode::FORBIDDEN,
                Json(serde_json::json!({
                    "error": "Bot not accessible in this workspace"
                })),
            ));
        }
    }

    let user_id = resolve_user_uuid(headers, &mut *conn)?;
    Ok(RequestScope {
        branch_id: bot_branch,
        user_id,
    })
}

fn resolve_user_uuid(
    headers: &HeaderMap,
    conn: &mut diesel::PgConnection,
) -> Result<uuid::Uuid, (StatusCode, Json<serde_json::Value>)> {
    if let Some(raw) = botcore::shared::tenant::user_id_from_request(headers) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Ok(match uuid::Uuid::parse_str(trimmed) {
                Ok(id) => id,
                Err(_) => stable_user_uuid(trimmed),
            });
        }
    }
    if let Some(email) = botcore::shared::tenant::email_from_request(headers) {
        let row = sql_query(
            "SELECT id FROM users WHERE lower(email) = lower($1) \
             AND is_active = true LIMIT 1",
        )
        .bind::<Text, _>(&email)
        .get_result::<UserByIdRow>(&mut *conn)
        .optional()
        .map_err(|error| internal_error(&format!("User lookup failed: {error}")))?;
        if let Some(row) = row {
            return Ok(row.id);
        }
    }
    Ok(uuid::Uuid::nil())
}

fn validate_saved_query(sql: &str) -> Result<String, (StatusCode, Json<serde_json::Value>)> {
    let trimmed = sql.trim();
    if trimmed.is_empty() {
        return Err(error_response("Query cannot be empty"));
    }
    super::sql_policy::classify_read(trimmed)
        .map_err(|error| error_response(&error.message()))?;
    Ok(trimmed.to_string())
}

fn validate_name(name: &str) -> Result<String, (StatusCode, Json<serde_json::Value>)> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(error_response("Saved query name is required"));
    }
    if trimmed.chars().count() > 255 {
        return Err(error_response("Saved query name is too long"));
    }
    Ok(trimmed.to_string())
}

pub async fn list_saved_queries(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<SavedQueryList>, (StatusCode, Json<serde_json::Value>)> {
    let bot_id = extract_bot_id(&headers)?;
    let mut conn = main_conn()?;
    let scope = resolve_scope(&headers, bot_id, &mut conn)?;
    let rows: Vec<SavedQueryRow> = sql_query(
        "SELECT id, bot_id, user_id, name, query_text, description, is_shared, \
                created_at::text AS created_at, updated_at::text AS updated_at, branch_id \
         FROM database_saved_queries \
         WHERE bot_id = $1 AND branch_id = $2 \
           AND (user_id = $3 OR is_shared = TRUE) \
         ORDER BY updated_at DESC, name ASC",
    )
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .get_results(&mut conn)
    .map_err(|error| sanitized_error("botdatabase::saved_queries::list", &error))?;

    Ok(Json(SavedQueryList {
        queries: rows.into_iter().map(SavedQuery::from).collect(),
    }))
}

pub async fn create_saved_query(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<SaveSavedQueryRequest>,
) -> Result<Json<SavedQuery>, (StatusCode, Json<serde_json::Value>)> {
    require_database_admin(&headers)?;
    let bot_id = extract_bot_id(&headers)?;
    let mut conn = main_conn()?;
    let scope = resolve_scope(&headers, bot_id, &mut conn)?;
    let name = validate_name(&payload.name)?;
    let query_text = validate_saved_query(&payload.query_text)?;
    let description = payload
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let is_shared = payload.is_shared.unwrap_or(false);

    let row = sql_query(format!(
        "INSERT INTO database_saved_queries \
         (id, bot_id, user_id, name, query_text, description, is_shared, branch_id, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, $3, $4, $5, $6, $7, NOW(), NOW()) {SAVED_QUERY_RETURNING}"
    ))
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<Text, _>(&name)
    .bind::<Text, _>(&query_text)
    .bind::<Nullable<Text>, _>(description.as_deref())
    .bind::<Bool, _>(is_shared)
    .bind::<SqlUuid, _>(scope.branch_id)
    .get_result::<SavedQueryRow>(&mut conn)
    .map_err(|error| sanitized_error("botdatabase::saved_queries::create", &error))?;

    Ok(Json(SavedQuery::from(row)))
}

pub async fn update_saved_query(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(payload): Json<UpdateSavedQueryRequest>,
) -> Result<Json<SavedQuery>, (StatusCode, Json<serde_json::Value>)> {
    require_database_admin(&headers)?;
    let query_id = uuid::Uuid::parse_str(id.trim())
        .map_err(|_| error_response("Invalid saved query id"))?;
    let bot_id = extract_bot_id(&headers)?;
    let mut conn = main_conn()?;
    let scope = resolve_scope(&headers, bot_id, &mut conn)?;

    let name = match payload.name.as_deref() {
        Some(value) => Some(validate_name(value)?),
        None => None,
    };
    let query_text = match payload.query_text.as_deref() {
        Some(value) => Some(validate_saved_query(value)?),
        None => None,
    };
    if name.is_none() && query_text.is_none() && payload.description.is_none()
        && payload.is_shared.is_none()
    {
        return Err(error_response("No saved query changes specified"));
    }
    let description = payload
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);

    let row = sql_query(format!(
        "UPDATE database_saved_queries \
         SET name = COALESCE($1, name), \
             query_text = COALESCE($2, query_text), \
             description = COALESCE($3, description), \
             is_shared = COALESCE($4, is_shared), \
             updated_at = NOW() \
         WHERE id = $5 AND bot_id = $6 AND branch_id = $7 {SAVED_QUERY_RETURNING}"
    ))
    .bind::<Nullable<Text>, _>(name.as_deref())
    .bind::<Nullable<Text>, _>(query_text.as_deref())
    .bind::<Nullable<Text>, _>(description.as_deref())
    .bind::<Nullable<Bool>, _>(payload.is_shared)
    .bind::<SqlUuid, _>(query_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .get_result::<SavedQueryRow>(&mut conn)
    .optional()
    .map_err(|error| sanitized_error("botdatabase::saved_queries::update", &error))?
    .ok_or_else(|| (StatusCode::NOT_FOUND, Json(serde_json::json!({"error": "Saved query not found"}))))?;

    Ok(Json(SavedQuery::from(row)))
}

pub async fn delete_saved_query(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<ApiResult>, (StatusCode, Json<serde_json::Value>)> {
    require_database_admin(&headers)?;
    let query_id = uuid::Uuid::parse_str(id.trim())
        .map_err(|_| error_response("Invalid saved query id"))?;
    let bot_id = extract_bot_id(&headers)?;
    let mut conn = main_conn()?;
    let scope = resolve_scope(&headers, bot_id, &mut conn)?;
    let affected = sql_query(
        "DELETE FROM database_saved_queries \
         WHERE id = $1 AND bot_id = $2 AND branch_id = $3",
    )
    .bind::<SqlUuid, _>(query_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .execute(&mut conn)
    .map_err(|error| sanitized_error("botdatabase::saved_queries::delete", &error))?;
    if affected == 0 {
        return Err((StatusCode::NOT_FOUND, Json(serde_json::json!({"error": "Saved query not found"}))));
    }
    Ok(Json(ApiResult {
        success: true,
        message: "Saved query deleted".to_string(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_queries_must_be_single_read_only_statements() {
        for query in [
            "SELECT 1",
            "SELECT * FROM database_sample_items ORDER BY name",
            "WITH x AS (SELECT 1) SELECT * FROM x",
            "EXPLAIN SELECT 1",
        ] {
            assert!(validate_saved_query(query).is_ok(), "must accept: {query}");
        }
        for query in [
            "",
            "DELETE FROM database_sample_items",
            "UPDATE database_sample_items SET quantity = 0",
            "INSERT INTO database_sample_items (name) VALUES ('x')",
            "DROP TABLE database_sample_items",
            "SELECT 1; DROP TABLE database_sample_items",
            "WITH x AS (DELETE FROM database_sample_items RETURNING *) SELECT * FROM x",
            "SELECT pg_read_file('/etc/passwd')",
        ] {
            assert!(validate_saved_query(query).is_err(), "must reject: {query}");
        }
    }

    #[test]
    fn saved_query_names_are_trimmed_and_bounded() {
        assert_eq!(validate_name("  Sample items  ").as_deref(), Ok("Sample items"));
        assert!(validate_name("   ").is_err());
        assert!(validate_name(&"a".repeat(256)).is_err());
    }
}

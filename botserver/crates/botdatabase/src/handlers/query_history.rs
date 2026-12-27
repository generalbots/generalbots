//! Query history for the Database app (#4736).
//!
//! Every executed statement is recorded best-effort in
//! `database_query_history`, scoped to the caller's workspace branch, bot and
//! user. History listing is administrator-only; a history write failure never
//! fails the query itself.

use super::*;
use diesel::sql_types::{BigInt, Bool, Integer, Nullable, Text, Uuid as SqlUuid};

#[derive(Debug, Serialize)]
pub struct QueryHistoryEntry {
    pub id: uuid::Uuid,
    pub bot_id: uuid::Uuid,
    pub user_id: uuid::Uuid,
    pub query_text: String,
    pub is_mutation: bool,
    pub row_count: Option<i64>,
    pub duration_ms: Option<i64>,
    pub error_message: Option<String>,
    pub executed_at: String,
    pub branch_id: uuid::Uuid,
}

#[derive(QueryableByName)]
struct QueryHistoryRow {
    #[diesel(sql_type = SqlUuid)]
    id: uuid::Uuid,
    #[diesel(sql_type = SqlUuid)]
    bot_id: uuid::Uuid,
    #[diesel(sql_type = SqlUuid)]
    user_id: uuid::Uuid,
    #[diesel(sql_type = Text)]
    query_text: String,
    #[diesel(sql_type = Bool)]
    is_mutation: bool,
    #[diesel(sql_type = Nullable<BigInt>)]
    row_count: Option<i64>,
    #[diesel(sql_type = Nullable<BigInt>)]
    duration_ms: Option<i64>,
    #[diesel(sql_type = Nullable<Text>)]
    error_message: Option<String>,
    #[diesel(sql_type = Text)]
    executed_at: String,
    #[diesel(sql_type = SqlUuid)]
    branch_id: uuid::Uuid,
}

impl From<QueryHistoryRow> for QueryHistoryEntry {
    fn from(row: QueryHistoryRow) -> Self {
        Self {
            id: row.id,
            bot_id: row.bot_id,
            user_id: row.user_id,
            query_text: row.query_text,
            is_mutation: row.is_mutation,
            row_count: row.row_count,
            duration_ms: row.duration_ms,
            error_message: row.error_message,
            executed_at: row.executed_at,
            branch_id: row.branch_id,
        }
    }
}

#[derive(Serialize)]
pub struct QueryHistoryList {
    pub history: Vec<QueryHistoryEntry>,
}

pub async fn list_query_history(
    State(_state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<QueryHistoryList>, (StatusCode, Json<serde_json::Value>)> {
    require_database_admin(&headers)?;
    let bot_id = extract_bot_id(&headers)?;
    let mut conn = main_conn()?;
    let scope = resolve_scope(&headers, bot_id, &mut conn)?;
    let rows: Vec<QueryHistoryRow> = sql_query(
        "SELECT id, bot_id, user_id, query_text, is_mutation, \
                row_count::bigint AS row_count, duration_ms::bigint AS duration_ms, \
                error_message, executed_at::text AS executed_at, branch_id \
         FROM database_query_history \
         WHERE bot_id = $1 AND branch_id = $2 AND user_id = $3 \
         ORDER BY executed_at DESC LIMIT 50",
    )
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(scope.branch_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .get_results(&mut conn)
    .map_err(|error| sanitized_error("botdatabase::query_history::list", &error))?;

    Ok(Json(QueryHistoryList {
        history: rows.into_iter().map(QueryHistoryEntry::from).collect(),
    }))
}

/// Best-effort query history write; a history failure never fails the query.
pub(super) fn record_query_history(
    headers: &HeaderMap,
    bot_id: uuid::Uuid,
    query_text: &str,
    is_mutation: bool,
    row_count: Option<i64>,
    duration_ms: u128,
    error_message: Option<&str>,
) {
    if let Err(error) = try_record_query_history(
        headers,
        bot_id,
        query_text,
        is_mutation,
        row_count,
        duration_ms,
        error_message,
    ) {
        log::warn!("database query history skipped: {error}");
    }
}

fn body_error_message(body: &Json<serde_json::Value>, fallback: &str) -> String {
    body.0
        .get("error")
        .and_then(|value| value.as_str())
        .unwrap_or(fallback)
        .to_string()
}

fn try_record_query_history(
    headers: &HeaderMap,
    bot_id: uuid::Uuid,
    query_text: &str,
    is_mutation: bool,
    row_count: Option<i64>,
    duration_ms: u128,
    error_message: Option<&str>,
) -> Result<(), String> {
    let mut conn = main_conn().map_err(|(_, body)| {
        body_error_message(&body, "main database unavailable")
    })?;
    let scope = resolve_scope(headers, bot_id, &mut conn).map_err(|(_, body)| {
        body_error_message(&body, "query scope unavailable")
    })?;
    let duration = i64::try_from(duration_ms).unwrap_or(i64::MAX);
    let row_count = row_count.map(|value| i32::try_from(value).unwrap_or(i32::MAX));
    sql_query(
        "INSERT INTO database_query_history \
         (bot_id, user_id, query_text, is_mutation, row_count, duration_ms, error_message, executed_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW(), $8)",
    )
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .bind::<Text, _>(query_text)
    .bind::<Bool, _>(is_mutation)
    .bind::<Nullable<Integer>, _>(row_count)
    .bind::<BigInt, _>(duration)
    .bind::<Nullable<Text>, _>(error_message)
    .bind::<SqlUuid, _>(scope.branch_id)
    .execute(&mut conn)
    .map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_error_message_prefers_body_text() {
        let body = Json(serde_json::json!({ "error": "scope unavailable" }));
        assert_eq!(body_error_message(&body, "fallback"), "scope unavailable");
        let empty = Json(serde_json::json!({}));
        assert_eq!(body_error_message(&empty, "fallback"), "fallback");
    }
}

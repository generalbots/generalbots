use super::*;
use diesel::OptionalExtension;
use std::collections::{HashMap, HashSet};

#[derive(diesel::QueryableByName)]
struct PrimaryKeyColumn {
    #[diesel(sql_type = diesel::sql_types::Text)]
    column_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    data_type: String,
}

#[derive(diesel::QueryableByName)]
struct ColumnTypeRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    column_name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    data_type: String,
}

#[derive(diesel::QueryableByName)]
struct LockedRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    locked: bool,
}

#[derive(diesel::QueryableByName)]
struct MatchRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    matches: bool,
}

#[derive(Debug)]
enum RowUpdateError {
    BadRequest(&'static str, String),
    Conflict(&'static str, String),
    Internal(String),
}

impl From<diesel::result::Error> for RowUpdateError {
    fn from(error: diesel::result::Error) -> Self {
        let (_, message) = crate::db::map_diesel_err(error);
        Self::Internal(message)
    }
}

impl RowUpdateError {
    fn into_http(self) -> (StatusCode, Json<serde_json::Value>) {
        match self {
            Self::BadRequest(code, message) => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": message, "code": code })),
            ),
            Self::Conflict(code, message) => (
                StatusCode::CONFLICT,
                Json(serde_json::json!({ "error": message, "code": code })),
            ),
            Self::Internal(message) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": message, "code": "row_update_failed" })),
            ),
        }
    }
}

fn primary_key_columns(
    conn: &mut diesel::PgConnection,
    table: &str,
) -> Result<Vec<PrimaryKeyColumn>, diesel::result::Error> {
    sql_query(
        "SELECT a.attname::text AS column_name, format_type(a.atttypid, a.atttypmod) AS data_type
         FROM pg_index i
         JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = ANY(i.indkey)
         WHERE i.indisprimary AND a.attrelid = to_regclass($1)",
    )
    .bind::<diesel::sql_types::Text, _>(table)
    .get_results(conn)
}

fn table_column_types(
    conn: &mut diesel::PgConnection,
    table: &str,
) -> Result<HashMap<String, String>, diesel::result::Error> {
    let rows: Vec<ColumnTypeRow> = sql_query(
        "SELECT a.attname::text AS column_name, format_type(a.atttypid, a.atttypmod) AS data_type
         FROM pg_attribute a
         WHERE a.attrelid = to_regclass($1)
           AND a.attnum > 0
           AND NOT a.attisdropped",
    )
    .bind::<diesel::sql_types::Text, _>(table)
    .get_results(conn)?;
    Ok(rows
        .into_iter()
        .map(|row| (row.column_name, row.data_type))
        .collect())
}

fn normalize_column_value(
    data_type: &str,
    value: &serde_json::Value,
) -> Result<serde_json::Value, RowUpdateError> {
    let lower = data_type.to_ascii_lowercase();
    let base = match lower.split('(').next() {
        Some(part) => part.trim(),
        None => lower.trim(),
    };
    if base == "json" || base == "jsonb" {
        if let serde_json::Value::String(text) = value {
            return serde_json::from_str::<serde_json::Value>(text).map_err(|error| {
                RowUpdateError::BadRequest(
                    "invalid_json",
                    format!("Invalid JSON value: {error}"),
                )
            });
        }
    }
    Ok(value.clone())
}

fn build_update_maps(
    data: &serde_json::Map<String, serde_json::Value>,
    expected: Option<&serde_json::Value>,
    columns: &HashMap<String, String>,
    primary_keys: &[PrimaryKeyColumn],
) -> Result<
    (
        serde_json::Map<String, serde_json::Value>,
        Option<serde_json::Map<String, serde_json::Value>>,
    ),
    RowUpdateError,
> {
    if data.is_empty() {
        return Err(RowUpdateError::BadRequest(
            "no_columns",
            "No columns to update".to_string(),
        ));
    }
    let key_names: HashSet<&str> = primary_keys
        .iter()
        .map(|column| column.column_name.as_str())
        .collect();
    let mut update_map = serde_json::Map::new();
    for (name, value) in data {
        let safe_column = sanitize_identifier(name);
        if safe_column != *name || safe_column.is_empty() {
            return Err(RowUpdateError::BadRequest(
                "invalid_column",
                format!("Invalid column name: {name}"),
            ));
        }
        if key_names.contains(name.as_str()) {
            return Err(RowUpdateError::BadRequest(
                "primary_key_read_only",
                format!("Primary key column '{name}' cannot be changed through a row update"),
            ));
        }
        let Some(data_type) = columns.get(name) else {
            return Err(RowUpdateError::BadRequest(
                "unknown_column",
                format!("Column '{name}' does not exist in this table"),
            ));
        };
        update_map.insert(name.clone(), normalize_column_value(data_type, value)?);
    }

    let expected_map = match expected {
        None => None,
        Some(serde_json::Value::Object(raw)) => {
            let mut checked = serde_json::Map::new();
            for name in update_map.keys() {
                let Some(original) = raw.get(name) else {
                    return Err(RowUpdateError::BadRequest(
                        "expected_missing",
                        format!("Missing original value for edited column '{name}'"),
                    ));
                };
                let data_type = match columns.get(name) {
                    Some(value) => value.as_str(),
                    None => "",
                };
                checked.insert(name.clone(), normalize_column_value(data_type, original)?);
            }
            Some(checked)
        }
        Some(_) => {
            return Err(RowUpdateError::BadRequest(
                "invalid_expected",
                "expected must be a JSON object keyed by column name".to_string(),
            ))
        }
    };
    Ok((update_map, expected_map))
}

fn apply_row_update(
    conn: &mut diesel::PgConnection,
    table: &str,
    pk_value: &str,
    data: &serde_json::Map<String, serde_json::Value>,
    expected: Option<&serde_json::Value>,
) -> Result<(), RowUpdateError> {
    let primary_keys = primary_key_columns(conn, table)?;
    if primary_keys.is_empty() {
        return Err(RowUpdateError::BadRequest(
            "no_primary_key",
            "Table has no primary key".to_string(),
        ));
    }
    if primary_keys.len() != 1 {
        return Err(RowUpdateError::Conflict(
            "composite_key_unsupported",
            "This table has a composite primary key; row editing is refused because the editor cannot identify exactly one row safely.".to_string(),
        ));
    }
    let pk = &primary_keys[0];
    let pk_col = sanitize_identifier(&pk.column_name);
    if pk_col.is_empty() || pk_col != pk.column_name {
        return Err(RowUpdateError::BadRequest(
            "invalid_primary_key",
            "The table primary key cannot be addressed safely".to_string(),
        ));
    }
    let columns = table_column_types(conn, table)?;
    let (update_map, expected_map) = build_update_maps(data, expected, &columns, &primary_keys)?;
    let pk_type = pk.data_type.trim();
    if pk_type.is_empty() {
        return Err(RowUpdateError::Internal(
            "The table primary key type could not be resolved".to_string(),
        ));
    }

    // Lock the selected row inside the same transaction as the write. A
    // composite key was refused above; the single key predicate plus this lock
    // keeps a row edit from touching more than the reviewed record.
    let lock_sql = format!(
        "SELECT TRUE AS locked FROM {table} WHERE {pk_col} = CAST($1 AS text)::{pk_type} FOR UPDATE"
    );
    let locked: Option<LockedRow> = sql_query(lock_sql)
        .bind::<diesel::sql_types::Text, _>(pk_value)
        .get_result(conn)
        .optional()?;
    if !locked.is_some_and(|row| row.locked) {
        return Err(RowUpdateError::Conflict(
            "row_missing",
            "This row no longer exists. Refresh the table and try again.".to_string(),
        ));
    }

    if let Some(expected_map) = expected_map {
        let expected_text = serde_json::to_string(&serde_json::Value::Object(expected_map))
            .map_err(|error| RowUpdateError::Internal(format!("Encode row snapshot: {error}")))?;
        // Compare only the columns this editor is changing. Independent edits
        // to other columns are not overwritten and do not block this save.
        let predicates: Vec<String> = update_map
            .keys()
            .map(|name| format!("(r.{name} IS NOT DISTINCT FROM t.{name})"))
            .collect();
        let check_sql = format!(
            "SELECT ({}) AS matches \
             FROM {table} AS t \
             CROSS JOIN (SELECT * FROM jsonb_populate_record(NULL::{table}, CAST($1 AS text)::jsonb)) AS r \
             WHERE t.{pk_col} = CAST($2 AS text)::{pk_type}",
            predicates.join(" AND ")
        );
        let matched: Option<MatchRow> = sql_query(check_sql)
            .bind::<diesel::sql_types::Text, _>(expected_text)
            .bind::<diesel::sql_types::Text, _>(pk_value)
            .get_result(conn)
            .optional()?;
        match matched {
            None => {
                return Err(RowUpdateError::Conflict(
                    "row_missing",
                    "This row no longer exists. Refresh the table and try again.".to_string(),
                ))
            }
            Some(row) if !row.matches => {
                return Err(RowUpdateError::Conflict(
                    "stale_row",
                    "This row changed since you opened it. Refresh the row and review your draft before saving.".to_string(),
                ))
            }
            Some(_) => {}
        }
    }

    let data_text = serde_json::to_string(&serde_json::Value::Object(update_map.clone()))
        .map_err(|error| RowUpdateError::Internal(format!("Encode row values: {error}")))?;
    let set_clauses: Vec<String> = update_map
        .keys()
        .map(|name| format!("{name} = r.{name}"))
        .collect();
    let update_sql = format!(
        "UPDATE {table} AS t \
         SET {} \
         FROM (SELECT * FROM jsonb_populate_record(NULL::{table}, CAST($1 AS text)::jsonb)) AS r \
         WHERE t.{pk_col} = CAST($2 AS text)::{pk_type}",
        set_clauses.join(", ")
    );
    let affected = sql_query(update_sql)
        .bind::<diesel::sql_types::Text, _>(data_text)
        .bind::<diesel::sql_types::Text, _>(pk_value)
        .execute(conn)?;
    if affected == 0 {
        return Err(RowUpdateError::Conflict(
            "row_missing",
            "This row no longer exists. Refresh the table and try again.".to_string(),
        ));
    }
    if affected != 1 {
        return Err(RowUpdateError::Conflict(
            "ambiguous_row",
            "The edit matched more than one row and was rolled back. Refresh the table and try again.".to_string(),
        ));
    }
    Ok(())
}

pub async fn update_row(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Json(payload): Json<UpdateRowRequest>,
) -> Result<Json<ApiResult>, (StatusCode, Json<serde_json::Value>)> {
    require_database_admin(&headers)?;
    update_row_authorized(State(state), headers, Path(name), Json(payload)).await
}

/// Caller must already have enforced administrator authorization (chat
/// catalog admin-only verbs). HTTP routes use [`update_row`].
pub async fn update_row_authorized(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Json(payload): Json<UpdateRowRequest>,
) -> Result<Json<ApiResult>, (StatusCode, Json<serde_json::Value>)> {
    let bot_id = extract_bot_id(&headers)?;
    let safe_name = sanitize_identifier(&name);
    if safe_name != name {
        return Err(error_response("Invalid table name"));
    }
    let obj = payload
        .data
        .as_object()
        .ok_or_else(|| error_response("Request body must be a JSON object"))?;

    let mut conn = get_bot_conn_for_env(&state, bot_id, &headers)?;
    conn.transaction::<(), RowUpdateError, _>(|tx| {
        apply_row_update(
            tx,
            &safe_name,
            &payload.pk_value,
            obj,
            payload.expected.as_ref(),
        )
    })
    .map_err(RowUpdateError::into_http)?;

    Ok(Json(ApiResult {
        success: true,
        message: format!("Row updated in {safe_name}"),
    }))
}

pub async fn update_row_by_pk(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((name, id)): Path<(String, String)>,
    Json(payload): Json<UpdateCellRequest>,
) -> Result<Json<ApiResult>, (StatusCode, Json<serde_json::Value>)> {
    require_database_admin(&headers)?;
    update_row_by_pk_authorized(State(state), headers, Path((name, id)), Json(payload)).await
}

/// Caller must already have enforced administrator authorization. HTTP routes
/// use [`update_row_by_pk`].
pub async fn update_row_by_pk_authorized(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path((name, id)): Path<(String, String)>,
    Json(payload): Json<UpdateCellRequest>,
) -> Result<Json<ApiResult>, (StatusCode, Json<serde_json::Value>)> {
    let bot_id = extract_bot_id(&headers)?;
    let safe_name = sanitize_identifier(&name);
    if safe_name != name {
        return Err(error_response("Invalid table name"));
    }
    let column = sanitize_identifier(&payload.column);
    if column != payload.column || column.is_empty() {
        return Err(error_response("Invalid column name"));
    }
    let value = match payload.value {
        Some(value) => value,
        None => serde_json::Value::Null,
    };
    let mut data = serde_json::Map::new();
    data.insert(column.clone(), value);
    let expected = payload.expected.map(|mut expected| {
        if let serde_json::Value::Object(map) = &mut expected {
            map.entry(column).or_insert(serde_json::Value::Null);
        }
        expected
    });

    let mut conn = get_bot_conn_for_env(&state, bot_id, &headers)?;
    conn.transaction::<(), RowUpdateError, _>(|tx| {
        apply_row_update(tx, &safe_name, &id, &data, expected.as_ref())
    })
    .map_err(RowUpdateError::into_http)?;

    Ok(Json(ApiResult {
        success: true,
        message: format!("Row updated in {safe_name}"),
    }))
}

#[cfg(test)]
mod tests;

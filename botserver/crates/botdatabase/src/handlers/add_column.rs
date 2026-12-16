use super::*;

pub async fn add_column(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Json(payload): Json<AddColumnRequest>,
) -> Result<Json<ApiResult>, (StatusCode, Json<serde_json::Value>)> {
    let bot_id = extract_bot_id(&headers)?;
    let safe_name = sanitize_identifier(&name);
    if safe_name != name {
        return Err(error_response("Invalid table name"));
    }

    let col_name = sanitize_identifier(&payload.name);
    if col_name != payload.name || col_name.is_empty() {
        return Err(error_response("Invalid column name"));
    }

    // #2772 — type and default come straight from the request body and are
    // interpolated into DDL, so both must pass a strict allowlist first.
    let raw_type = payload
        .data_type
        .as_ref()
        .or(payload.col_type.as_ref())
        .ok_or_else(|| error_response("Missing column data type"))?;
    let data_type = validate_data_type(raw_type)?;
    let default = match payload.default.as_ref() {
        Some(d) => format!(" DEFAULT {}", validate_default(d)?),
        None => String::new(),
    };

    let mut conn = get_bot_conn_for_env(&state, bot_id, &headers)?;

    let nullable = payload
        .nullable
        .or_else(|| payload.not_null.map(|n| !n))
        .unwrap_or(true);
    let null_clause = if nullable { "" } else { " NOT NULL" };

    let sql = format!(
        "ALTER TABLE {safe_name} ADD COLUMN IF NOT EXISTS {col_name} {data_type}{null_clause}{default}",
    );

    diesel::sql_query(sql)
        .execute(&mut conn)
        .map_err(|e| internal_error(&format!("Add column failed: {e}")))?;

    Ok(Json(ApiResult {
        success: true,
        message: format!("Column {col_name} added to {safe_name}"),
    }))
}

pub async fn export_table_csv(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Result<axum::response::Response, (StatusCode, Json<serde_json::Value>)> {
    let bot_id = extract_bot_id(&headers)?;
    let safe_name = sanitize_identifier(&name);
    if safe_name != name {
        return Err(error_response("Invalid table name"));
    }

    let db_url = get_bot_database_url(&state, bot_id).await?;
    let query = format!("SELECT * FROM {safe_name}");

    let result = tokio::task::spawn_blocking(move || execute_via_postgres_sync(&db_url, &query))
        .await
        .map_err(|e| sanitized_error("botdatabase::export_table_csv::join", &e))
        .map_err(|e: (StatusCode, Json<serde_json::Value>)| e)?
        .map_err(|e| read_failure_response(&e))?;

    let (columns, rows) = result;

    let mut csv = String::new();
    csv.push_str(&columns.join(","));
    csv.push('\n');

    for row in rows {
        let fields: Vec<String> = columns
            .iter()
            .map(|col| {
                let value = row
                    .get(col)
                    .cloned()
                    .unwrap_or(serde_json::Value::Null);
                csv_escape(&value)
            })
            .collect();
        csv.push_str(&fields.join(","));
        csv.push('\n');
    }

    axum::response::Response::builder()
        .status(StatusCode::OK)
        .header("Content-Type", "text/csv")
        .header(
            "Content-Disposition",
            format!("attachment; filename=\"{safe_name}.csv\""),
        )
        .body(axum::body::Body::from(csv))
        .map_err(|e| internal_error(&format!("Export failed: {e}")))
}

pub(super) fn csv_escape(value: &serde_json::Value) -> String {
    let text = match value {
        serde_json::Value::Null => String::new(),
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        other => other.to_string(),
    };
    if text.contains(',') || text.contains('"') || text.contains('\n') || text.contains('\r') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

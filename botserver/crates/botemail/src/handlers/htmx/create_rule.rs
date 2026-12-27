use super::*;

/// Create one mail rule for the signed-in user.
///
/// #3891 — the New Rule dialog used to submit whatever was on screen, so a
/// whitespace-only "Sender contains" arrived as `condition: ""` and was stored
/// as an active rule. That rule then archived, starred or deleted every
/// message it saw. The dialog now blocks it; this handler repeats the check so
/// a direct POST cannot store a rule without a sender condition either.
pub async fn create_rule(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    axum::Json(payload): axum::Json<serde_json::Value>,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                axum::Json(serde_json::json!({ "success": false, "error": "Unauthorized" })),
            )
                .into_response();
        }
    };

    let mut name = payload
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let condition = payload
        .get("condition")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let action = payload
        .get("action")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    if condition.is_empty() {
        return rejection("condition", "Sender condition is required");
    }
    if !matches!(action.as_str(), "archive" | "star" | "delete") {
        return rejection("action", "Action must be archive, star or delete");
    }
    if name.is_empty() {
        name = "Unnamed Rule".to_string();
    }

    let pool = state.pool.clone();
    let default_bot = state.get_default_bot.clone();
    let response_name = name.clone();
    let insert_result = tokio::task::spawn_blocking(move || {
        let mut db_conn = pool
            .get()
            .map_err(|e| format!("DB connection error: {e}"))?;
        // Both ids are required by the workspace-scoped schema. Resolving them
        // from the active workspace keeps rule creation working on a fresh
        // tenant instead of failing the NOT NULL branch_id check.
        let (branch_id, bot_id) = crate::models::workspace_ids(&mut db_conn, &default_bot)?;
        diesel::sql_query("INSERT INTO email_rules (id, user_id, bot_id, branch_id, name, conditions_json, actions_json, is_active, priority, stop_processing, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW(), NOW())")
            .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .bind::<diesel::sql_types::Uuid, _>(bot_id)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
            .bind::<diesel::sql_types::Varchar, _>(&name)
            .bind::<diesel::sql_types::Text, _>(&condition)
            .bind::<diesel::sql_types::Text, _>(&action)
            .bind::<diesel::sql_types::Bool, _>(true)
            .bind::<diesel::sql_types::Integer, _>(0)
            .bind::<diesel::sql_types::Bool, _>(true)
            .execute(&mut db_conn)
            .map_err(|e| format!("Failed to insert rule: {e}"))
    })
    .await;

    match insert_result {
        Ok(Ok(_)) => {
            (
                StatusCode::OK,
                axum::Json(serde_json::json!({ "success": true, "name": response_name })),
            )
                .into_response()
        }
        Ok(Err(error)) => {
            warn!("Failed to create mail rule: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::Json(serde_json::json!({ "success": false, "error": "Database error" })),
            )
                .into_response()
        }
        Err(error) => {
            warn!("Failed to create mail rule task: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                axum::Json(serde_json::json!({ "success": false, "error": "Database error" })),
            )
                .into_response()
        }
    }
}

/// A field-specific refusal the dialog can point at. Keeping `field` lets the
/// client show its own localized reason under the control that failed.
fn rejection(field: &str, error: &str) -> axum::response::Response {
    (
        StatusCode::BAD_REQUEST,
        axum::Json(serde_json::json!({
            "success": false,
            "field": field,
            "error": error,
        })),
    )
        .into_response()
}

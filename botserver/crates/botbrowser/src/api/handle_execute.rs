use super::*;

pub async fn handle_execute(
    State(sessions): State<SessionMap>,
    Path(id): Path<String>,
    caller: SessionCaller,
    Json(payload): Json<ExecuteRequest>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, String)> {
    let session = get_session(&sessions, &id, &caller).await?;
    match session.execute(&payload.script).await {
        Ok(result) => Ok(Json(result)),
        Err(e) => Err(log_and_sanitize_tuple(
            &e,
            "botbrowser::api::handle_execute",
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        )),
    }
}
pub async fn handle_state(
    State(sessions): State<SessionMap>,
    Path(id): Path<String>,
    caller: SessionCaller,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, String)> {
    let session = get_session(&sessions, &id, &caller).await?;
    match session.extract_page_state().await {
        Ok(state) => {
            let value = serde_json::to_value(state).unwrap_or_else(|e| {
                log::warn!("Failed to serialize browser state: {e}");
                serde_json::Value::Null
            });
            Ok(Json(value))
        }
        Err(e) => Err(log_and_sanitize_tuple(
            &e,
            "botbrowser::api::handle_state",
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        )),
    }
}

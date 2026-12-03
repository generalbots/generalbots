use super::*;

pub async fn handle_click(
    State(sessions): State<SessionMap>,
    Path(id): Path<String>,
    caller: SessionCaller,
    Json(payload): Json<ClickRequest>,
) -> Result<Json<serde_json::Value>, (axum::http::StatusCode, String)> {
    let session = get_session(&sessions, &id, &caller).await?;

    // The VNC-like surface sends page coordinates because the user sees a
    // screenshot, not the DOM. Selector clicks stay supported for automation.
    if let (Some(x), Some(y)) = (payload.x, payload.y) {
        return match session.click_at(x, y).await {
            Ok(()) => Ok(Json(serde_json::json!({
                "status": "clicked",
                "x": x,
                "y": y
            }))),
            Err(e) => Err(log_and_sanitize_tuple(
                &e,
                "botbrowser::api::handle_click",
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            )),
        };
    }

    let selector = payload.selector.ok_or_else(|| {
        (
            axum::http::StatusCode::BAD_REQUEST,
            "click requires a selector or x/y coordinates".to_string(),
        )
    })?;
    match session.click(&selector).await {
        Ok(state) => {
            let value = serde_json::to_value(state).unwrap_or_else(|e| {
                log::warn!("Failed to serialize click state: {e}");
                serde_json::Value::Null
            });
            Ok(Json(value))
        }
        Err(e) => Err(log_and_sanitize_tuple(
            &e,
            "botbrowser::api::handle_click",
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        )),
    }
}

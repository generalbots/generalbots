use super::*;

/// #3515 — the focused case pane posts replies through the UI route so the
/// server answers with the re-rendered case, not with raw comment JSON.
/// `is_internal` is accepted as a string because htmx's json-enc serialises
/// form fields as strings.
#[derive(Debug, serde::Deserialize)]
pub struct UiReplyForm {
    pub content: String,
    pub is_internal: Option<serde_json::Value>,
    pub author_name: Option<String>,
    pub client_request_id: Option<String>,
    pub attachments: Option<serde_json::Value>,
}

fn internal_flag(raw: &Option<serde_json::Value>) -> bool {
    match raw {
        Some(serde_json::Value::Bool(value)) => *value,
        Some(serde_json::Value::String(value)) => {
            matches!(value.as_str(), "true" | "1" | "on" | "yes")
        }
        Some(serde_json::Value::Number(value)) => value.as_i64().unwrap_or(0) != 0,
        _ => false,
    }
}

pub(super) async fn handle_ticket_reply(
    State(state): State<Arc<TicketsState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    axum::Json(form): axum::Json<UiReplyForm>,
) -> axum::response::Response {
    let content = form.content.trim().to_string();
    if content.is_empty() {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            "Comment cannot be empty",
        )
            .into_response();
    }

    let request = crate::CreateCommentRequest {
        content,
        is_internal: Some(internal_flag(&form.is_internal)),
        author_name: form.author_name,
        author_email: None,
        client_request_id: form.client_request_id,
        attachments: form.attachments,
    };

    match crate::add_comment(
        State(state.clone()),
        headers.clone(),
        Path(id),
        axum::Json(request),
    )
    .await
    {
        Ok(_) => handle_ticket_detail(State(state), headers, Path(id))
            .await
            .into_response(),
        Err((status, message)) => (status, message).into_response(),
    }
}

use regex::Regex;
use serde_json::{json, Value};

pub struct CommentRequestFixture {
    pub url: String,
    pub method: String,
    pub credentials: String,
    pub content_type: String,
    pub body: Value,
}

pub fn model_comment_request(
    ticket_id: &str,
    content: &str,
    internal: bool,
    author: Option<&str>,
) -> CommentRequestFixture {
    let author_name = match author {
        Some(value) if !value.is_empty() => value,
        _ => "User",
    };
    CommentRequestFixture {
        url: format!("/api/tickets/{ticket_id}/comments"),
        method: "POST".to_string(),
        credentials: "same-origin".to_string(),
        content_type: "application/json".to_string(),
        body: json!({
            "content": content,
            "is_internal": internal,
            "author_name": author_name,
        }),
    }
}

pub fn model_status_from_url(url: &str) -> Option<(String, String)> {
    let regex = Regex::new(r"^/api/tickets/([^/?#]+)/(resolve|close|reopen)$").ok()?;
    let captures = regex.captures(url)?;
    let id = captures.get(1)?.as_str().to_string();
    let action = captures.get(2)?.as_str().to_string();
    Some((id, action))
}

pub fn model_status_request_succeeded(
    successful: Option<bool>,
    failed: bool,
    xhr_status: Option<u16>,
) -> bool {
    if successful == Some(true) {
        return true;
    }
    if successful == Some(false) || failed {
        return false;
    }
    matches!(xhr_status, Some(status) if (200..400).contains(&status))
}

pub fn model_status_focus_selector(id: &str, action: &str, in_pane: bool) -> String {
    if in_pane {
        format!("#ticket-detail [hx-put=\"/api/tickets/{id}/{action}\"]")
    } else {
        format!(".ticket-card[data-id=\"{id}\"] [hx-put=\"/api/tickets/{id}/{action}\"]")
    }
}

pub fn model_swap_owns_focus(pending_focus: Option<&str>, target_id: &str) -> bool {
    let Some(pending) = pending_focus else {
        return false;
    };
    if target_id == "ticket-detail" {
        return pending.starts_with("#ticket-detail");
    }
    if target_id == "tickets-list-body" {
        return pending.starts_with(".ticket-card");
    }
    false
}

use super::*;

/// Escape the search term and every stored email field before they reach the
/// result fragment (follow-up to #3625). Senders and subjects come from
/// external mail and are fully attacker-controlled.
fn html_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub async fn search_emails_htmx(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let query = params.get("q").map(|s| s.as_str()).unwrap_or("");
    if query.is_empty() {
        return axum::response::Html(r#"<div class="empty-state"><p>Enter a search term to find emails</p></div>"#.to_string());
    }

    let search_term = format!("%{}%", query.to_lowercase());

    let mut conn = match state.pool.get() {
        Ok(c) => c,
        Err(_) => return axum::response::Html(r#"<div class="empty-state error"><p>Database connection error</p></div>"#.to_string()),
    };

    use crate::models::EmailSearchRow;
    let results: Vec<EmailSearchRow> = match diesel::sql_query(
        "SELECT id, subject, from_address, to_addresses, body_text, received_at FROM emails WHERE LOWER(subject) LIKE $1 OR LOWER(from_address) LIKE $1 OR LOWER(body_text) LIKE $1 ORDER BY received_at DESC LIMIT 50"
    )
        .bind::<diesel::sql_types::Text, _>(&search_term)
        .load::<EmailSearchRow>(&mut conn)
    {
        Ok(r) => r,
        Err(e) => { warn!("Email search query failed: {}", e); Vec::new() }
    };

    if results.is_empty() {
        return axum::response::Html(format!(r#"<div class="empty-state"><svg width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5"><circle cx="11" cy="11" r="8"></circle><path d="m21 21-4.35-4.35"></path></svg><h3>No results for "{}"</h3><p>Try different keywords or check your spelling.</p></div>"#, html_escape(query)));
    }

    let mut html = String::from(r#"<div class="search-results">"#);
    use std::fmt::Write;
    if let Err(e) = write!(html, r#"<div class="result-stats">Found {} results for "{}"</div>"#, results.len(), html_escape(query)) {
        log::warn!("Failed to render email search stats: {e}");
    }
    for row in results {
        let preview: String = row.body_text.as_deref().unwrap_or("").chars().take(100).collect();
        let formatted_date = row.received_at.format("%b %d, %Y").to_string();
        if let Err(e) = write!(html, r##"<div class="email-item" hx-get="/api/ui/email/content/{}" hx-target="#email-content" hx-swap="innerHTML"><div class="email-sender">{}</div><div class="email-subject">{}</div><div class="email-preview">{}</div><div class="email-date">{}</div></div>"##, row.id, html_escape(&row.from_address), html_escape(&row.subject), html_escape(&preview), formatted_date) {
            log::warn!("Failed to render email search result row: {e}");
        }
    }
    html.push_str("</div>");
    axum::response::Html(html)
}
/// #3888 — the automatic reply is written to `email_auto_responders`; the
/// unique row is `(user_id, bot_id, responder_type)`. The statement returns the
/// stored row so the handler can only acknowledge what the database committed.
const AUTO_RESPONDER_UPSERT: &str = "\
INSERT INTO email_auto_responders \
(user_id, bot_id, branch_id, responder_type, subject, body_html, body_plain, \
 start_date, end_date, send_to_internal_only, is_active, created_at, updated_at) \
VALUES ($1, $2, $3, 'out_of_office', $4, $5, $5, $6, $7, $8, $9, NOW(), NOW()) \
ON CONFLICT (user_id, bot_id, responder_type) DO UPDATE SET \
branch_id = EXCLUDED.branch_id, \
subject = EXCLUDED.subject, \
body_html = EXCLUDED.body_html, \
body_plain = EXCLUDED.body_plain, \
start_date = EXCLUDED.start_date, \
end_date = EXCLUDED.end_date, \
send_to_internal_only = EXCLUDED.send_to_internal_only, \
is_active = EXCLUDED.is_active, \
updated_at = NOW() \
RETURNING is_active, subject, body_html, start_date, end_date, send_to_internal_only";

const DEFAULT_RESPONDER_SUBJECT: &str = "Out of Office";

#[derive(Debug, Clone)]
struct AutoResponderInput {
    enabled: bool,
    subject: String,
    body: String,
    start_date: Option<chrono::DateTime<chrono::Utc>>,
    end_date: Option<chrono::DateTime<chrono::Utc>>,
    internal_only: bool,
}

#[derive(Debug, Clone)]
struct PersistedResponder {
    is_active: bool,
    subject: String,
    body_html: String,
    start_date: Option<chrono::DateTime<chrono::Utc>>,
    end_date: Option<chrono::DateTime<chrono::Utc>>,
    internal_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AutoResponderError {
    InvalidDate,
    EndBeforeStart,
    MissingBody,
}

impl AutoResponderError {
    fn code(self) -> &'static str {
        match self {
            Self::InvalidDate => "auto-responder-invalid-date",
            Self::EndBeforeStart => "auto-responder-end-before-start",
            Self::MissingBody => "auto-responder-missing-body",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Self::InvalidDate => "Enter a valid start and end date.",
            Self::EndBeforeStart => "Choose an end date after the start date.",
            Self::MissingBody => "Write the reply people will receive.",
        }
    }
}

fn checkbox(form: &std::collections::HashMap<String, String>, name: &str) -> bool {
    matches!(
        form.get(name).map(|value| value.trim()),
        Some("on" | "true" | "1")
    )
}

fn parse_optional_date(
    raw: Option<&String>,
) -> Result<Option<chrono::DateTime<chrono::Utc>>, AutoResponderError> {
    let Some(value) = raw.map(|value| value.trim()).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    use chrono::{NaiveDateTime, TimeZone, Utc};
    NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M")
        .or_else(|_| NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S"))
        .map(|naive| Some(Utc.from_utc_datetime(&naive)))
        .map_err(|_| AutoResponderError::InvalidDate)
}

/// Validation mirrors #3889: an enabled reply needs a message and either both
/// dates or neither, and the end must follow the start. A disabled reply may
/// keep an expired schedule so turning it off always succeeds.
fn parse_auto_responder(
    form: &std::collections::HashMap<String, String>,
) -> Result<AutoResponderInput, AutoResponderError> {
    let enabled = checkbox(form, "enabled");
    let start_date = parse_optional_date(form.get("start_date"))?;
    let end_date = parse_optional_date(form.get("end_date"))?;
    if enabled {
        if start_date.is_some() != end_date.is_some() {
            return Err(AutoResponderError::InvalidDate);
        }
        if let (Some(start), Some(end)) = (start_date.as_ref(), end_date.as_ref()) {
            if end <= start {
                return Err(AutoResponderError::EndBeforeStart);
            }
        }
        if form
            .get("body")
            .map(|body| body.trim().is_empty())
            .unwrap_or(true)
        {
            return Err(AutoResponderError::MissingBody);
        }
    }
    let subject = form
        .get("subject")
        .map(|subject| subject.trim())
        .filter(|subject| !subject.is_empty())
        .unwrap_or(DEFAULT_RESPONDER_SUBJECT)
        .to_string();
    let body = form.get("body").cloned().unwrap_or_default();
    Ok(AutoResponderInput {
        enabled,
        subject,
        body,
        start_date,
        end_date,
        internal_only: checkbox(form, "internal_only"),
    })
}

fn responder_json(row: &PersistedResponder) -> serde_json::Value {
    serde_json::json!({
        "enabled": row.is_active,
        "subject": row.subject,
        "body": row.body_html,
        "start_date": row.start_date.as_ref().map(|date| date.to_rfc3339()),
        "end_date": row.end_date.as_ref().map(|date| date.to_rfc3339()),
        "internal_only": row.internal_only,
    })
}

fn not_persisted(
    status: StatusCode,
    code: &'static str,
    message: &'static str,
) -> (StatusCode, axum::Json<serde_json::Value>) {
    (
        status,
        axum::Json(serde_json::json!({
            "success": false,
            "persisted": false,
            "error_code": code,
            "error": message,
        })),
    )
}

/// The one place that decides whether a save may be announced. `Ok(None)` and
/// an error both mean the row was not committed, so the client keeps its
/// values and shows a localized retry message.
fn acknowledge(
    result: Result<Option<PersistedResponder>, String>,
) -> (StatusCode, axum::Json<serde_json::Value>) {
    match result {
        Ok(Some(row)) => (
            StatusCode::OK,
            axum::Json(serde_json::json!({
                "success": true,
                "persisted": true,
                "responder": responder_json(&row),
            })),
        ),
        Ok(None) => not_persisted(
            StatusCode::INTERNAL_SERVER_ERROR,
            "auto-responder-not-persisted",
            "The automatic reply was not saved.",
        ),
        Err(error) => {
            warn!("Failed to persist auto-responder: {error}");
            not_persisted(
                StatusCode::SERVICE_UNAVAILABLE,
                "auto-responder-not-persisted",
                "The automatic reply could not be saved.",
            )
        }
    }
}

#[derive(Debug, diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct ResponderRow {
    #[diesel(sql_type = diesel::sql_types::Bool)]
    is_active: bool,
    #[diesel(sql_type = diesel::sql_types::Text)]
    subject: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    body_html: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    start_date: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    end_date: Option<chrono::DateTime<chrono::Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Bool>)]
    send_to_internal_only: Option<bool>,
}

pub async fn save_auto_responder(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    axum::Form(form): axum::Form<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let user_id = match extract_user_from_session(&headers) {
        Ok(user_id) => user_id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                axum::Json(serde_json::json!({
                    "success": false,
                    "persisted": false,
                    "error_code": "unauthorized",
                    "error": "Please sign in.",
                })),
            )
                .into_response();
        }
    };
    let input = match parse_auto_responder(&form) {
        Ok(input) => input,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                axum::Json(serde_json::json!({
                    "success": false,
                    "persisted": false,
                    "error_code": error.code(),
                    "error": error.message(),
                })),
            )
                .into_response();
        }
    };
    let pool = state.pool.clone();
    let default_bot = state.get_default_bot.clone();
    let write = tokio::task::spawn_blocking(
        move || -> Result<Option<PersistedResponder>, String> {
            use crate::models::workspace_ids;
            let mut db_conn = pool
                .get()
                .map_err(|error| format!("DB connection error: {error}"))?;
            let (branch_id, bot_id) = workspace_ids(&mut db_conn, &default_bot)?;
            let row = match diesel::sql_query(AUTO_RESPONDER_UPSERT)
                .bind::<diesel::sql_types::Uuid, _>(user_id)
                .bind::<diesel::sql_types::Uuid, _>(bot_id)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .bind::<diesel::sql_types::Text, _>(&input.subject)
                .bind::<diesel::sql_types::Text, _>(&input.body)
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(
                    input.start_date,
                )
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(
                    input.end_date,
                )
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Bool>, _>(Some(
                    input.internal_only,
                ))
                .bind::<diesel::sql_types::Bool, _>(input.enabled)
                .get_result::<ResponderRow>(&mut db_conn)
            {
                Ok(row) => Some(row),
                Err(diesel::result::Error::NotFound) => None,
                Err(error) => {
                    return Err(format!("Failed to persist auto-responder: {error}"));
                }
            };
            Ok(row.map(|row| PersistedResponder {
                is_active: row.is_active,
                subject: row.subject,
                body_html: row.body_html,
                start_date: row.start_date,
                end_date: row.end_date,
                internal_only: row.send_to_internal_only.unwrap_or(false),
            }))
        },
    )
    .await;
    let result = match write {
        Ok(result) => result,
        Err(error) => Err(format!("auto-responder task failed: {error}")),
    };
    acknowledge(result).into_response()
}

#[cfg(test)]
mod auto_responder_tests;

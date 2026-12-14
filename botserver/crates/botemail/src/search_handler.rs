use axum::{extract::State, response::IntoResponse};
use diesel::prelude::*;
use std::sync::Arc;

use crate::models::{extract_user_from_session, AppState, EmailAccountBasicRow, EmailMessageRow};
use crate::search_query::{
    build_search_sql, parse_bool_filter, parse_cursor, parse_date_filter, parse_limit,
    validate_folder, SearchCursor,
};

/// Renders one search result row. The row says it is a single message, not a
/// conversation, so Archive can label the scope correctly (#3481).
fn render_search_row(
    msg: &EmailMessageRow,
    account_map: &std::collections::HashMap<uuid::Uuid, String>,
) -> String {
    let acct_email = account_map
        .get(&msg.account_id)
        .map(String::as_str)
        .unwrap_or("?");
    let preview: String = msg.body_text.as_deref().unwrap_or("").chars().take(120).collect();
    let date = msg.received_at.format("%b %d, %Y %H:%M").to_string();
    let attach = if msg.has_attachments {
        r#" <span title="Has attachments">&#128206;</span>"#
    } else {
        ""
    };

    let from = botsecurity_core::validation::sanitize_html(&msg.from_address);
    let acct = botsecurity_core::validation::sanitize_html(acct_email);
    let subj = botsecurity_core::validation::sanitize_html(&msg.subject);
    let preview = botsecurity_core::validation::sanitize_html(&preview);
    format!(
        r##"<div class="mail-item mail-item-single" data-account-id="{aid}" data-message-id="{id}" data-scope="message" tabindex="0" \
            hx-get="/api/ui/email/content/{id}?account_id={aid}" \
            hx-target="#mail-content" hx-swap="innerHTML">\
            <div class="mail-header"><span class="mail-from">{from}</span>\
            <span class="text-sm text-gray">{acct}</span>\
            <span class="text-sm text-gray">{date}</span>{attach}</div>\
            <div class="mail-subject">{subj}</div>\
            <div class="mail-preview">{preview}</div></div>"##,
        aid = msg.account_id,
        id = msg.id,
        date = botsecurity_core::validation::sanitize_html(&date),
        attach = attach,
    )
}

/// Only the number of rows loaded is known, never a total. #3746 — do not
/// present a page length as the total result count.
fn render_result_stats(loaded: usize, query: &str) -> String {
    if query.trim().is_empty() {
        return format!(
            r#"<div class="result-stats" data-loaded="{loaded}" data-i18n="mail-search-loaded-count" data-i18n-params='{{"count":{loaded}}}'>{loaded} loaded</div>"#
        );
    }
    let safe_query = botsecurity_core::validation::sanitize_html(query);
    format!(
        r#"<div class="result-stats" data-loaded="{loaded}" data-i18n="mail-search-loaded" data-i18n-params='{{"count":{loaded},"query":"{safe_query}"}}'>{loaded} loaded for &quot;{safe_query}&quot;</div>"#
    )
}

fn render_more_button(cursor: SearchCursor) -> String {
    let encoded = botsecurity_core::validation::sanitize_html(&cursor.encode());
    format!(
        r#"<div class="search-more-wrap"><button type="button" class="btn-secondary search-more" data-search-more data-cursor="{encoded}" data-i18n="mail-search-load-more">Load more</button></div>"#
    )
}

pub async fn search_emails(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Result<axum::response::Html<String>, SearchError> {
    let query = params.get("q").cloned().unwrap_or_else(String::new);
    let account_filter = params.get("account").cloned();
    let folder_filter = validate_folder(params.get("folder").map(String::as_str));
    let date_from_filter = parse_date_filter(params.get("date_from").map(String::as_str));
    let date_to_filter = parse_date_filter(params.get("date_to").map(String::as_str));
    let from_filter = params
        .get("from")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let has_attachment = parse_bool_filter(params.get("has_attachment").map(String::as_str));
    let unread_only = parse_bool_filter(params.get("unread_only").map(String::as_str));
    let limit = parse_limit(params.get("limit").map(String::as_str));
    let cursor = parse_cursor(params.get("cursor").map(String::as_str));
    let is_continuation = cursor.is_some();

    // #3466/#3746 — the chips are useful on their own; only a search with no
    // text and no filter asks for a term. Sender and cursor count as filters.
    let has_filter = account_filter.is_some()
        || folder_filter.is_some()
        || date_from_filter.is_some()
        || date_to_filter.is_some()
        || from_filter.is_some()
        || has_attachment == Some(true)
        || unread_only == Some(true)
        || is_continuation;
    if query.trim().is_empty() && !has_filter {
        return Ok(axum::response::Html(
            r#"<div class="empty-state" role="status"><p data-i18n="mail-list-empty-search-title">No messages match this search</p><p data-i18n="mail-list-empty-search-desc">Clear a filter or try another sender, date or attachment.</p></div>"#.into(),
        ));
    }

    let user_id = extract_user_from_session(&headers)
        .map_err(|_| SearchError("Authentication required".into()))?;

    let cursor_at = cursor.map(|value| value.received_at);
    let cursor_id = cursor.map(|value| value.id);
    let from_pattern = from_filter.as_ref().map(|value| format!("%{}%", value.to_lowercase()));
    let pool = state.pool.clone();
    let query_clone = query.clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut db = pool.get().map_err(|e| format!("DB pool error: {e}"))?;

        let accounts: Vec<EmailAccountBasicRow> =
            diesel::sql_query(crate::models::ACTIVE_ACCOUNT_SELECT)
                .bind::<diesel::sql_types::Uuid, _>(user_id)
                .load(&mut db)
                .map_err(|e| format!("Accounts query failed: {e}"))?;

        let account_map: std::collections::HashMap<uuid::Uuid, String> = accounts
            .iter()
            .map(|a| (a.id, a.email.clone()))
            .collect();

        let mut acc_ids: Vec<uuid::Uuid> = accounts.iter().map(|a| a.id).collect();

        if let Some(ref acc_str) = account_filter {
            if let Ok(acc_id) = uuid::Uuid::parse_str(acc_str) {
                acc_ids.retain(|id| *id == acc_id);
            }
        }

        let search_pat = format!("%{}%", query_clone.to_lowercase());
        let sql = build_search_sql(has_attachment.unwrap_or(false), unread_only.unwrap_or(false));

        let messages: Vec<EmailMessageRow> = diesel::sql_query(&sql)
            .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&acc_ids)
            .bind::<diesel::sql_types::Text, _>(&search_pat)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
                folder_filter.as_deref(),
            )
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(date_from_filter)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(date_to_filter)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(cursor_at)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(cursor_id)
            .bind::<diesel::sql_types::BigInt, _>(limit + 1)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
                from_pattern.as_deref(),
            )
            .load(&mut db)
            .map_err(|e| format!("Search query failed: {e}"))?;

        Ok::<_, String>((messages, account_map))
    })
    .await;

    let (mut messages, account_map) = result
        .map_err(|e| SearchError(format!("Task error: {e}")))?
        .map_err(SearchError)?;

    // Fetch one extra row to know whether another page exists without
    // presenting a guessed total (#3746).
    let has_more = messages.len() > limit as usize;
    if has_more {
        messages.truncate(limit as usize);
    }

    if messages.is_empty() {
        if is_continuation {
            return Ok(axum::response::Html(String::new()));
        }
        let escaped_query = botsecurity_core::validation::sanitize_html(&query);
        return Ok(axum::response::Html(format!(
            r#"<div class="empty-state" role="status"><h3 data-i18n="mail-list-empty-search-title">No messages match this search</h3><p data-i18n="mail-list-empty-search-desc">Clear a filter or try another sender, date or attachment.</p><p class="search-query">&quot;{escaped_query}&quot;</p></div>"#,
        )));
    }

    let mut html = String::new();
    if !is_continuation {
        html.push_str(r#"<div class="search-results">"#);
        html.push_str(&render_result_stats(messages.len(), &query));
    }
    for msg in &messages {
        html.push_str(&render_search_row(msg, &account_map));
    }
    if has_more {
        if let Some(last) = messages.last() {
            html.push_str(&render_more_button(SearchCursor {
                received_at: last.received_at,
                id: last.id,
            }));
        }
    }
    if !is_continuation {
        html.push_str("</div>");
    }

    Ok(axum::response::Html(html))
}

pub struct SearchError(pub String);

impl IntoResponse for SearchError {
    fn into_response(self) -> axum::response::Response {
        (axum::http::StatusCode::INTERNAL_SERVER_ERROR, self.0).into_response()
    }
}

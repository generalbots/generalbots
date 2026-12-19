//! HTMX adapter for `/cloud/partials/bots/*` (#4232).
//!
//! Parses the form, applies the existing cookie/header CSRF check for browser
//! writes, rebuilds an authenticated header set for cookie sessions, and calls
//! the same service used by `/api/cloud/bots`.

use super::render::{
    render_error, render_not_found, render_sheet, render_status, DraftFields,
};
use super::service::accept_bot_creation;
use super::storage::OcBotStorage;
use super::types::{BotCreateError, BotCreateRequest, BotCreation, CreateBotResponse};
use super::{get_creation, load_creation_context};
use crate::SaasService;
use axum::extract::{Form, Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::Utc;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct BotCreateForm {
    pub creation_id: String,
    pub bot_name: String,
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub workspace_id: Option<String>,
    #[serde(default)]
    pub retry: Option<String>,
}

fn cookie_value(headers: &HeaderMap, name: &str) -> Option<String> {
    let cookie = headers.get(header::COOKIE)?.to_str().ok()?;
    for part in cookie.split(';') {
        let trimmed = part.trim();
        if let Some((key, value)) = trimmed.split_once('=') {
            if key.trim() == name && !value.trim().is_empty() {
                return Some(value.trim().to_string());
            }
        }
    }
    None
}

fn authenticated_headers(headers: &HeaderMap) -> HeaderMap {
    let mut out = headers.clone();
    let has_bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("Bearer "));
    if !has_bearer {
        if let Some(token) = cookie_value(headers, "gb-access-token") {
            if let Ok(value) = format!("Bearer {token}").parse::<axum::http::HeaderValue>() {
                out.insert(header::AUTHORIZATION, value);
            }
        }
    }
    out
}

fn csrf_valid(headers: &HeaderMap) -> bool {
    let Some(cookie) = cookie_value(headers, "csrf_token") else {
        return false;
    };
    let Some(header_value) = headers
        .get("x-csrf-token")
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    !header_value.trim().is_empty()
        && botsecurity::constant_time::eq_str(header_value.trim(), cookie.trim())
}

fn same_origin_or_absent(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|value| value.to_str().ok()) else {
        return true;
    };
    let Ok(parsed) = url::Url::parse(origin) else {
        return false;
    };
    let Some(origin_host) = parsed.host_str() else {
        return false;
    };
    let Some(host_header) = headers.get(header::HOST).and_then(|value| value.to_str().ok()) else {
        return false;
    };
    let host_name = host_header.split(':').next().unwrap_or(host_header);
    origin_host.eq_ignore_ascii_case(host_name)
}

fn html_response(status: StatusCode, html: String) -> Response {
    let mut response = (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        html,
    )
        .into_response();
    *response.status_mut() = status;
    response
}

fn error_response(error: BotCreateError, draft: DraftFields) -> Response {
    let status = error.status();
    let html = render_error(&error, &draft);
    html_response(status, html)
}

fn from_response(response: &CreateBotResponse) -> BotCreation {
    BotCreation {
        creation_id: response.creation_id,
        status: response.status.clone(),
        bot_id: response.bot_id,
        bot_name: response.bot_name.clone(),
        bot_slug: response.bot_slug.clone(),
        workspace_id: response.workspace_id,
        workspace_name: response.workspace_name.clone(),
        template: response.template.clone(),
        error_code: None,
        reserved_slot: true,
        retryable: response.retryable,
        open_url: response.open_url.clone(),
        created_at: Utc::now(),
        ready_at: None,
    }
}

fn storage_for(service: &Arc<SaasService>) -> Arc<dyn super::storage::BotStorage> {
    Arc::new(OcBotStorage::new(service.config.clone()))
}

/// `GET /cloud/partials/bots/new`
pub async fn bots_new_partial(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Response {
    let auth_headers = authenticated_headers(&headers);
    match load_creation_context(&service, &auth_headers).await {
        Ok(context) => html_response(StatusCode::OK, render_sheet(&context)),
        Err(error) => {
            let status = error.status();
            let html = format!(
                "<div class=\"bot-create-error\" role=\"alert\">{}</div>",
                super::render::escape_html(&error.message())
            );
            html_response(status, html)
        }
    }
}

/// `POST /cloud/partials/bots/create`
pub async fn bots_create_partial(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Form(form): Form<BotCreateForm>,
) -> Response {
    let workspace_id = form
        .workspace_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|value| Uuid::parse_str(value).ok());
    let draft = DraftFields {
        creation_id: Uuid::parse_str(form.creation_id.trim()).ok(),
        bot_name: form.bot_name.clone(),
        template: form.template.clone().unwrap_or_default(),
        workspace_id,
    };
    if !same_origin_or_absent(&headers) {
        return html_response(
            StatusCode::FORBIDDEN,
            "<p role=\"alert\">Cross-origin form submission refused.</p>".to_string(),
        );
    }
    if !csrf_valid(&headers) {
        return html_response(
            StatusCode::FORBIDDEN,
            "<p role=\"alert\">The request could not be verified. Reload the page and try again.</p>"
                .to_string(),
        );
    }
    let Ok(creation_id) = Uuid::parse_str(form.creation_id.trim()) else {
        return error_response(BotCreateError::InvalidCreationId, draft);
    };
    let auth_headers = authenticated_headers(&headers);
    let request = BotCreateRequest {
        creation_id,
        bot_name: form.bot_name,
        template: form.template,
        workspace_id,
        retry: matches!(
            form.retry.as_deref().map(str::trim),
            Some("1") | Some("true") | Some("on")
        ),
    };
    let storage = storage_for(&service);
    match accept_bot_creation(&service, storage, &auth_headers, request).await {
        Ok(outcome) => {
            let creation = from_response(&outcome.response);
            html_response(outcome.status, render_status(&creation))
        }
        Err(error) => error_response(error, draft),
    }
}

/// `GET /cloud/partials/bots/status/:creation_id`
pub async fn bot_status_partial(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(creation_id): Path<Uuid>,
) -> Response {
    let auth_headers = authenticated_headers(&headers);
    let storage = storage_for(&service);
    match get_creation(&service, storage, &auth_headers, creation_id).await {
        Ok(creation) => html_response(StatusCode::OK, render_status(&creation)),
        Err(BotCreateError::NotFound) => {
            html_response(StatusCode::NOT_FOUND, render_not_found())
        }
        Err(error) => error_response(error, DraftFields::default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_bearer_is_adapted_only_when_no_authorization_header_exists() {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, "gb-access-token=abc.def.ghi; other=1".parse().unwrap());
        let adapted = authenticated_headers(&headers);
        assert_eq!(
            adapted
                .get(header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok()),
            Some("Bearer abc.def.ghi")
        );
    }

    #[test]
    fn csrf_requires_matching_cookie_and_header() {
        let mut headers = HeaderMap::new();
        headers.insert(header::COOKIE, "csrf_token=token-1".parse().unwrap());
        headers.insert("x-csrf-token", "token-1".parse().unwrap());
        assert!(csrf_valid(&headers));
        headers.insert("x-csrf-token", "token-2".parse().unwrap());
        assert!(!csrf_valid(&headers));
    }

    #[test]
    fn cross_origin_posts_are_refused() {
        let mut headers = HeaderMap::new();
        headers.insert(header::HOST, "cloud.generalbots.org".parse().unwrap());
        headers.insert(header::ORIGIN, "https://evil.example".parse().unwrap());
        assert!(!same_origin_or_absent(&headers));
        headers.insert(header::ORIGIN, "https://cloud.generalbots.org".parse().unwrap());
        assert!(same_origin_or_absent(&headers));
    }
}

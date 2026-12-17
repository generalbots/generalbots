//! #4442 — public vacancy permalink, careers index and sitemap.
//!
//! Every public lookup resolves the tenant from the published vacancy row;
//! no caller-supplied branch, HR session or private record is consulted.

use std::collections::HashMap;

use axum::body::Body;
use axum::extract::{Path, Query};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use botcore::i18n::{locale_from_headers, Locale};
use chrono::Utc;
use uuid::Uuid;

use crate::db;
use crate::recruitment_public_html as html;
use crate::recruitment_store::{self as store, VacancyRow};
use crate::storage::ensure_schema_sync;

fn sanitized_host(raw: &str) -> Option<String> {
    let host = raw.split(',').next()?.trim();
    if host.is_empty() || host.len() > 255 {
        return None;
    }
    if host.chars().all(|character| {
        character.is_ascii_alphanumeric()
            || matches!(character, '.' | '-' | ':' | '[' | ']')
    }) {
        Some(host.to_string())
    } else {
        None
    }
}

fn public_base_url(headers: &HeaderMap) -> String {
    for variable in ["GB_PUBLIC_URL", "PUBLIC_SITE_URL"] {
        if let Ok(value) = std::env::var(variable) {
            let trimmed = value.trim().trim_end_matches('/');
            if trimmed.len() <= 2048
                && (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
            {
                return trimmed.to_string();
            }
        }
    }
    let scheme = match headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
        .map(|value| value.trim().to_ascii_lowercase())
    {
        Some(value) if value == "https" => "https",
        Some(value) if value == "http" => "http",
        _ => "http",
    };
    let host = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(header::HOST))
        .and_then(|value| value.to_str().ok())
        .and_then(sanitized_host);
    match host {
        Some(host) => format!("{scheme}://{host}"),
        None => String::new(),
    }
}

pub(crate) fn canonical_url(headers: &HeaderMap, path: &str) -> String {
    let base = public_base_url(headers);
    if base.is_empty() {
        path.to_string()
    } else {
        format!("{base}{path}")
    }
}

pub(crate) fn html_response(
    status: StatusCode,
    body: String,
    noindex: bool,
    cache_control: &'static str,
) -> Response {
    let mut response = (status, Html(body)).into_response();
    let headers = response.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static(cache_control),
    );
    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    if noindex {
        headers.insert(
            HeaderName::from_static("x-robots-tag"),
            HeaderValue::from_static("noindex, nofollow"),
        );
    }
    response
}

pub(crate) fn redirect(location: String) -> Response {
    let mut response = StatusCode::SEE_OTHER.into_response();
    let headers = response.headers_mut();
    if let Ok(value) = HeaderValue::from_str(&location) {
        headers.insert(header::LOCATION, value);
    }
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

pub(crate) fn message_page(
    status: StatusCode,
    locale: &Locale,
    title_key: &str,
    title_fallback: &str,
    message_key: &str,
    message_fallback: &str,
) -> Response {
    let title = html::text(locale, title_key, title_fallback);
    let message = html::text(locale, message_key, message_fallback);
    html_response(
        status,
        html::render_message_page(&title, &message, locale),
        true,
        "no-store",
    )
}

pub(crate) fn not_found(locale: &Locale) -> Response {
    message_page(
        StatusCode::NOT_FOUND,
        locale,
        "hr-careers-not-found-title",
        "Vacancy not found",
        "hr-careers-not-found-message",
        "This vacancy does not exist or is not available.",
    )
}

pub(crate) fn unavailable(locale: &Locale) -> Response {
    message_page(
        StatusCode::SERVICE_UNAVAILABLE,
        locale,
        "hr-careers-unavailable-title",
        "Temporarily unavailable",
        "hr-careers-unavailable-message",
        "The careers page could not be loaded right now.",
    )
}

pub(crate) fn rate_limited(locale: &Locale) -> Response {
    let mut response = message_page(
        StatusCode::TOO_MANY_REQUESTS,
        locale,
        "hr-careers-rate-limited-title",
        "Too many requests",
        "hr-careers-rate-limited-message",
        "Please wait a moment before submitting again.",
    );
    response
        .headers_mut()
        .insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
    response
}

pub(crate) fn closed_page(locale: &Locale, position: Option<&str>) -> Response {
    html_response(
        StatusCode::GONE,
        html::render_closed_page(locale, position),
        true,
        "no-store",
    )
}

pub(crate) type HrConnection = diesel::r2d2::PooledConnection<
    diesel::r2d2::ConnectionManager<diesel::PgConnection>,
>;

pub(crate) fn connection() -> Result<HrConnection, (StatusCode, String)> {
    let pool = db::pool()?;
    pool.get()
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {error}")))
}

pub(crate) fn public_path(row: &VacancyRow, organization: &str, slug: &str) -> String {
    store::public_url(row)
        .unwrap_or_else(|| format!("/careers/{}/{}", organization.trim(), slug.trim()))
}

pub async fn list_public_vacancies(
    headers: HeaderMap,
    Path(organization): Path<String>,
) -> Response {
    let locale = locale_from_headers(&headers);
    if let Err(error) = ensure_schema_sync() {
        log::error!("HR careers schema sync failed: {}", error.1);
        return unavailable(&locale);
    }
    let mut conn = match connection() {
        Ok(conn) => conn,
        Err(error) => {
            log::error!("HR careers database unavailable: {}", error.1);
            return unavailable(&locale);
        }
    };
    let organization = organization.trim().to_string();
    let rows = match store::list_live_by_org(&mut conn, &organization) {
        Ok(rows) => rows,
        Err(error) => {
            log::error!("HR careers list failed: {}", error.1);
            return unavailable(&locale);
        }
    };
    if rows.is_empty() {
        return message_page(
            StatusCode::NOT_FOUND,
            &locale,
            "hr-careers-no-openings",
            "No open positions right now.",
            "hr-careers-list-empty-note",
            "There are no published vacancies for this organization.",
        );
    }
    let canonical = canonical_url(&headers, &format!("/careers/{organization}"));
    let body = html::render_list_page(&organization, &rows, &locale, &canonical);
    html_response(StatusCode::OK, body, false, "public, max-age=60")
}

pub async fn show_public_vacancy(
    headers: HeaderMap,
    Path((organization, vacancy)): Path<(String, String)>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let request_locale = locale_from_headers(&headers);
    if let Err(error) = ensure_schema_sync() {
        log::error!("HR careers schema sync failed: {}", error.1);
        return unavailable(&request_locale);
    }
    let mut conn = match connection() {
        Ok(conn) => conn,
        Err(error) => {
            log::error!("HR careers database unavailable: {}", error.1);
            return unavailable(&request_locale);
        }
    };
    let row = match store::get_public(&mut conn, organization.trim(), vacancy.trim()) {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(&request_locale),
        Err(error) => {
            log::error!("HR careers lookup failed: {}", error.1);
            return unavailable(&request_locale);
        }
    };
    let locale = html::locale_for(&row.public_language);
    if !store::is_live(&row, Utc::now().date_naive()) {
        return closed_page(&locale, Some(row.position.as_str()));
    }
    let path = public_path(&row, &organization, &vacancy);
    let canonical = canonical_url(&headers, &path);
    let applied = query
        .get("applied")
        .is_some_and(|value| value == "1" || value == "true");
    let form = html::FormState::fresh(Uuid::new_v4().to_string());
    let body = html::render_vacancy_page(&row, &locale, &canonical, applied, &form);
    html_response(
        StatusCode::OK,
        body,
        applied,
        if applied { "no-store" } else { "public, max-age=60" },
    )
}

fn sitemap_response(headers: &HeaderMap, rows: &[VacancyRow]) -> Response {
    let base = public_base_url(headers);
    let entries = html::sitemap_entries(rows, &base);
    let xml = html::render_sitemap(&entries);
    let mut response = Response::new(Body::from(xml));
    let response_headers = response.headers_mut();
    response_headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/xml; charset=utf-8"),
    );
    response_headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=300"),
    );
    response_headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    response
}

pub async fn sitemap_all(headers: HeaderMap) -> Response {
    let locale = locale_from_headers(&headers);
    if let Err(error) = ensure_schema_sync() {
        log::error!("HR careers schema sync failed: {}", error.1);
        return unavailable(&locale);
    }
    let mut conn = match connection() {
        Ok(conn) => conn,
        Err(error) => {
            log::error!("HR careers database unavailable: {}", error.1);
            return unavailable(&locale);
        }
    };
    match store::list_live_all(&mut conn) {
        Ok(rows) => sitemap_response(&headers, &rows),
        Err(error) => {
            log::error!("HR careers sitemap failed: {}", error.1);
            unavailable(&locale)
        }
    }
}

pub async fn sitemap_org(headers: HeaderMap, Path(organization): Path<String>) -> Response {
    let locale = locale_from_headers(&headers);
    if let Err(error) = ensure_schema_sync() {
        log::error!("HR careers schema sync failed: {}", error.1);
        return unavailable(&locale);
    }
    let mut conn = match connection() {
        Ok(conn) => conn,
        Err(error) => {
            log::error!("HR careers database unavailable: {}", error.1);
            return unavailable(&locale);
        }
    };
    match store::list_live_by_org(&mut conn, organization.trim()) {
        Ok(rows) => sitemap_response(&headers, &rows),
        Err(error) => {
            log::error!("HR careers organization sitemap failed: {}", error.1);
            unavailable(&locale)
        }
    }
}

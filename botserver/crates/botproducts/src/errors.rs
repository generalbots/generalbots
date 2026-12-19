//! Localized API errors for the products routes (#2094).
//!
//! Handlers answer with a stable machine-readable `code` plus a translated
//! `message`; the legacy `error` string mirrors the message for clients that
//! still read a plain string. Database and driver causes are logged and never
//! echoed to the caller.

use axum::http::{header::ACCEPT_LANGUAGE, HeaderMap, StatusCode};
use axum::Json;
use botlib::i18n::{self, Locale};
use serde_json::{json, Value};

/// Localized error response: `(status, { code, message, error })`.
pub type ApiError = (StatusCode, Json<Value>);

/// Request locale from `X-Locale` / `Accept-Language` (#2094).
#[must_use]
pub fn locale_from_headers(headers: &HeaderMap) -> Locale {
    i18n::locale_from_request(
        headers.get(i18n::LOCALE_HEADER).and_then(|v| v.to_str().ok()),
        headers.get(ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok()),
    )
}

/// Localized error for a catalogue `code`.
#[must_use]
pub fn api_error(locale: &Locale, status: StatusCode, code: &str) -> ApiError {
    let message = i18n::get(locale, code);

    (
        status,
        Json(json!({ "code": code, "message": &message, "error": message })),
    )
}

/// Localized validation error that names the offending form field so clients
/// can keep the draft open and focus it.
#[must_use]
pub fn api_error_field(
    locale: &Locale,
    status: StatusCode,
    code: &str,
    field: &str,
) -> ApiError {
    let (status, Json(mut body)) = api_error(locale, status, code);
    if let Some(map) = body.as_object_mut() {
        map.insert("field".to_string(), json!(field));
    }
    (status, Json(body))
}

/// Internal failure: the cause is logged, the client gets a generic localized
/// message.
pub fn api_error_db<E: std::fmt::Display>(
    locale: &Locale,
    status: StatusCode,
    error: E,
) -> ApiError {
    log::warn!(
        "botproducts api error ({}) at {}: {error}",
        status.as_u16(),
        module_path!()
    );

    api_error(locale, status, "error-db-unavailable")
}

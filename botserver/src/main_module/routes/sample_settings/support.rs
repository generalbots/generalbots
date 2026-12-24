//! HTTP response and locale negotiation helpers for Settings → Sample.

use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use botcore::i18n::{self, Locale};
use serde_json::{json, Value};

use super::catalog::canonical_supported;

pub(super) type ApiResponse = (StatusCode, Json<Value>);

pub(super) fn ok(body: Value) -> ApiResponse {
    (StatusCode::OK, Json(body))
}

pub(super) fn bad_request(error: &str, message: &str) -> ApiResponse {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": error, "message": message })),
    )
}

pub(super) fn unauthorized() -> ApiResponse {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "unauthorized", "message": "authentication required" })),
    )
}

pub(super) fn service_unavailable(message: &str) -> ApiResponse {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({ "error": "service_unavailable", "message": message })),
    )
}

pub(super) fn unsupported_locale(message: &str) -> ApiResponse {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": "unsupported_locale", "message": message })),
    )
}

pub(super) fn locale_for_headers_or_override(
    headers: &HeaderMap,
    override_value: Option<&str>,
) -> (Locale, &'static str) {
    if let Some(canonical) = override_value.and_then(canonical_supported) {
        let locale = match Locale::new(canonical) {
            Ok(locale) => locale,
            Err(_) => Locale::default(),
        };
        return (locale, canonical);
    }
    let negotiated = i18n::locale_from_headers(headers);
    let rendered = negotiated.to_string();
    let canonical = canonical_supported(&rendered)
        .or_else(|| canonical_supported(negotiated.language()))
        .unwrap_or("en");
    let locale = match Locale::new(canonical) {
        Ok(locale) => locale,
        Err(_) => negotiated,
    };
    (locale, canonical)
}

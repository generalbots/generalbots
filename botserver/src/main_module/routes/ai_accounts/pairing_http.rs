//! Shared HTTP helpers for device pairing handlers (#4638).

use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use botsecurity_auth::device_pairing::{DeviceMetadata, PairingError};
use botsecurity_auth::sso_cookie::request_host;
use serde_json::{json, Value};

pub(super) fn pairing_error(
    status: StatusCode,
    locale: &botcore::i18n::Locale,
    code: &str,
    key: &str,
) -> (StatusCode, Json<Value>) {
    (
        status,
        Json(json!({
            "error": code,
            "message": botcore::i18n::t(locale, key),
        })),
    )
}

pub(super) fn unavailable_error(locale: &botcore::i18n::Locale) -> (StatusCode, Json<Value>) {
    pairing_error(
        StatusCode::SERVICE_UNAVAILABLE,
        locale,
        PairingError::Unavailable.code(),
        "login-pair-error-unavailable",
    )
}

pub(super) fn map_pairing_error(
    locale: &botcore::i18n::Locale,
    error: PairingError,
) -> (StatusCode, Json<Value>) {
    let (status, key) = match error {
        PairingError::Invalid => (StatusCode::BAD_REQUEST, "login-pair-error-invalid"),
        PairingError::Expired => (StatusCode::BAD_REQUEST, "login-pair-error-expired"),
        PairingError::Unavailable => return unavailable_error(locale),
        PairingError::Denied => (StatusCode::FORBIDDEN, "login-pair-error-denied"),
        PairingError::Cancelled => (StatusCode::BAD_REQUEST, "login-pair-error-cancelled"),
        PairingError::NotApproved => (StatusCode::CONFLICT, "login-pair-error-not-approved"),
        PairingError::AlreadyUsed => (StatusCode::BAD_REQUEST, "login-pair-error-invalid"),
        PairingError::InvalidTransition => {
            (StatusCode::CONFLICT, "login-pair-error-invalid-state")
        }
        PairingError::CrossOrigin => (StatusCode::FORBIDDEN, "login-pair-error-cross-origin"),
    };
    pairing_error(status, locale, error.code(), key)
}

pub(super) fn cross_origin_error(locale: &botcore::i18n::Locale) -> (StatusCode, Json<Value>) {
    map_pairing_error(locale, PairingError::CrossOrigin)
}

pub(super) fn pair_error(
    status: StatusCode,
    code: &str,
    message: &str,
) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": code, "message": message })))
}

pub(super) fn free_pair_error(error: PairingError) -> (StatusCode, Json<Value>) {
    match error {
        PairingError::Invalid => pair_error(
            StatusCode::BAD_REQUEST,
            error.code(),
            "This pairing code is invalid or already used.",
        ),
        PairingError::Expired => pair_error(
            StatusCode::BAD_REQUEST,
            error.code(),
            "This pairing code expired. Generate a new one in Settings.",
        ),
        PairingError::Denied => pair_error(
            StatusCode::FORBIDDEN,
            error.code(),
            "This pairing request was denied. Generate a new code in Settings.",
        ),
        PairingError::Cancelled => pair_error(
            StatusCode::BAD_REQUEST,
            error.code(),
            "This pairing request was cancelled. Generate a new code in Settings.",
        ),
        PairingError::NotApproved => pair_error(
            StatusCode::CONFLICT,
            error.code(),
            "This pairing request has not been approved in General Bots yet.",
        ),
        PairingError::AlreadyUsed => pair_error(
            StatusCode::BAD_REQUEST,
            error.code(),
            "This pairing code is invalid or already used.",
        ),
        PairingError::InvalidTransition => pair_error(
            StatusCode::CONFLICT,
            error.code(),
            "This pairing request is no longer active.",
        ),
        PairingError::CrossOrigin => pair_error(
            StatusCode::FORBIDDEN,
            error.code(),
            "Pairing request origin is not allowed.",
        ),
        PairingError::Unavailable => pair_error(
            StatusCode::SERVICE_UNAVAILABLE,
            error.code(),
            "Pairing is unavailable right now.",
        ),
    }
}

fn header_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn client_ip(headers: &HeaderMap) -> Option<&str> {
    header_value(headers, "x-forwarded-for")
        .and_then(|value| value.split(',').next())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| header_value(headers, "x-real-ip"))
        .or_else(|| header_value(headers, "cf-connecting-ip"))
}

pub(super) fn client_metadata(
    headers: &HeaderMap,
    device_name: Option<&str>,
    platform: Option<&str>,
) -> DeviceMetadata {
    DeviceMetadata::new(
        device_name,
        platform,
        header_value(headers, "user-agent"),
        client_ip(headers),
    )
}

/// Rejects a supplied Origin/Referer that does not match this request host,
/// and cross-site Fetch Metadata. Requests without browser origin headers
/// (CLI/API clients using bearer/CSRF credentials) remain allowed.
pub(super) fn same_origin_request(headers: &HeaderMap) -> bool {
    if header_value(headers, "sec-fetch-site")
        .is_some_and(|value| value.eq_ignore_ascii_case("cross-site"))
    {
        return false;
    }
    let Some(expected_host) = request_host(headers) else {
        return header_value(headers, "origin").is_none()
            && header_value(headers, "referer").is_none();
    };
    let matches = |raw: &str| -> bool {
        let raw = raw.trim();
        if raw.eq_ignore_ascii_case("null") {
            return false;
        }
        url::Url::parse(raw)
            .ok()
            .and_then(|parsed| parsed.host_str().map(str::to_ascii_lowercase))
            .is_some_and(|host| host == expected_host)
    };
    if let Some(origin) = header_value(headers, "origin") {
        if !matches(origin) {
            return false;
        }
    }
    if let Some(referer) = header_value(headers, "referer") {
        if !matches(referer) {
            return false;
        }
    }
    true
}

//! Telegram Bot API response decoding and sanitized error mapping (#4582).

use serde_json::Value;

use super::TelegramResponse;
use crate::ChannelError;

const BODY_LOG_LIMIT: usize = 256;

pub(super) fn sanitized_preview(body: &str, redact: Option<&str>) -> String {
    let cleaned = match redact.filter(|secret| !secret.is_empty()) {
        Some(secret) => body.replace(secret, "[redacted]"),
        None => body.to_string(),
    };
    let mut preview = String::with_capacity(cleaned.len().min(BODY_LOG_LIMIT));
    let mut printed = 0usize;
    for ch in cleaned.chars() {
        if ch.is_control() {
            continue;
        }
        if printed == BODY_LOG_LIMIT {
            preview.push_str("...[truncated]");
            return preview;
        }
        preview.push(ch);
        printed += 1;
    }
    preview
}

fn body_retry_after(body: &str) -> Option<u64> {
    let value: Value = serde_json::from_str(body).ok()?;
    value
        .pointer("/parameters/retry_after")
        .and_then(Value::as_u64)
}

pub(super) fn decode_error(context: &str) -> ChannelError {
    log::warn!("Telegram {context} response could not be decoded");
    ChannelError::ApiError {
        code: None,
        message: format!("Telegram {context} response could not be decoded"),
    }
}

pub(super) fn decode_result(
    response: &TelegramResponse,
    context: &str,
    redact: Option<&str>,
) -> Result<Value, ChannelError> {
    if response.status == 429 {
        let retry_after = response
            .retry_after
            .or_else(|| body_retry_after(&response.text_lossy()));
        return Err(ChannelError::RateLimited { retry_after });
    }
    let parsed: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    let ok = parsed.get("ok").and_then(Value::as_bool).unwrap_or(false);
    if (200..300).contains(&response.status) && ok {
        return parsed.get("result").cloned().ok_or_else(|| ChannelError::ApiError {
            code: None,
            message: format!("Telegram {context} returned no result"),
        });
    }
    let error_code = parsed
        .get("error_code")
        .and_then(Value::as_i64)
        .unwrap_or(i64::from(response.status));
    let description = parsed
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("");
    let lowered = description.to_ascii_lowercase();
    log::warn!(
        "Telegram {context} failed with status {}: {}",
        response.status,
        sanitized_preview(&response.text_lossy(), redact)
    );
    if response.status == 401 || error_code == 401 {
        return Err(ChannelError::AuthenticationFailed(
            "Telegram rejected the bot token".to_string(),
        ));
    }
    if response.status == 409 || error_code == 409 || lowered.contains("webhook is active") {
        return Err(ChannelError::ApiError {
            code: Some("webhook_active".to_string()),
            message: "Telegram webhook is active".to_string(),
        });
    }
    if response.status == 403
        || error_code == 403
        || lowered.contains("not enough rights")
        || lowered.contains("chat_write_forbidden")
        || lowered.contains("bot was blocked")
    {
        return Err(ChannelError::ApiError {
            code: Some("403".to_string()),
            message: "Telegram permission denied for the selected chat".to_string(),
        });
    }
    if lowered.contains("chat not found") {
        return Err(ChannelError::ApiError {
            code: Some("chat_not_found".to_string()),
            message: "Telegram chat not found".to_string(),
        });
    }
    if lowered.contains("file is too big")
        || lowered.contains("too large")
        || lowered.contains("request entity too large")
        || response.status == 413
    {
        return Err(ChannelError::ApiError {
            code: Some("file_too_large".to_string()),
            message: "Telegram rejected the file as too large".to_string(),
        });
    }
    if response.status == 400 || error_code == 400 {
        return Err(ChannelError::ApiError {
            code: Some("400".to_string()),
            message: "Telegram rejected the request".to_string(),
        });
    }
    Err(ChannelError::ApiError {
        code: Some(response.status.to_string()),
        message: format!("Telegram API request failed ({})", response.status),
    })
}

pub(super) fn json_headers() -> Vec<(&'static str, String)> {
    vec![
        ("accept", "application/json".to_string()),
        ("content-type", "application/json".to_string()),
    ]
}

pub(super) fn multipart_headers() -> Vec<(&'static str, String)> {
    vec![("accept", "application/json".to_string())]
}

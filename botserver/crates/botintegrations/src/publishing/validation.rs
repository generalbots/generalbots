//! Request validation against the shared capability matrix.

use std::collections::BTreeMap;

use super::capability::{CapabilityMatrix, ProviderCapability};
use super::types::{MediaKind, PublishError, PublishRequest};

const MAX_IDEMPOTENCY_KEY_LEN: usize = 200;
const MAX_URL_LEN: usize = 2048;
const MAX_TARGET_LEN: usize = 200;
const MAX_METADATA_ENTRIES: usize = 20;
const MAX_METADATA_KEY_LEN: usize = 64;
const MAX_METADATA_VALUE_LEN: usize = 512;

const SENSITIVE_METADATA_FRAGMENTS: &[&str] = &[
    "token",
    "secret",
    "password",
    "credential",
    "apikey",
    "api_key",
    "authorization",
    "cookie",
    "session",
];

fn bounded_text(value: &str, field: &str, max_len: usize) -> Result<(), PublishError> {
    if value.chars().count() > max_len {
        return Err(PublishError::InvalidRequest(format!(
            "{field} must be at most {max_len} characters"
        )));
    }
    if value.chars().any(char::is_control) {
        return Err(PublishError::InvalidRequest(format!(
            "{field} must not contain control characters"
        )));
    }
    Ok(())
}

fn validate_optional_url(value: Option<&str>, field: &str) -> Result<(), PublishError> {
    let Some(raw) = value else {
        return Ok(());
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    if trimmed.len() > MAX_URL_LEN {
        return Err(PublishError::InvalidRequest(format!(
            "{field} must be at most {MAX_URL_LEN} characters"
        )));
    }
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err(PublishError::InvalidRequest(format!(
            "{field} must be an absolute http(s) URL"
        )));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(PublishError::InvalidRequest(format!(
            "{field} must not contain control characters"
        )));
    }
    Ok(())
}

fn validate_metadata(metadata: &BTreeMap<String, String>) -> Result<(), PublishError> {
    if metadata.len() > MAX_METADATA_ENTRIES {
        return Err(PublishError::InvalidRequest(format!(
            "metadata must have at most {MAX_METADATA_ENTRIES} entries"
        )));
    }
    for (key, value) in metadata {
        let trimmed_key = key.trim();
        if trimmed_key.is_empty() || trimmed_key.len() > MAX_METADATA_KEY_LEN {
            return Err(PublishError::InvalidRequest(
                "metadata keys must be 1..=64 characters".to_string(),
            ));
        }
        let key_ok = trimmed_key
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'));
        if !key_ok {
            return Err(PublishError::InvalidRequest(
                "metadata keys allow letters, digits, '_', '-' and '.' only".to_string(),
            ));
        }
        let lowered = trimmed_key.to_ascii_lowercase();
        if SENSITIVE_METADATA_FRAGMENTS
            .iter()
            .any(|fragment| lowered.contains(fragment))
        {
            return Err(PublishError::InvalidRequest(
                "metadata must not carry credentials or secret-like keys".to_string(),
            ));
        }
        bounded_text(value, "metadata value", MAX_METADATA_VALUE_LEN)?;
    }
    Ok(())
}

fn validate_targets(request: &PublishRequest) -> Result<(), PublishError> {
    for (value, field) in [
        (request.target_account.as_deref(), "target_account"),
        (request.target_page.as_deref(), "target_page"),
        (request.target_channel.as_deref(), "target_channel"),
    ] {
        if let Some(raw) = value {
            let trimmed = raw.trim();
            bounded_text(trimmed, field, MAX_TARGET_LEN)?;
        }
    }
    Ok(())
}

/// Validates a request against the registered destination capability matrix.
pub fn validate_request<'a>(
    matrix: &'a CapabilityMatrix,
    request: &PublishRequest,
) -> Result<&'a ProviderCapability, PublishError> {
    let key = request.idempotency_key.trim();
    if key.is_empty() {
        return Err(PublishError::MissingIdempotencyKey);
    }
    if key.len() > MAX_IDEMPOTENCY_KEY_LEN {
        return Err(PublishError::InvalidRequest(format!(
            "idempotency_key must be at most {MAX_IDEMPOTENCY_KEY_LEN} characters"
        )));
    }
    if request.source_id.is_nil() {
        return Err(PublishError::InvalidRequest(
            "source_id is required".to_string(),
        ));
    }
    let source_kind = request.source_kind.trim();
    if source_kind.is_empty() {
        return Err(PublishError::InvalidRequest(
            "source_kind is required".to_string(),
        ));
    }
    bounded_text(source_kind, "source_kind", 64)?;
    validate_metadata(&request.metadata)?;
    validate_targets(request)?;
    validate_optional_url(request.asset_url.as_deref(), "asset_url")?;
    validate_optional_url(request.link.as_deref(), "link")?;

    let capability = matrix
        .capability(request.destination.as_str())
        .ok_or_else(|| PublishError::UnknownProvider(request.destination.to_string()))?;
    if !capability.supports(request.media_kind) {
        return Err(PublishError::UnsupportedMedia {
            destination: request.destination.to_string(),
            media_kind: request.media_kind,
        });
    }
    if matches!(request.media_kind, MediaKind::Image | MediaKind::Video)
        && request.asset_url.as_deref().is_none_or(|url| url.trim().is_empty())
        && request.asset_bytes.as_ref().is_none_or(Vec::is_empty)
    {
        return Err(PublishError::MissingAsset);
    }
    if request.media_kind == MediaKind::Link
        && request.link.as_deref().is_none_or(|link| link.trim().is_empty())
    {
        return Err(PublishError::MissingAsset);
    }
    if request.media_kind == MediaKind::Text
        && request
            .caption
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
    {
        return Err(PublishError::InvalidRequest(
            "text publish requires a caption".to_string(),
        ));
    }
    if let Some(bytes) = request.asset_bytes.as_ref() {
        let limit = capability.max_bytes_for(request.media_kind);
        if bytes.len() as u64 > limit {
            return Err(PublishError::AssetTooLarge { limit });
        }
    }
    if let Some(caption) = request.caption.as_ref() {
        let limit = capability.char_limit_for(request.media_kind);
        if caption.chars().count() > limit {
            return Err(PublishError::CaptionTooLong { limit });
        }
    }
    Ok(capability)
}

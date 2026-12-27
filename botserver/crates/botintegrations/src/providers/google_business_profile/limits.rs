//! Google Business Profile local post limits and media validation (#4583).
//!
//! The Business Profile Local Posts API accepts a public `sourceUrl` for
//! photos instead of raw uploads and does not support local post video here,
//! so every check runs locally before any provider request.

use std::collections::BTreeMap;

/// Catalog/provider slug shared by OAuth, capability and connection rows.
pub const PROVIDER_ID: &str = "google_business_profile";
/// Dedicated OAuth scope: never shared with Gmail/Drive/Calendar providers.
pub const BUSINESS_MANAGE_SCOPE: &str = "https://www.googleapis.com/auth/business.manage";
/// Account Management API base (account discovery).
pub const ACCOUNTS_ORIGIN: &str = "https://mybusinessaccountmanagement.googleapis.com";
/// Business Information API base (location discovery).
pub const LOCATIONS_ORIGIN: &str = "https://mybusinessbusinessinformation.googleapis.com";
/// Business Profile Local Posts API base.
pub const POSTS_ORIGIN: &str = "https://mybusiness.googleapis.com";

/// Local post summary ceiling documented by the Business Profile API.
pub const MAX_TEXT_CHARS: usize = 1500;
/// URL ceiling for call-to-action and photo source URLs.
pub const MAX_URL_LEN: usize = 2048;
/// Business Profile photo ceiling (5 MiB) for the shared publishing contract.
pub const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;
/// The shared contract carries one media asset per publish request.
pub const MAX_ATTACHMENTS: u32 = 1;
/// Business Profile photo MIME types accepted by this adapter.
pub const IMAGE_MIME_TYPES: &[&str] = &["image/jpeg", "image/png"];

/// Documented LocalPost call-to-action action types.
pub const ALLOWED_CTA_TYPES: &[&str] = &[
    "BOOK",
    "ORDER",
    "SHOP",
    "LEARN_MORE",
    "SIGN_UP",
    "CALL",
];

pub fn validate_summary(text: &str) -> Result<(), String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("google_business_profile local post summary is required".to_string());
    }
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(format!(
            "google_business_profile local post summary must be at most {MAX_TEXT_CHARS} characters"
        ));
    }
    if text
        .chars()
        .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err(
            "google_business_profile local post summary must not contain control characters"
                .to_string(),
        );
    }
    Ok(())
}

pub fn validate_cta_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("google_business_profile call_to_action_url is required".to_string());
    }
    if trimmed.len() > MAX_URL_LEN {
        return Err(format!(
            "google_business_profile call_to_action_url must be at most {MAX_URL_LEN} characters"
        ));
    }
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err(
            "google_business_profile call_to_action_url must be an absolute http(s) URL"
                .to_string(),
        );
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(
            "google_business_profile call_to_action_url must not contain whitespace or control characters"
                .to_string(),
        );
    }
    Ok(trimmed.to_string())
}

pub fn validate_cta_type(raw: &str) -> Result<String, String> {
    let normalized = raw.trim().to_ascii_uppercase();
    if !ALLOWED_CTA_TYPES.contains(&normalized.as_str()) {
        return Err(format!(
            "google_business_profile call_to_action_type must be one of {}",
            ALLOWED_CTA_TYPES.join(", ")
        ));
    }
    Ok(normalized)
}

pub fn validate_photo_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("google_business_profile photo url is required".to_string());
    }
    if trimmed.len() > MAX_URL_LEN {
        return Err(format!(
            "google_business_profile photo url must be at most {MAX_URL_LEN} characters"
        ));
    }
    if !trimmed.starts_with("https://") {
        return Err(
            "google_business_profile local post photos require a public https asset_url"
                .to_string(),
        );
    }
    if trimmed
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(
            "google_business_profile photo url must not contain whitespace or control characters"
                .to_string(),
        );
    }
    Ok(trimmed.to_string())
}

pub fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Some("image/png");
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    None
}

fn declared_mime(metadata: &BTreeMap<String, String>) -> Option<String> {
    metadata
        .get("mime_type")
        .or_else(|| metadata.get("mime"))
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
}

pub fn validate_image_bytes(
    bytes: &[u8],
    metadata: &BTreeMap<String, String>,
) -> Result<&'static str, String> {
    if bytes.is_empty() {
        return Err("google_business_profile image asset is empty".to_string());
    }
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(format!(
            "google_business_profile image exceeds the {MAX_IMAGE_BYTES} byte limit"
        ));
    }
    let detected = image_mime(bytes)
        .ok_or_else(|| "google_business_profile image must be JPEG or PNG".to_string())?;
    if let Some(declared) = declared_mime(metadata) {
        let normalized = if declared == "image/jpg" {
            "image/jpeg".to_string()
        } else {
            declared
        };
        if normalized != detected {
            return Err(
                "google_business_profile image content does not match the declared MIME type"
                    .to_string(),
            );
        }
    }
    Ok(detected)
}

pub fn clean_id(raw: &str, prefix: &str, field: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let stripped = trimmed.strip_prefix(prefix).unwrap_or(trimmed);
    if stripped.is_empty() || stripped.len() > 64 {
        return Err(format!("google_business_profile {field} is invalid"));
    }
    if !stripped
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
    {
        return Err(format!(
            "google_business_profile {field} allows letters, digits, '_' and '-' only"
        ));
    }
    Ok(stripped.to_string())
}

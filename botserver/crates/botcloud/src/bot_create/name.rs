//! Shared naming policy (#GHSA-2vw4-gh5r-3crr, #4232).
//!
//! Signup and additional-bot creation both derive the persisted bot address
//! from the same documented identifier charset. Signup owns the org name and
//! tenant bucket label; creation reuses the same normalization for the new
//! bot's name, slug and Drive prefixes.

use super::types::BotCreateError;
use sha2::{Digest, Sha256};

/// Maximum address length accepted for an additional bot. Keeps the slug a
/// valid DNS label and leaves room for a collision suffix.
pub const MAX_BOT_ADDRESS_LEN: usize = 63;

fn allowed_char(c: char) -> Option<char> {
    match c {
        'a'..='z' | '0'..='9' | '-' | '_' | '.' => Some(c),
        ' ' => Some('-'),
        _ => None,
    }
}

fn normalize_candidate(candidate: &str) -> String {
    let lowered = candidate.to_lowercase();
    let mut name = String::with_capacity(lowered.len());
    for ch in lowered.chars().filter_map(allowed_char) {
        if ch == '-' && (name.is_empty() || name.ends_with('-')) {
            continue;
        }
        name.push(ch);
    }
    name.trim_end_matches('-').to_string()
}

fn email_local(email: &str) -> String {
    email.split('@').next().unwrap_or("default").to_string()
}

/// Derives the org/bot name a signup will persist. Uses the requested name when
/// present, else the email local part, and never returns markup.
pub(crate) fn derive_from_request(raw: Option<&str>, email: &str) -> Result<String, &'static str> {
    let candidate = raw
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map_or_else(|| email_local(email), str::to_lowercase);
    let name = normalize_candidate(&candidate);
    if name.is_empty() {
        return Err("The bot name must contain at least one letter or digit.");
    }
    Ok(name)
}

/// Normalizes an editable bot name for an additional-bot request.
pub fn normalize_bot_address(raw: &str) -> Result<String, BotCreateError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(BotCreateError::InvalidName(
            "Enter a bot name with at least one letter or digit.".to_string(),
        ));
    }
    if trimmed.chars().count() > 120 {
        return Err(BotCreateError::InvalidName(
            "The bot name is too long. Use 63 characters or fewer.".to_string(),
        ));
    }
    let normalized = normalize_candidate(trimmed);
    if normalized.is_empty() {
        return Err(BotCreateError::InvalidName(
            "The bot name must contain at least one letter or digit.".to_string(),
        ));
    }
    if normalized.chars().count() > MAX_BOT_ADDRESS_LEN {
        return Err(BotCreateError::InvalidName(format!(
            "The bot address must be {MAX_BOT_ADDRESS_LEN} characters or fewer."
        )));
    }
    Ok(normalized)
}

/// Returns up to `limit` free names derived from `base` (`base-2`, `base-3`, …).
pub fn collision_suggestions(base: &str, taken: &[String], limit: usize) -> Vec<String> {
    let mut suggestions = Vec::new();
    let mut index: u32 = 2;
    while suggestions.len() < limit && index < 10_000 {
        let suffix = format!("-{index}");
        let max_base = MAX_BOT_ADDRESS_LEN.saturating_sub(suffix.len());
        let truncated: String = base.chars().take(max_base).collect();
        let candidate = format!("{}{suffix}", truncated.trim_end_matches('-'));
        if !taken.iter().any(|name| name == &candidate) && !suggestions.contains(&candidate) {
            suggestions.push(candidate);
        }
        index += 1;
    }
    suggestions
}

/// Stable fingerprint of the normalized creation target. Changing any semantic
/// input changes the fingerprint; replaying the same request yields the same
/// value.
pub fn request_fingerprint(
    org_id: uuid::Uuid,
    branch_id: uuid::Uuid,
    workspace_id: Option<uuid::Uuid>,
    bot_name: &str,
    bot_slug: &str,
    template: &str,
) -> String {
    let mut hasher = Sha256::new();
    let fields = [
        org_id.to_string(),
        branch_id.to_string(),
        workspace_id.map(|id| id.to_string()).unwrap_or_default(),
        bot_name.to_string(),
        bot_slug.to_string(),
        template.to_string(),
    ];
    for field in fields {
        hasher.update((field.len() as u64).to_be_bytes());
        hasher.update(field.as_bytes());
    }
    bytes_to_hex(&hasher.finalize())
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_the_signup_policy() {
        assert_eq!(
            normalize_bot_address("  My Assistant  ").unwrap(),
            "my-assistant"
        );
        assert_eq!(
            normalize_bot_address("acme_inc.v2").unwrap(),
            "acme_inc.v2"
        );
        assert_eq!(
            normalize_bot_address("<svg/onload=alert(1)>").unwrap(),
            "svgonloadalert1"
        );
        assert!(matches!(
            normalize_bot_address("<>\"'\\"),
            Err(BotCreateError::InvalidName(_))
        ));
        assert!(matches!(
            normalize_bot_address("   "),
            Err(BotCreateError::InvalidName(_))
        ));
    }

    #[test]
    fn signup_derive_keeps_its_email_fallback_and_markup_scrubbing() {
        assert_eq!(
            derive_from_request(None, "Jane.Doe@example.com").unwrap(),
            "jane.doe"
        );
        assert_eq!(
            derive_from_request(Some("o'brien & sons"), "a@b.c").unwrap(),
            "obrien-sons"
        );
        assert!(derive_from_request(Some("<>\"'\\"), "a@b.c").is_err());
    }

    #[test]
    fn overlong_names_are_refused_instead_of_truncated_silently() {
        let long = "a".repeat(MAX_BOT_ADDRESS_LEN + 1);
        assert!(matches!(
            normalize_bot_address(&long),
            Err(BotCreateError::InvalidName(_))
        ));
    }

    #[test]
    fn collision_suggestions_skip_taken_names_and_stay_bounded() {
        let taken = vec![
            "zephyr".to_string(),
            "zephyr-2".to_string(),
            "zephyr-3".to_string(),
        ];
        assert_eq!(
            collision_suggestions("zephyr", &taken, 2),
            vec!["zephyr-4".to_string(), "zephyr-5".to_string()]
        );
        let long = "x".repeat(MAX_BOT_ADDRESS_LEN);
        let suggestions = collision_suggestions(&long, &[], 1);
        assert_eq!(suggestions.len(), 1);
        assert!(suggestions[0].chars().count() <= MAX_BOT_ADDRESS_LEN);
        assert!(suggestions[0].ends_with("-2"));
    }

    #[test]
    fn fingerprint_is_stable_and_changes_with_the_request() {
        let org = uuid::Uuid::new_v4();
        let branch = uuid::Uuid::new_v4();
        let workspace = uuid::Uuid::new_v4();
        let first = request_fingerprint(
            org,
            branch,
            Some(workspace),
            "zephyr",
            "zephyr",
            "core/default.gbai",
        );
        let replay = request_fingerprint(
            org,
            branch,
            Some(workspace),
            "zephyr",
            "zephyr",
            "core/default.gbai",
        );
        assert_eq!(first, replay);
        assert_eq!(first.len(), 64);
        let changed = request_fingerprint(
            org,
            branch,
            Some(workspace),
            "zephyr",
            "zephyr",
            "sales/helpdesk.gbai",
        );
        assert_ne!(first, changed);
    }
}

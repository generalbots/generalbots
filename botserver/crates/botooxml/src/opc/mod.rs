//! Open Packaging Conventions (OPC) inventory and relationships.

pub mod content_types;
pub mod inventory;
pub mod relationships;

use crate::error::CoreError;

/// Normalizes an OPC part name to a package-relative, ASCII-lowercase key.
///
/// Leading `/` is accepted because content-type overrides use it. Empty
/// segments, `.`/`..`, backslashes, control characters and percent-encoded
/// separators/traversal are refused.
pub fn normalize_part_name(name: &str) -> Result<String, CoreError> {
    let trimmed = name.trim_start_matches('/');
    if trimmed.is_empty() {
        return Err(CoreError::InvalidRelationship("empty package part name"));
    }
    if trimmed.ends_with('/') {
        return Err(CoreError::InvalidRelationship(
            "package part name cannot end with '/'",
        ));
    }
    if trimmed.contains('\\') {
        return Err(CoreError::InvalidRelationship(
            "backslash in package part name",
        ));
    }
    if trimmed
        .bytes()
        .any(|byte| byte == 0 || byte < 0x20 || byte == 0x7f)
    {
        return Err(CoreError::InvalidRelationship(
            "control character in package part name",
        ));
    }
    for segment in trimmed.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(CoreError::InvalidRelationship(
                "invalid package part path segment",
            ));
        }
        let lower = segment.to_ascii_lowercase();
        if lower.contains("%2e") || lower.contains("%2f") || lower.contains("%5c") {
            return Err(CoreError::InvalidRelationship(
                "percent-encoded traversal or separator in part name",
            ));
        }
    }
    Ok(trimmed.to_ascii_lowercase())
}

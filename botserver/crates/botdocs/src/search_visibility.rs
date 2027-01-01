//! Search/snippet visibility rules shared by Docs KB and Research (#4542).
//!
//! A document marked confidential/restricted (or explicitly blocked from
//! shared search) must never appear in a search result, citation or snippet,
//! even for a caller whose ACL would otherwise allow the record.

use serde_json::Value;

pub(crate) fn level_blocks_search(raw: &str) -> bool {
    let level = raw.trim().to_ascii_lowercase().replace(['_', '-'], " ");
    match level.as_str() {
        "public" | "internal" | "unclassified" | "open" | "shareable" | "general"
        | "company" | "company internal" => false,
        "" => false,
        _ => true,
    }
}

/// True when a serialized `Classification` value forbids search excerpts.
pub(crate) fn classification_blocks_search(classification: Option<&Value>) -> bool {
    let Some(value) = classification else {
        return false;
    };
    match value {
        Value::String(text) => level_blocks_search(text),
        Value::Object(map) => {
            if map.get("searchable").and_then(Value::as_bool) == Some(false)
                || map.get("allowSearchExcerpt").and_then(Value::as_bool) == Some(false)
            {
                return true;
            }
            match map.get("level") {
                Some(Value::String(level)) => level_blocks_search(level),
                Some(other) if !other.is_null() => true,
                _ => false,
            }
        }
        _ => false,
    }
}

/// True when persisted `kb_documents`/Docs metadata must stay out of search.
pub(crate) fn metadata_blocks_search(metadata: Option<&Value>) -> bool {
    let Some(metadata) = metadata else {
        return false;
    };
    if metadata
        .get("blocked_from_shared")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || metadata
            .get("restricted")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    {
        return true;
    }
    if metadata
        .get("searchable")
        .and_then(Value::as_bool)
        .map(|value| !value)
        .unwrap_or(false)
    {
        return true;
    }
    for key in [
        "classification",
        "classificationLevel",
        "classification_level",
        "classificationLabel",
    ] {
        if let Some(value) = metadata.get(key) {
            if key == "classificationLabel" {
                if let Some(label) = value.as_str() {
                    if level_blocks_search(label) {
                        return true;
                    }
                }
                continue;
            }
            if classification_blocks_search(Some(value)) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn confidential_and_restricted_metadata_are_blocked() {
        assert!(metadata_blocks_search(Some(&json!({"classification": "confidential"}))));
        assert!(metadata_blocks_search(Some(&json!({
            "classification": {"level": "restricted", "label": "Project X"}
        }))));
        assert!(metadata_blocks_search(Some(&json!({"classification_level": "Confidential"}))));
        assert!(metadata_blocks_search(Some(&json!({"classificationLabel": "Company Confidential"}))));
        assert!(metadata_blocks_search(Some(&json!({"blocked_from_shared": true}))));
        assert!(metadata_blocks_search(Some(&json!({"blocked_from_shared": false, "classification": "private"}))));
    }

    #[test]
    fn public_internal_unclassified_and_plain_metadata_pass() {
        assert!(!metadata_blocks_search(None));
        assert!(!metadata_blocks_search(Some(&json!({"summary": "Annual leave policy"}))));
        assert!(!metadata_blocks_search(Some(&json!({"classification": "public"}))));
        assert!(!metadata_blocks_search(Some(&json!({
            "classification": {"level": "internal", "label": "Internal"}
        }))));
        assert!(!metadata_blocks_search(Some(&json!({"blocked_from_shared": false}))));
    }
}

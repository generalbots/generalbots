//! Request validation shared by the list create/update handlers.

use serde_json::Value;

use crate::segment::{legacy_value, normalize_stored_value, SegmentError};

pub(crate) fn clean_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Enter a name for this list.".to_string());
    }
    if name.chars().count() > 100 {
        return Err("List name must be at most 100 characters.".to_string());
    }
    Ok(name.to_string())
}

pub(crate) fn clean_list_type(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "static" => Ok("static".to_string()),
        "dynamic" => Ok("dynamic".to_string()),
        _ => Err("List type must be static or dynamic.".to_string()),
    }
}

/// Resolves the persisted criteria for a dynamic list: an explicit structured
/// segment (legacy flat or recursive wire model) wins over legacy query text.
pub(crate) fn dynamic_segment_value(
    segment: Option<&Value>,
    query_text: Option<&str>,
) -> Result<Value, SegmentError> {
    match segment {
        Some(value) => normalize_stored_value(value),
        None => legacy_value(query_text.unwrap_or("")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rejects_blank_and_oversized_names() {
        assert!(clean_name("   ").is_err());
        assert_eq!(clean_name("  Customers  ").as_deref(), Ok("Customers"));
        assert!(clean_name(&"x".repeat(101)).is_err());
        assert!(clean_name(&"x".repeat(100)).is_ok());
    }

    #[test]
    fn accepts_only_supported_list_types() {
        assert_eq!(clean_list_type(" Static ").as_deref(), Ok("static"));
        assert_eq!(clean_list_type("DYNAMIC").as_deref(), Ok("dynamic"));
        assert!(clean_list_type("smart").is_err());
    }

    #[test]
    fn dynamic_segment_accepts_wire_and_legacy_shapes() {
        let wire = json!({
            "match": "all",
            "groups": [{ "field": "lifecycle_status", "op": "eq", "value": "customer" }]
        });
        assert!(dynamic_segment_value(Some(&wire), None).is_ok());
        let legacy = dynamic_segment_value(None, Some("status=active"));
        assert!(legacy.is_ok());
        let bad = json!({ "match": "all", "groups": [] });
        assert!(dynamic_segment_value(Some(&bad), None).is_err());
    }
}

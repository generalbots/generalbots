use super::{audit_metadata_value, MAX_AUDIT_METADATA_VALUE};

#[test]
fn a_short_note_is_kept() {
    let value = audit_metadata_value("quarterly access review completed");
    assert_eq!(value, "quarterly access review completed");
}

#[test]
fn a_long_value_is_omitted_instead_of_stored() {
    let value = audit_metadata_value(&"x".repeat(MAX_AUDIT_METADATA_VALUE + 1));
    assert_eq!(value, "[omitted: value too long]");
    assert!(!value.contains('x'));
}

#[test]
fn credential_shapes_are_redacted_before_storage() {
    let value = audit_metadata_value("token=super-secret-value");
    assert!(!value.contains("super-secret-value"), "{value}");
    assert!(value.to_ascii_lowercase().contains("redact"), "{value}");
}

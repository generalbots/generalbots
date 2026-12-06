//! Multipart field parsing for the image-to-video handler (#3098). The catalog
//! owns the duration rules, so the handler only has to turn text into a value.

use super::*;

#[test]
fn an_absent_duration_is_no_duration() {
    assert_eq!(parse_duration_ms("   "), Ok(None));
    assert_eq!(parse_duration_ms(""), Ok(None));
}

#[test]
fn any_integer_duration_is_passed_to_the_catalog() {
    // Positivity and range are the catalog's typed refusals, not the handler's.
    assert_eq!(parse_duration_ms("5000"), Ok(Some(5000)));
    assert_eq!(parse_duration_ms("0"), Ok(Some(0)));
    assert_eq!(parse_duration_ms("-10"), Ok(Some(-10)));
}

#[test]
fn a_non_numeric_duration_is_rejected_with_a_client_message() {
    assert_eq!(
        parse_duration_ms("five seconds"),
        Err("duration_ms must be a whole number of milliseconds".to_string())
    );
    assert_eq!(
        parse_duration_ms("1.5"),
        Err("duration_ms must be a whole number of milliseconds".to_string())
    );
}

#[test]
fn a_project_id_must_parse_or_be_absent() {
    assert_eq!(parse_optional_uuid("   ", "project_id"), Ok(None));
    let id = "0b6f7d3c-4b2a-4d31-9c48-2a3f5f0f6d11";
    assert!(parse_optional_uuid(id, "project_id").is_ok());
    assert_eq!(
        parse_optional_uuid("not-an-id", "project_id"),
        Err("project_id must be a valid id".to_string())
    );
}

//! Route contract tests that need no database.

use super::*;

#[test]
fn titles_are_clamped_and_never_empty() {
    assert_eq!(clamped_title(None, "contact"), "contact");
    assert_eq!(clamped_title(Some("   "), "task"), "task");
    assert_eq!(clamped_title(Some(" Ada Lovelace "), "contact"), "Ada Lovelace");
    let long = "x".repeat(MAX_TITLE_LEN * 2);
    assert_eq!(clamped_title(Some(&long), "contact").chars().count(), MAX_TITLE_LEN);
}

#[test]
fn panel_placeholder_is_a_stable_empty_section() {
    let html = render_placeholder();
    assert!(html.contains("data-gb-related-panel"));
    assert!(html.contains("data-i18n=\"links-related-empty\""));
    assert!(!html.contains("data-gb-link"));
}

#[test]
fn query_parser_reports_missing_and_invalid_subjects() {
    assert!(parse_query(None).is_err());
    assert!(parse_query(Some("http://example.com/x")).is_err());
    let parsed = parse_query(Some("gb://ticket/T-1")).expect("valid subject");
    assert_eq!(parsed.link(), "gb://ticket/T-1");
}

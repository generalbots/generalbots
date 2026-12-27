//! Cell-validation rule expectations.

use super::*;
use botsheet_core::types::ValidationRule;

fn rule(validation_type: &str, value1: Option<&str>, value2: Option<&str>) -> ValidationRule {
    ValidationRule {
        validation_type: validation_type.to_string(),
        operator: None,
        value1: value1.map(str::to_string),
        value2: value2.map(str::to_string),
        allowed_values: None,
        list_source: None,
        list_expression: None,
        allow_blank: false,
        advisory: false,
        error_title: None,
        error_message: None,
        input_title: None,
        input_message: None,
    }
}

fn result_rule(value: &str, rule: &ValidationRule) -> ValidationResult {
    validate_value(value, rule)
}

#[test]
fn number_rules_check_parseability_and_bounds() {
    let unbounded = rule("number", None, None);
    assert!(result_rule("42", &unbounded).valid);
    assert!(result_rule("-0.5", &unbounded).valid);
    assert!(!result_rule("abc", &unbounded).valid);
    assert_eq!(result_rule("abc", &unbounded).reason.as_deref(), Some("not_a_number"));

    let bounded = rule("number", Some("10"), Some("20"));
    let cases = [
        ("10", true),
        ("20", true),
        ("9.99", false),
        ("20.01", false),
    ];
    for (value, expected) in cases {
        assert_eq!(
            result_rule(value, &bounded).valid,
            expected,
            "value {value}"
        );
    }

    // A malformed numeric bound is unresolved (fail closed), never ignored.
    let malformed = result_rule("1000", &rule("number", Some("abc"), None));
    assert!(!malformed.valid);
    assert!(malformed.unresolved);
    assert_eq!(malformed.reason.as_deref(), Some("invalid_bound"));
}

#[test]
fn number_operators_are_respected() {
    let mut greater = rule("number", Some("5"), None);
    greater.operator = Some(">".to_string());
    assert!(result_rule("6", &greater).valid);
    assert!(!result_rule("5", &greater).valid);
    assert_eq!(result_rule("5", &greater).reason.as_deref(), Some("out_of_range"));

    let mut between = rule("number", Some("1"), Some("10"));
    between.operator = Some("between".to_string());
    assert!(result_rule("1", &between).valid);
    assert!(result_rule("10", &between).valid);
    assert!(!result_rule("11", &between).valid);
    assert!(!result_rule("NaN", &between).valid);

    let mut unknown = rule("number", Some("1"), None);
    unknown.operator = Some("approximately".to_string());
    let unresolved = result_rule("1", &unknown);
    assert!(!unresolved.valid && unresolved.unresolved);
    assert_eq!(unresolved.reason.as_deref(), Some("invalid_operator"));
}

#[test]
fn integer_rules_reject_decimals_and_text() {
    let integer = rule("integer", None, None);
    for value in ["0", "-7", "100"] {
        assert!(result_rule(value, &integer).valid, "value {value}");
    }
    for value in ["1.5", "abc", ""] {
        assert!(!result_rule(value, &integer).valid, "value {value}");
    }
    let mut bounded = rule("whole", Some("1"), Some("10"));
    bounded.operator = Some("between".to_string());
    assert!(result_rule("10", &bounded).valid);
    assert!(!result_rule("11", &bounded).valid);
}

#[test]
fn list_rules_compare_exactly_against_literal_values() {
    let mut list = rule("list", None, None);
    // A list rule without its literal values is unresolved, never a pass.
    let missing = result_rule("anything", &list);
    assert!(!missing.valid && missing.unresolved);
    assert_eq!(missing.reason.as_deref(), Some("list_unresolved"));

    list.allowed_values = Some(vec!["Open".to_string(), "Closed".to_string()]);
    list.list_source = Some("literal".to_string());
    assert!(result_rule("Open", &list).valid);
    assert!(result_rule("Closed", &list).valid);
    assert!(!result_rule("Pending", &list).valid);
    assert_eq!(result_rule("Pending", &list).reason.as_deref(), Some("not_in_list"));
    assert!(!result_rule("open", &list).valid);
    assert!(!result_rule("", &list).valid);

    // A dynamic list source is reported as unresolved instead of flattened.
    list.list_source = Some("range".to_string());
    let dynamic = result_rule("Open", &list);
    assert!(!dynamic.valid && dynamic.unresolved);
    assert_eq!(dynamic.reason.as_deref(), Some("list_unresolved"));
}

#[test]
fn blank_values_follow_the_allow_blank_policy() {
    let mut list = rule("list", None, None);
    list.allowed_values = Some(vec!["red".to_string(), "green".to_string()]);
    let forbidden = result_rule("", &list);
    assert!(!forbidden.valid);
    assert_eq!(forbidden.reason.as_deref(), Some("blank_not_allowed"));
    list.allow_blank = true;
    let blank = result_rule("", &list);
    assert!(blank.valid, "allowBlank keeps an empty cell valid");
    assert_eq!(blank.error_message, None);
    assert!(result_rule("red", &list).valid);
    assert!(!result_rule("blue", &list).valid);
}

#[test]
fn date_rules_parse_iso_dates_and_honour_bounds() {
    let unbounded = rule("date", None, None);
    assert!(result_rule("2024-02-29", &unbounded).valid);
    assert!(!result_rule("29/02/2026", &unbounded).valid);
    assert_eq!(result_rule("29/02/2026", &unbounded).reason.as_deref(), Some("not_a_date"));
    assert!(!result_rule("2025-02-29", &unbounded).valid);

    let bounded = rule("date", Some("2026-01-01"), Some("2026-12-31"));
    assert!(result_rule("2026-01-01", &bounded).valid);
    assert!(result_rule("2026-12-31", &bounded).valid);
    assert!(!result_rule("2025-12-31", &bounded).valid);
    assert!(!result_rule("2027-01-01", &bounded).valid);
}

#[test]
fn text_length_rules_count_characters_not_bytes() {
    let bounded = rule("text_length", Some("2"), Some("4"));
    for value in ["ab", "abcd", "éé", "ação"] {
        assert!(result_rule(value, &bounded).valid, "value {value}");
    }
    for value in ["a", "abcde"] {
        assert!(!result_rule(value, &bounded).valid, "value {value}");
    }
}

#[test]
fn unsupported_rules_unresolved_and_failures_carry_a_message() {
    assert!(result_rule("anything", &rule("any", None, None)).valid);
    assert!(result_rule("anything", &rule("", None, None)).valid);

    let custom = result_rule("anything", &rule("custom", None, None));
    assert!(!custom.valid && custom.unresolved);
    assert_eq!(custom.reason.as_deref(), Some("unsupported_rule_kind"));

    let result = result_rule("abc", &rule("number", None, None));
    assert!(!result.valid);
    assert_eq!(result.error_message.as_deref(), Some("Invalid value"));

    let mut custom = rule("number", None, None);
    custom.error_message = Some("Numbers only".to_string());
    assert_eq!(
        result_rule("abc", &custom).error_message.as_deref(),
        Some("Numbers only")
    );
    assert_eq!(result_rule("1", &custom).error_message, None);
}

#[test]
fn advisory_rules_report_the_violation_without_becoming_blocking() {
    let mut list = rule("list", None, None);
    list.allowed_values = Some(vec!["Open".to_string(), "Closed".to_string()]);
    list.list_source = Some("literal".to_string());
    list.advisory = true;
    let result = result_rule("Pending", &list);
    assert!(!result.valid, "the violation is still reported");
    assert!(result.advisory, "the rule stays advisory");
    assert_eq!(result.reason.as_deref(), Some("not_in_list"));
    assert_eq!(
        botsheet_core::types::evaluate_validation_rule(
            &list,
            &botsheet_core::engine::CellValue::parse("Pending")
        ),
        botsheet_core::types::RuleOutcome::Rejected {
            reason: "not_in_list",
            message: Some("Invalid value".to_string()),
            advisory: true,
        }
    );
}

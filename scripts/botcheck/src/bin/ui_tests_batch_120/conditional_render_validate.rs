use super::conditional_render_model::*;
use std::collections::HashMap;

#[test]
fn conditional_render_validate_edit_enforces_types_and_localized_fallback() {
    let mut validations = HashMap::new();
    validations.insert(
        (0, 0),
        Validation {
            validation_type: "number".to_string(),
            error_message: s("<numErr>"),
            ..Validation::default()
        },
    );
    validations.insert(
        (0, 1),
        Validation { validation_type: "integer".to_string(), ..Validation::default() },
    );
    validations.insert(
        (0, 2),
        Validation {
            validation_type: "list".to_string(),
            allowed_values: vec!["A".to_string(), "B".to_string()],
            ..Validation::default()
        },
    );
    validations.insert(
        (0, 3),
        Validation { validation_type: "date".to_string(), ..Validation::default() },
    );
    validations.insert(
        (0, 4),
        Validation {
            validation_type: "text_length".to_string(),
            value1: Some(2),
            value2: Some(4),
            ..Validation::default()
        },
    );
    validations.insert(
        (0, 5),
        Validation { validation_type: "custom".to_string(), ..Validation::default() },
    );
    let mut calls = Vec::new();
    assert_eq!(
        validate_edit(&validations, 0, 0, "abc", &mut calls),
        (false, s("<numErr>"))
    );
    assert_eq!(validate_edit(&validations, 0, 0, "12.5", &mut calls), (true, None));
    assert!(!validate_edit(&validations, 0, 1, "3.2", &mut calls).0);
    assert!(!validate_edit(&validations, 0, 2, "C", &mut calls).0);
    assert!(validate_edit(&validations, 0, 2, "A", &mut calls).0);
    assert!(validate_edit(&validations, 0, 3, "2026-01-15", &mut calls).0);
    assert!(!validate_edit(&validations, 0, 3, "15/01/2026", &mut calls).0);
    assert!(validate_edit(&validations, 0, 4, "abc", &mut calls).0);
    assert!(!validate_edit(&validations, 0, 4, "a", &mut calls).0);
    assert!(validate_edit(&validations, 0, 5, "anything", &mut calls).0);
    assert_eq!(validate_edit(&validations, 2, 2, "x", &mut calls), (true, None));
    calls.clear();
    let defaulted = validate_edit(&validations, 0, 1, "3.2", &mut calls);
    assert!(!defaulted.0);
    assert!(!calls.is_empty(), "t() must be consulted for the default message");
    match calls.last() {
        Some((key, fallback)) => {
            assert_eq!(key.as_str(), "sheet-invalid-value");
            assert_eq!(defaulted.1.as_deref(), Some(fallback.as_str()));
        }
        None => assert!(false, "missing i18n call"),
    }
}


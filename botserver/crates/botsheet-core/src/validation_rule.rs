//! Bridges the stored/request `ValidationRule` type and typed `CellValue`
//! onto the dependency-free evaluator in [`crate::validation`].

use crate::engine::CellValue;
use crate::types::ValidationRule;
use crate::validation::{
    evaluate_cell_rule, normalize_kind, normalize_operator, NormalizedRule, RuleOutcome, RuleValue,
};

/// Converts a typed engine cell value into the evaluator's portable value.
pub fn rule_value(value: &CellValue) -> RuleValue {
    match value {
        CellValue::Empty => RuleValue::Empty,
        CellValue::Number(number) => RuleValue::Number(*number),
        CellValue::Text(text) => RuleValue::Text(text.clone()),
        CellValue::Bool(flag) => RuleValue::Bool(*flag),
        CellValue::Error(error) => RuleValue::Error(error.clone()),
    }
}

/// Normalizes a stored validation rule once, keeping unsupported kinds and
/// dynamic list sources explicit instead of flattening them.
pub fn normalize_validation_rule(rule: &ValidationRule) -> NormalizedRule {
    let allowed = rule.allowed_values.as_deref();
    let kind = normalize_kind(
        &rule.validation_type,
        allowed,
        rule.list_source.as_deref(),
    );
    NormalizedRule {
        kind,
        operator: normalize_operator(rule.operator.as_deref()),
        value1: rule.value1.clone(),
        value2: rule.value2.clone(),
        advisory: rule.advisory,
        error_message: rule.error_message.clone(),
    }
}

/// Evaluates a stored rule against a typed proposed value using the rule's
/// blank policy. Formula results are evaluated by the caller first.
pub fn evaluate_validation_rule(rule: &ValidationRule, value: &CellValue) -> RuleOutcome {
    let normalized = normalize_validation_rule(rule);
    let proposed = rule_value(value);
    evaluate_cell_rule(&normalized, &proposed, rule.allow_blank)
}

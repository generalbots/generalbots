//! Pure cell-validation evaluator shared by the native server and the
//! browser WASM module (#4834).
//!
//! This module deliberately depends on nothing outside `std`: the same source
//! is compiled into `botsheet-core` and into the standalone
//! `botsheet-core/validation-wasm` leaf crate for `wasm32-unknown-unknown`.
//! Rule normalization happens before evaluation so unsupported kinds/operators
//! are reported as unresolved instead of being coerced into a different rule.

use std::fmt;

#[path = "validation_ops.rs"]
mod ops;
use ops::{check_date, check_length, check_number, numeric_value, parse_iso_date};

/// Normalized comparison operator. `Any` keeps the legacy min/max bound
/// semantics for number/integer/date/text_length rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleOperator {
    Any,
    Between,
    NotBetween,
    GreaterThan,
    GreaterThanOrEqual,
    LessThan,
    LessThanOrEqual,
    Equal,
    NotEqual,
    Unsupported,
}

/// Normalized rule kind. Unsupported or missing rule data stays explicit.
#[derive(Debug, Clone, PartialEq)]
pub enum RuleKind {
    Any,
    List { allowed: Vec<String> },
    Number,
    Integer,
    Date,
    TextLength,
    Unresolved { code: &'static str, detail: &'static str },
}

/// Rule input after mapping the stored/request shape onto the pure evaluator.
#[derive(Debug, Clone, PartialEq)]
pub struct NormalizedRule {
    pub kind: RuleKind,
    pub operator: RuleOperator,
    pub value1: Option<String>,
    pub value2: Option<String>,
    pub advisory: bool,
    pub error_message: Option<String>,
}

impl Default for NormalizedRule {
    fn default() -> Self {
        Self {
            kind: RuleKind::Any,
            operator: RuleOperator::Any,
            value1: None,
            value2: None,
            advisory: false,
            error_message: None,
        }
    }
}

/// Decision returned by [`evaluate_cell_rule`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleOutcome {
    Accepted,
    Rejected {
        reason: &'static str,
        message: Option<String>,
        advisory: bool,
    },
    Unresolved {
        reason: &'static str,
        message: String,
    },
}

impl RuleOutcome {
    pub fn is_accepted(&self) -> bool {
        matches!(self, Self::Accepted)
    }

    pub fn is_rejected(&self) -> bool {
        matches!(self, Self::Rejected { .. })
    }

    /// True when the rule refuses the write: a rejected advisory rule is
    /// feedback only, while an unresolved rule fails closed and never passes.
    pub fn is_blocking(&self) -> bool {
        matches!(
            self,
            Self::Rejected {
                advisory: false,
                ..
            } | Self::Unresolved { .. }
        )
    }

    pub fn reason(&self) -> Option<&'static str> {
        match self {
            Self::Accepted => None,
            Self::Rejected { reason, .. } | Self::Unresolved { reason, .. } => Some(reason),
        }
    }
}

fn rejected(rule: &NormalizedRule, reason: &'static str) -> RuleOutcome {
    let message = rule
        .error_message
        .clone()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "Invalid value".to_string());
    RuleOutcome::Rejected {
        reason,
        message: Some(message),
        advisory: rule.advisory,
    }
}

/// Typed proposed value, mirroring `botsheet_core::engine::CellValue` without
/// pulling serde or the rest of the engine into the WASM build.
#[derive(Debug, Clone, PartialEq)]
pub enum RuleValue {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Error(String),
}

impl RuleValue {
    pub fn display(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Number(number) => ops::format_number(*number),
            Self::Text(text) => text.clone(),
            Self::Bool(flag) => {
                if *flag {
                    "TRUE".to_string()
                } else {
                    "FALSE".to_string()
                }
            }
            Self::Error(error) => error.clone(),
        }
    }

    pub fn is_blank(&self) -> bool {
        match self {
            Self::Empty => true,
            Self::Text(text) => text.trim().is_empty(),
            Self::Number(_) | Self::Bool(_) | Self::Error(_) => false,
        }
    }
}

/// Evaluates one normalized rule against a typed proposed value with the
/// rule's blank policy. Unsupported kinds/operators and missing required data
/// return `Unresolved`; they never pass automatically.
pub fn evaluate_cell_rule(
    rule: &NormalizedRule,
    value: &RuleValue,
    allow_blank: bool,
) -> RuleOutcome {
    if let RuleKind::Unresolved { code, detail } = &rule.kind {
        return RuleOutcome::Unresolved {
            reason: code,
            message: format!("Validation rule cannot be evaluated: {detail}"),
        };
    }
    if matches!(rule.kind, RuleKind::Any) {
        return RuleOutcome::Accepted;
    }
    // A raw formula candidate reaches the portable evaluator only when the
    // caller could not evaluate it. The native server resolves formulas
    // before calling this function, so an unresolved formula string must fail
    // closed instead of being coerced into `not_a_number` / `not_in_list`.
    if let RuleValue::Text(text) = value {
        if text.trim_start().starts_with('=') {
            let detail = "formula values are evaluated by the native server";
            return RuleOutcome::Unresolved {
                reason: "formula_requires_native",
                message: format!("Validation rule cannot be evaluated: {detail}"),
            };
        }
    }
    if value.is_blank() {
        return if allow_blank {
            RuleOutcome::Accepted
        } else {
            rejected(rule, "blank_not_allowed")
        };
    }
    match &rule.kind {
        RuleKind::List { allowed } => {
            let text = value.display();
            if allowed.iter().any(|item| item == &text) {
                RuleOutcome::Accepted
            } else {
                rejected(rule, "not_in_list")
            }
        }
        RuleKind::Number => match numeric_value(value) {
            Some(number) => match check_number(rule, number) {
                Ok(true) => RuleOutcome::Accepted,
                Ok(false) => rejected(rule, "out_of_range"),
                Err((reason, detail)) => RuleOutcome::Unresolved {
                    reason,
                    message: format!("Validation rule cannot be evaluated: {detail}"),
                },
            },
            None => rejected(rule, "not_a_number"),
        },
        RuleKind::Integer => match numeric_value(value) {
            Some(number) if number.fract() == 0.0 => match check_number(rule, number) {
                Ok(true) => RuleOutcome::Accepted,
                Ok(false) => rejected(rule, "out_of_range"),
                Err((reason, detail)) => RuleOutcome::Unresolved {
                    reason,
                    message: format!("Validation rule cannot be evaluated: {detail}"),
                },
            },
            Some(_) => rejected(rule, "not_an_integer"),
            None => rejected(rule, "not_an_integer"),
        },
        RuleKind::Date => {
            let text = value.display();
            if parse_iso_date(text.trim()).is_none() {
                return rejected(rule, "not_a_date");
            }
            match check_date(rule, &text) {
                Ok(true) => RuleOutcome::Accepted,
                Ok(false) => rejected(rule, "out_of_range"),
                Err((reason, detail)) => RuleOutcome::Unresolved {
                    reason,
                    message: format!("Validation rule cannot be evaluated: {detail}"),
                },
            }
        }
        RuleKind::TextLength => {
            let length = value.display().chars().count();
            match check_length(rule, length) {
                Ok(true) => RuleOutcome::Accepted,
                Ok(false) => rejected(rule, "out_of_range"),
                Err((reason, detail)) => RuleOutcome::Unresolved {
                    reason,
                    message: format!("Validation rule cannot be evaluated: {detail}"),
                },
            }
        }
        RuleKind::Any | RuleKind::Unresolved { .. } => RuleOutcome::Accepted,
    }
}

/// Normalizes an operator token from the stored rule or the request payload.
pub fn normalize_operator(raw: Option<&str>) -> RuleOperator {
    let Some(text) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return RuleOperator::Any;
    };
    match text.to_ascii_lowercase().as_str() {
        "any" | "none" => RuleOperator::Any,
        "between" | "betweeninclusive" => RuleOperator::Between,
        "notbetween" => RuleOperator::NotBetween,
        ">" | "greaterthan" => RuleOperator::GreaterThan,
        ">=" | "greaterthanorequal" | "greaterequal" | "greaterthanorequalto" => {
            RuleOperator::GreaterThanOrEqual
        }
        "<" | "lessthan" => RuleOperator::LessThan,
        "<=" | "lessthanorequal" | "lessequal" | "lessthanorequalto" => {
            RuleOperator::LessThanOrEqual
        }
        "=" | "==" | "equal" | "equalto" => RuleOperator::Equal,
        "<>" | "!=" | "notequal" | "notequalto" => RuleOperator::NotEqual,
        _ => RuleOperator::Unsupported,
    }
}

/// Maps a stored validation type token to a normalized rule kind.
pub fn normalize_kind(
    validation_type: &str,
    allowed_values: Option<&[String]>,
    list_source: Option<&str>,
) -> RuleKind {
    let kind = validation_type.trim().to_ascii_lowercase();
    match kind.as_str() {
        "" | "any" | "none" => RuleKind::Any,
        "number" | "decimal" => RuleKind::Number,
        "integer" | "whole" => RuleKind::Integer,
        "date" => RuleKind::Date,
        "text_length" | "textlength" => RuleKind::TextLength,
        "list" => {
            let dynamic_source = list_source
                .map(str::trim)
                .map(str::to_ascii_lowercase)
                .is_some_and(|source| {
                    !source.is_empty() && source != "literal" && source != "none"
                });
            if dynamic_source {
                return RuleKind::Unresolved {
                    code: "list_unresolved",
                    detail: "dynamic list source requires native evaluation",
                };
            }
            match allowed_values {
                Some(values) => RuleKind::List {
                    allowed: values.to_vec(),
                },
                None => RuleKind::Unresolved {
                    code: "list_unresolved",
                    detail: "list rule has no literal values",
                },
            }
        }
        _ => RuleKind::Unresolved {
            code: "unsupported_rule_kind",
            detail: "unsupported validation rule type",
        },
    }
}

impl fmt::Display for RuleOutcome {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Accepted => formatter.write_str("accepted"),
            Self::Rejected { reason, .. } => write!(formatter, "rejected:{reason}"),
            Self::Unresolved { reason, .. } => write!(formatter, "unresolved:{reason}"),
        }
    }
}

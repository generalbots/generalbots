//! Numeric/date/length comparison helpers for the pure validation evaluator.
//! Split from `validation.rs` so both stay under the file-size limit; the
//! module depends only on `std` and the parent evaluator types.

use super::{NormalizedRule, RuleOperator, RuleValue};

pub(super) fn format_number(number: f64) -> String {
    if number.fract() == 0.0 {
        format!("{number:.0}")
    } else {
        let abs = number.abs();
        if abs > 0.0 && abs < 1e-9 {
            format!("{number:e}")
        } else {
            let text = format!("{number:.9}");
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        }
    }
}

pub(super) fn bound_text(value: &Option<String>) -> Option<&str> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

pub(super) fn parse_finite(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|number| number.is_finite())
}

pub(super) fn compare_number(operator: RuleOperator, value: f64, left: f64, right: Option<f64>) -> Option<bool> {
    let other = right.unwrap_or(left);
    match operator {
        RuleOperator::Any => {
            let lower_ok = value >= left;
            let upper_ok = right.map_or(true, |limit| value <= limit);
            Some(lower_ok && upper_ok)
        }
        RuleOperator::Between => Some(value >= left && value <= other),
        RuleOperator::NotBetween => Some(value < left || value > other),
        RuleOperator::GreaterThan => Some(value > left),
        RuleOperator::GreaterThanOrEqual => Some(value >= left),
        RuleOperator::LessThan => Some(value < left),
        RuleOperator::LessThanOrEqual => Some(value <= left),
        RuleOperator::Equal => Some(value == left),
        RuleOperator::NotEqual => Some(value != left),
        RuleOperator::Unsupported => None,
    }
}

pub(super) fn check_number(rule: &NormalizedRule, value: f64) -> Result<bool, (&'static str, &'static str)> {
    match rule.operator {
        RuleOperator::Unsupported => Err(("invalid_operator", "unknown rule operator")),
        RuleOperator::Any => {
            let min = match bound_text(&rule.value1) {
                Some(text) => Some(
                    parse_finite(text).ok_or(("invalid_bound", "numeric bound is not a number"))?,
                ),
                None => None,
            };
            let max = match bound_text(&rule.value2) {
                Some(text) => Some(
                    parse_finite(text).ok_or(("invalid_bound", "numeric bound is not a number"))?,
                ),
                None => None,
            };
            let mut valid = true;
            if let Some(limit) = min {
                valid = valid && value >= limit;
            }
            if let Some(limit) = max {
                valid = valid && value <= limit;
            }
            Ok(valid)
        }
        RuleOperator::Between | RuleOperator::NotBetween => {
            let first_text = bound_text(&rule.value1)
                .ok_or(("missing_bound", "lower bound is required for this operator"))?;
            let second_text = bound_text(&rule.value2)
                .ok_or(("missing_bound", "upper bound is required for this operator"))?;
            let first = parse_finite(first_text)
                .ok_or(("invalid_bound", "numeric bound is not a number"))?;
            let second = parse_finite(second_text)
                .ok_or(("invalid_bound", "numeric bound is not a number"))?;
            compare_number(rule.operator, value, first, Some(second))
                .ok_or(("invalid_operator", "unknown rule operator"))
        }
        _ => {
            let first_text = bound_text(&rule.value1)
                .ok_or(("missing_bound", "comparison value is required for this operator"))?;
            let first = parse_finite(first_text)
                .ok_or(("invalid_bound", "numeric bound is not a number"))?;
            compare_number(rule.operator, value, first, None)
                .ok_or(("invalid_operator", "unknown rule operator"))
        }
    }
}

pub(super) fn parse_iso_date(text: &str) -> Option<(i32, u32, u32)> {
    let mut parts = text.split('-');
    let year = parts.next()?.parse::<i32>().ok()?;
    let month = parts.next()?.parse::<u32>().ok()?;
    let day = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() || year < 1 || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let limit = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if day > limit {
        return None;
    }
    Some((year, month, day))
}

pub(super) fn compare_date(
    operator: RuleOperator,
    value: (i32, u32, u32),
    left: (i32, u32, u32),
    right: Option<(i32, u32, u32)>,
) -> Option<bool> {
    let other = right.unwrap_or(left);
    let result = match operator {
        RuleOperator::Any => {
            let lower_ok = value >= left;
            let upper_ok = right.map_or(true, |limit| value <= limit);
            lower_ok && upper_ok
        }
        RuleOperator::Between => value >= left && value <= other,
        RuleOperator::NotBetween => value < left || value > other,
        RuleOperator::GreaterThan => value > left,
        RuleOperator::GreaterThanOrEqual => value >= left,
        RuleOperator::LessThan => value < left,
        RuleOperator::LessThanOrEqual => value <= left,
        RuleOperator::Equal => value == left,
        RuleOperator::NotEqual => value != left,
        RuleOperator::Unsupported => return None,
    };
    Some(result)
}

pub(super) fn check_date(rule: &NormalizedRule, value: &str) -> Result<bool, (&'static str, &'static str)> {
    let Some(date) = parse_iso_date(value.trim()) else {
        return Ok(false);
    };
    match rule.operator {
        RuleOperator::Unsupported => Err(("invalid_operator", "unknown rule operator")),
        RuleOperator::Any => {
            let min = match bound_text(&rule.value1) {
                Some(text) => Some(
                    parse_iso_date(text).ok_or(("invalid_bound", "date bound is not ISO YYYY-MM-DD"))?,
                ),
                None => None,
            };
            let max = match bound_text(&rule.value2) {
                Some(text) => Some(
                    parse_iso_date(text).ok_or(("invalid_bound", "date bound is not ISO YYYY-MM-DD"))?,
                ),
                None => None,
            };
            let mut valid = true;
            if let Some(limit) = min {
                valid = valid && date >= limit;
            }
            if let Some(limit) = max {
                valid = valid && date <= limit;
            }
            Ok(valid)
        }
        RuleOperator::Between | RuleOperator::NotBetween => {
            let first_text = bound_text(&rule.value1)
                .ok_or(("missing_bound", "lower bound is required for this operator"))?;
            let second_text = bound_text(&rule.value2)
                .ok_or(("missing_bound", "upper bound is required for this operator"))?;
            let first = parse_iso_date(first_text)
                .ok_or(("invalid_bound", "date bound is not ISO YYYY-MM-DD"))?;
            let second = parse_iso_date(second_text)
                .ok_or(("invalid_bound", "date bound is not ISO YYYY-MM-DD"))?;
            compare_date(rule.operator, date, first, Some(second))
                .ok_or(("invalid_operator", "unknown rule operator"))
        }
        _ => {
            let first_text = bound_text(&rule.value1)
                .ok_or(("missing_bound", "comparison value is required for this operator"))?;
            let first = parse_iso_date(first_text)
                .ok_or(("invalid_bound", "date bound is not ISO YYYY-MM-DD"))?;
            compare_date(rule.operator, date, first, None)
                .ok_or(("invalid_operator", "unknown rule operator"))
        }
    }
}

pub(super) fn parse_length_bound(text: Option<&str>) -> Result<Option<usize>, (&'static str, &'static str)> {
    match text {
        None => Ok(None),
        Some(value) => value
            .parse::<usize>()
            .map(Some)
            .map_err(|_| ("invalid_bound", "length bound is not a non-negative integer")),
    }
}

pub(super) fn check_length(rule: &NormalizedRule, length: usize) -> Result<bool, (&'static str, &'static str)> {
    let len = length as f64;
    let first = parse_length_bound(bound_text(&rule.value1))?;
    match rule.operator {
        RuleOperator::Unsupported => Err(("invalid_operator", "unknown rule operator")),
        RuleOperator::Any => {
            let second = parse_length_bound(bound_text(&rule.value2))?;
            let valid = first.map_or(true, |limit| length >= limit)
                && second.map_or(true, |limit| length <= limit);
            Ok(valid)
        }
        RuleOperator::Between | RuleOperator::NotBetween => {
            let low = first.ok_or(("missing_bound", "lower length bound is required for this operator"))? as f64;
            let second = parse_length_bound(bound_text(&rule.value2))?
                .ok_or(("missing_bound", "upper length bound is required for this operator"))? as f64;
            compare_number(rule.operator, len, low, Some(second))
                .ok_or(("invalid_operator", "unknown rule operator"))
        }
        _ => {
            let limit = first
                .ok_or(("missing_bound", "length comparison value is required for this operator"))?
                as f64;
            compare_number(rule.operator, len, limit, None)
                .ok_or(("invalid_operator", "unknown rule operator"))
        }
    }
}

pub(super) fn numeric_value(value: &RuleValue) -> Option<f64> {
    match value {
        RuleValue::Number(number) => Some(*number).filter(|number| number.is_finite()),
        RuleValue::Text(text) => parse_finite(text.trim()),
        RuleValue::Empty | RuleValue::Bool(_) | RuleValue::Error(_) => None,
    }
}


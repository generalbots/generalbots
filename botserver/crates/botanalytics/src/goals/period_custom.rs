//! Field and overlap validation of a custom period (#3250).
//!
//! Pure: no connection, so the rules the API enforces are executed by tests
//! without a database. A refusal is always a machine code plus the payload
//! field, which the client renders as a field-level message.

use chrono::NaiveDate;

use super::period_rule::{invalid_period, validate_timezone, ROLLING_PREFIX};
use super::*;

/// `okr_periods.period_key` is `VARCHAR(50)`.
pub const PERIOD_KEY_MAX: usize = 50;
/// `okr_periods.label` is `VARCHAR(200)`.
pub const PERIOD_LABEL_MAX: usize = 200;

/// Words a custom key may not use: `current` is the resolver alias and `all`
/// would read like an unfiltered query.
pub const RESERVED_KEYS: [&str; 2] = ["current", "all"];

/// Normalize and validate a custom period key. Keys are lowercase and stable
/// forever; an empty, reserved, over-long or malformed key is refused.
pub fn validate_key(raw: &str) -> Result<String, GoalsError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(invalid_period("key_required", "key"));
    }
    let key = trimmed.to_ascii_lowercase();
    if key.starts_with(ROLLING_PREFIX) {
        // A rolling key is the canonical rule; it is registered by `rule`, not
        // by a free-form key.
        return Err(invalid_period("key_reserved", "key"));
    }
    if RESERVED_KEYS.contains(&key.as_str()) {
        return Err(invalid_period("key_reserved", "key"));
    }
    if key.len() > PERIOD_KEY_MAX {
        return Err(invalid_period("key_too_long", "key"));
    }
    let mut characters = key.chars();
    let starts_well = characters
        .next()
        .is_some_and(|first| first.is_ascii_alphanumeric());
    let rest_well = characters.all(|character| {
        character.is_ascii_alphanumeric() || character == '-' || character == '_' || character == '.'
    });
    if !starts_well || !rest_well {
        return Err(invalid_period("key_charset", "key"));
    }
    Ok(key)
}

/// A label is required and bounded; it is display text, never an identifier.
pub fn validate_label(raw: &str) -> Result<String, GoalsError> {
    let label = raw.trim();
    if label.is_empty() {
        return Err(invalid_period("label_required", "label"));
    }
    if label.chars().count() > PERIOD_LABEL_MAX {
        return Err(invalid_period("label_too_long", "label"));
    }
    Ok(label.to_string())
}

/// `end` must be strictly after `start`; a single-day or inverted range is
/// refused with the field that is wrong.
pub fn validate_custom_range(start: NaiveDate, end: NaiveDate) -> Result<(), GoalsError> {
    if end <= start {
        return Err(invalid_period("range_inverted", "end_date"));
    }
    Ok(())
}

/// A validated custom period, ready to be stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomPeriodInput {
    pub key: String,
    pub label: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub timezone: String,
}

impl CustomPeriodInput {
    /// Validate the four user fields in a fixed order, so the first reported
    /// field error is deterministic.
    pub fn validate(
        key: &str,
        label: &str,
        start: NaiveDate,
        end: NaiveDate,
        timezone: &str,
    ) -> Result<Self, GoalsError> {
        let key = validate_key(key)?;
        let label = validate_label(label)?;
        validate_custom_range(start, end)?;
        let timezone = validate_timezone(timezone)?;
        Ok(Self {
            key,
            label,
            start_date: start,
            end_date: end,
            timezone,
        })
    }
}

/// Inclusive overlap of two date ranges.
#[must_use]
pub fn spans_overlap(
    a_start: NaiveDate,
    a_end: NaiveDate,
    b_start: NaiveDate,
    b_end: NaiveDate,
) -> bool {
    a_start <= b_end && b_start <= a_end
}

/// The key of the registered period `[start, end]` collides with, if any.
/// `exclude` skips the row being edited.
#[must_use]
pub fn find_overlap<'a>(
    start: NaiveDate,
    end: NaiveDate,
    existing: impl IntoIterator<Item = (&'a str, NaiveDate, NaiveDate)>,
    exclude: Option<&str>,
) -> Option<String> {
    existing
        .into_iter()
        .filter(|(key, _, _)| match exclude {
            Some(skip) => !key.eq_ignore_ascii_case(skip),
            None => true,
        })
        .find(|(_, other_start, other_end)| spans_overlap(start, end, *other_start, *other_end))
        .map(|(key, _, _)| key.to_string())
}

/// A period key identifies a period forever. The body may echo the key it is
/// editing; a different value is the typed `period_key_immutable` refusal.
pub fn ensure_key_immutable(stored: &str, requested: Option<&str>) -> Result<(), GoalsError> {
    match requested.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) if !value.eq_ignore_ascii_case(stored) => {
            Err(GoalsError::PeriodKeyImmutable {
                key: stored.to_string(),
            })
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "period_custom_tests.rs"]
mod period_custom_tests;

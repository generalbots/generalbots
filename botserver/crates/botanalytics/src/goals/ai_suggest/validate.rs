//! Raw answer types, JSON envelope reading and field validation (#3252).
//!
//! Split from `contract.rs` so extraction, validation and ranking each stay
//! small. Everything here is pure: a parsed JSON value in, a normalized
//! [`ValidSuggestion`] (or a machine-label rejection) out.

use super::contract::ContractError;
use super::prompt::{MAX_KEY_RESULTS, MIN_KEY_RESULTS};
use super::*;

#[derive(Debug, Default, serde::Deserialize)]
struct RawSuggestion {
    #[serde(default)]
    objective: Option<RawObjective>,
    #[serde(default, alias = "keyResults", alias = "krs")]
    key_results: Vec<RawKeyResult>,
    #[serde(default)]
    rationale: Option<String>,
}

#[derive(Debug, Default, serde::Deserialize)]
struct RawObjective {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Debug, Default, serde::Deserialize)]
struct RawKeyResult {
    #[serde(default)]
    title: Option<String>,
    #[serde(default, alias = "type", alias = "metric")]
    metric_type: Option<String>,
    #[serde(default, alias = "target_value", alias = "suggested_target")]
    target: Option<f64>,
    #[serde(default)]
    unit: Option<String>,
    #[serde(default)]
    weight: Option<f32>,
    #[serde(default, alias = "scoringType")]
    scoring_type: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default, alias = "startValue")]
    start_value: Option<f64>,
}

/// Most raw suggestions one answer may carry before the contract rejects it.
/// Kept above `MAX_SUGGESTIONS` so duplicate filtering can still leave a full
/// bounded cascade for more than three departments.
const MAX_RAW_SUGGESTIONS: usize = 24;
/// Upper bound of a numeric target, so a typo cannot poison a score.
const MAX_TARGET_ABS: f64 = 1.0e12;

/// One validated suggestion before it is ranked.
#[derive(Debug, Clone)]
pub(crate) struct ValidSuggestion {
    pub(crate) objective: ObjectiveTemplate,
    pub(crate) key_results: Vec<KeyResultTemplate>,
    pub(crate) rationale: String,
}

/// Turns one parsed JSON value into the raw suggestions it carries.
///
/// Accepts `{"suggestions": [...]}`, `{"objectives": [...]}`, a single
/// objective object, or a bare array. An object with neither key is not an
/// answer (a prose fragment may parse as JSON), so the extractor's next
/// candidate gets a chance.
fn raw_suggestions(value: serde_json::Value) -> Result<Vec<RawSuggestion>, ContractError> {
    let suggestions = match value {
        serde_json::Value::Array(items) => items,
        serde_json::Value::Object(mut object) => {
            match object
                .remove("suggestions")
                .or_else(|| object.remove("objectives"))
            {
                Some(serde_json::Value::Array(items)) => items,
                Some(single @ serde_json::Value::Object(_)) => vec![single],
                _ => return Err(ContractError::new("suggestions_missing")),
            }
        }
        _ => return Err(ContractError::new("unreadable_json")),
    };
    if suggestions.is_empty() {
        return Err(ContractError::new("no_suggestions"));
    }
    if suggestions.len() > MAX_RAW_SUGGESTIONS {
        return Err(ContractError::new("too_many_suggestions"));
    }
    suggestions
        .into_iter()
        .map(|item| {
            serde_json::from_value::<RawSuggestion>(item)
                .map_err(|_| ContractError::new("unreadable_suggestion"))
        })
        .collect()
}

/// Parses and validates one extracted candidate.
///
/// `None` means the candidate is not JSON at all; `Some(Err(..))` means it
/// parsed but its suggestions do not satisfy the contract. The raw envelope
/// types stay private to this module.
pub(crate) fn validate_candidate(
    candidate: &str,
) -> Option<Result<Vec<ValidSuggestion>, ContractError>> {
    let value: serde_json::Value = serde_json::from_str(candidate).ok()?;
    Some(raw_suggestions(value).and_then(|items| {
        let mut validated = Vec::with_capacity(items.len());
        for item in items {
            validated.push(validate_suggestion(item)?);
        }
        Ok(validated)
    }))
}

fn clean_title(raw: Option<&str>, reason: &'static str) -> Result<String, ContractError> {
    let title = raw.map(str::trim).unwrap_or_default();
    if title.chars().count() < 3 || title.chars().count() > 200 {
        return Err(ContractError::new(reason));
    }
    Ok(title.to_string())
}

/// Strict metric parse: an unknown label is a contract failure, not a silent
/// `Number`.
fn parse_metric(label: Option<&str>) -> Result<MetricType, ContractError> {
    match label
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("number") | None => Ok(MetricType::Number),
        Some("percentage") => Ok(MetricType::Percentage),
        Some("currency") => Ok(MetricType::Currency),
        Some("boolean") => Ok(MetricType::Boolean),
        Some(_) => Err(ContractError::new("metric_type_unknown")),
    }
}

/// Strict scoring parse (the template library defaults to `Linear`; a typo from
/// a model must be repaired instead of silently scoring as growth).
fn parse_scoring(label: Option<&str>, metric: &MetricType) -> Result<ScoringType, ContractError> {
    match label
        .map(|value| value.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("linear") | None => Ok(ScoringType::Linear),
        Some("percentage") => Ok(ScoringType::Percentage),
        Some("inverse") => Ok(ScoringType::Inverse),
        Some("binary") => Ok(ScoringType::Binary),
        // A boolean is binary by nature; accept the omission.
        Some("") if matches!(metric, MetricType::Boolean) => Ok(ScoringType::Binary),
        Some(_) => Err(ContractError::new("scoring_type_unknown")),
    }
}

fn clean_unit(raw: Option<&str>, metric: &MetricType) -> Result<Option<String>, ContractError> {
    let unit = raw.map(str::trim).filter(|value| !value.is_empty());
    match metric {
        MetricType::Percentage | MetricType::Currency => match unit {
            Some(unit) => Ok(Some(super::prompt::truncate(unit, 24))),
            None => Err(ContractError::new("unit_missing")),
        },
        MetricType::Number | MetricType::Boolean => {
            Ok(unit.map(|unit| super::prompt::truncate(unit, 24)))
        }
    }
}

fn validate_key_result(raw: &RawKeyResult) -> Result<KeyResultTemplate, ContractError> {
    let title = clean_title(raw.title.as_deref(), "key_result_title")?;
    let metric_type = parse_metric(raw.metric_type.as_deref())?;
    let target = raw
        .target
        .filter(|value| value.is_finite() && value.abs() <= MAX_TARGET_ABS)
        .ok_or_else(|| ContractError::new("target_invalid"))?;
    if matches!(&metric_type, MetricType::Boolean) && target != 0.0 && target != 1.0 {
        return Err(ContractError::new("target_invalid"));
    }
    let start_value = raw
        .start_value
        .filter(|value| value.is_finite() && value.abs() <= MAX_TARGET_ABS)
        .unwrap_or(0.0);
    let unit = clean_unit(raw.unit.as_deref(), &metric_type)?;
    let weight = raw
        .weight
        .filter(|value| value.is_finite() && *value > 0.0 && *value <= 100.0)
        .unwrap_or(1.0);
    let scoring_type = parse_scoring(raw.scoring_type.as_deref(), &metric_type)?;
    let description = raw
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| super::prompt::truncate(value, 300));

    Ok(KeyResultTemplate {
        title,
        metric_type,
        suggested_target: Some(target),
        description,
        start_value: Some(start_value),
        unit,
        weight: Some(weight),
        scoring_type: Some(scoring_type),
    })
}

fn validate_suggestion(raw: RawSuggestion) -> Result<ValidSuggestion, ContractError> {
    let objective = raw
        .objective
        .ok_or_else(|| ContractError::new("objective_missing"))?;
    let title = clean_title(objective.title.as_deref(), "objective_title")?;
    let description = objective
        .description
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| super::prompt::truncate(value, 500))
        .unwrap_or_default();
    if raw.key_results.len() < MIN_KEY_RESULTS {
        return Err(ContractError::new("too_few_key_results"));
    }
    if raw.key_results.len() > MAX_KEY_RESULTS {
        return Err(ContractError::new("too_many_key_results"));
    }
    let key_results = raw
        .key_results
        .iter()
        .map(validate_key_result)
        .collect::<Result<Vec<_>, _>>()?;
    let rationale = raw
        .rationale
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| super::prompt::truncate(value, 400))
        .unwrap_or_default();

    Ok(ValidSuggestion {
        objective: ObjectiveTemplate { title, description },
        key_results,
        rationale,
    })
}

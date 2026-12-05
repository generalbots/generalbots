//! The JSON contract of the AI suggestion endpoint (#3252).
//!
//! The model answers with one object (`{"suggestions": [...]}`) or a bare
//! array. Everything is validated here, offline and without a database:
//!
//! * the JSON slice is located inside an optional markdown fence;
//! * every field is range-checked and normalized into the wire types the
//!   template library already publishes (`ObjectiveTemplate`,
//!   `KeyResultTemplate`);
//! * a suggestion that repeats a tracked objective/key result is dropped, and
//!   the count of dropped duplicates travels with the answer;
//! * a rank score is computed from deterministic signals (fit, novelty,
//!   completeness), never from a number the model invents.
//!
//! A rejected answer is a [`ContractError`] whose `reason` is a machine label:
//! the engine turns it into the repair retry, and a second failure into the
//! typed `ai_invalid_output` refusal.

use std::collections::BTreeSet;

use super::context::{ExistingGoals, ExistingKeyResult, ExistingObjective};
use super::prompt::{MAX_KEY_RESULTS, MIN_KEY_RESULTS};
use super::*;

/// Title similarity at or above which a suggestion counts as a duplicate.
const DUPLICATE_THRESHOLD: f32 = 0.7;
/// Most suggestions one answer may carry before the contract rejects it.
const MAX_RAW_SUGGESTIONS: usize = 6;
/// Upper bound of a numeric target, so a typo cannot poison a score.
const MAX_TARGET_ABS: f64 = 1.0e12;

/// A rejected model answer, carrying a machine label (never prose).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ContractError {
    reason: &'static str,
}

impl ContractError {
    fn new(reason: &'static str) -> Self {
        Self { reason }
    }

    /// Label used by the repair prompt and the refusal details.
    pub(crate) fn reason(self) -> &'static str {
        self.reason
    }
}

impl std::fmt::Display for ContractError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.reason)
    }
}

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

/// One validated suggestion before it is ranked.
#[derive(Debug, Clone)]
struct ValidSuggestion {
    objective: ObjectiveTemplate,
    key_results: Vec<KeyResultTemplate>,
    rationale: String,
}

/// The interpreted answer plus how many duplicates were dropped.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Interpreted {
    pub suggestions: Vec<AISuggestion>,
    pub duplicates_filtered: usize,
}

/// Locates the JSON value inside an answer that may be fenced or chatty.
fn json_slice(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let start = trimmed
        .char_indices()
        .find(|(_, character)| matches!(character, '{' | '['))
        .map(|(index, _)| index)?;
    let end = trimmed
        .char_indices()
        .filter(|(_, character)| matches!(character, '}' | ']'))
        .map(|(index, character)| index + character.len_utf8())
        .last()?;
    (end > start).then(|| &trimmed[start..end])
}

fn parse_raw(raw: &str) -> Result<Vec<RawSuggestion>, ContractError> {
    let slice = json_slice(raw).ok_or_else(|| ContractError::new("unreadable_json"))?;
    let value: serde_json::Value =
        serde_json::from_str(slice).map_err(|_| ContractError::new("unreadable_json"))?;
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

/// Lowercase alphanumeric tokens of length ≥ 3.
fn tokens(text: &str) -> BTreeSet<String> {
    text.split(|character: char| !character.is_alphanumeric())
        .map(|token| token.to_lowercase())
        .filter(|token| token.chars().count() >= 3)
        .collect()
}

/// Jaccard similarity of two titles, `0.0..=1.0`.
pub(crate) fn similarity(left: &str, right: &str) -> f32 {
    let left = tokens(left);
    let right = tokens(right);
    if left.is_empty() || right.is_empty() {
        return 0.0;
    }
    let shared = left.intersection(&right).count() as f32;
    let union = left.union(&right).count() as f32;
    if union == 0.0 {
        0.0
    } else {
        shared / union
    }
}

/// Highest similarity of `title` against anything the workspace already tracks.
fn max_similarity(title: &str, existing: &[String]) -> f32 {
    existing
        .iter()
        .map(|known| similarity(title, known))
        .fold(0.0_f32, f32::max)
}

fn existing_titles(existing: &ExistingGoals) -> Vec<String> {
    existing
        .objectives
        .iter()
        .map(|objective: &ExistingObjective| objective.title.clone())
        .chain(
            existing
                .key_results
                .iter()
                .map(|key_result: &ExistingKeyResult| key_result.title.clone()),
        )
        .collect()
}

/// Deterministic rank score: how well the key results can be measured, how new
/// the objective is, and how complete the answer is.
fn confidence(suggestion: &ValidSuggestion, known: &[String]) -> f32 {
    let measurable = suggestion
        .key_results
        .iter()
        .filter(|key_result| {
            let target = key_result.suggested_target.unwrap_or(0.0);
            let start = key_result.start_value.unwrap_or(0.0);
            let direction_ok = match key_result.scoring_type {
                Some(ScoringType::Inverse) => target < start,
                Some(ScoringType::Binary) => target == 0.0 || target == 1.0,
                _ => target > start,
            };
            let unit_ok = key_result.unit.is_some()
                || matches!(
                    &key_result.metric_type,
                    MetricType::Number | MetricType::Boolean
                );
            direction_ok && unit_ok
        })
        .count();
    let denominator = suggestion.key_results.len().max(1);
    let fit = measurable as f32 / denominator as f32;
    let novelty = 1.0 - max_similarity(&suggestion.objective.title, known);
    let description_score = if suggestion.objective.description.is_empty() {
        0.0
    } else {
        0.5
    };
    let rationale_score = if suggestion.rationale.is_empty() {
        0.0
    } else {
        0.5
    };
    let completeness = description_score + rationale_score;
    let score = 0.35 * fit + 0.35 * novelty + 0.30 * completeness;
    ((score.clamp(0.0, 1.0) * 100.0).round() / 100.0).max(0.0)
}

/// Parses, validates, de-duplicates and ranks one model answer.
pub(crate) fn interpret(
    raw: &str,
    existing: &ExistingGoals,
    source: &str,
    limit: usize,
) -> Result<Interpreted, ContractError> {
    let known = existing_titles(existing);
    let parsed = parse_raw(raw)?;
    let mut validated: Vec<ValidSuggestion> = Vec::with_capacity(parsed.len());
    for suggestion in parsed {
        validated.push(validate_suggestion(suggestion)?);
    }
    let offered = validated.len();

    let mut kept: Vec<ValidSuggestion> = Vec::new();
    for suggestion in validated {
        let duplicate = max_similarity(&suggestion.objective.title, &known) >= DUPLICATE_THRESHOLD
            || kept.iter().any(|other| {
                similarity(&other.objective.title, &suggestion.objective.title)
                    >= DUPLICATE_THRESHOLD
            });
        if !duplicate {
            kept.push(suggestion);
        }
    }
    let duplicates_filtered = offered.saturating_sub(kept.len());

    let mut ranked: Vec<AISuggestion> = kept
        .into_iter()
        .map(|suggestion| AISuggestion {
            confidence: confidence(&suggestion, &known),
            source: source.to_string(),
            objective: suggestion.objective,
            key_results: suggestion.key_results,
            rationale: suggestion.rationale,
        })
        .collect();
    ranked.sort_by(|left, right| {
        right
            .confidence
            .partial_cmp(&left.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    ranked.truncate(limit.clamp(1, super::prompt::MAX_SUGGESTIONS));

    Ok(Interpreted {
        suggestions: ranked,
        duplicates_filtered,
    })
}

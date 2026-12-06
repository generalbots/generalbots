//! The JSON contract of the AI suggestion endpoint (#3252).
//!
//! The model answers with one object (`{"suggestions": [...]}`) or a bare
//! array. Everything is validated here, offline and without a database:
//!
//! * the JSON object is recovered from prose/fences (`extract.rs`) and each
//!   candidate is tried until its suggestions validate;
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
use super::extract::json_candidates;
use super::validate::{validate_candidate, ValidSuggestion};
use super::*;

/// Title similarity at or above which a suggestion counts as a duplicate.
const DUPLICATE_THRESHOLD: f32 = 0.7;

/// The interpreted answer plus how many duplicates were dropped.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Interpreted {
    pub suggestions: Vec<AISuggestion>,
    pub duplicates_filtered: usize,
}

/// A rejected model answer, carrying a machine label (never prose).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ContractError {
    reason: &'static str,
}

impl ContractError {
    pub(crate) fn new(reason: &'static str) -> Self {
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
    // Try every JSON candidate the answer offers (whole text, fenced block,
    // balanced object/array in prose) and keep the first one whose suggestions
    // satisfy the contract. A candidate that parses but whose fields are
    // invalid is remembered so the repair retry knows what to fix; only "no
    // candidate carried suggestions at all" is `unreadable_json`.
    let mut validation_error: Option<ContractError> = None;
    let mut validated: Option<Vec<ValidSuggestion>> = None;
    for candidate in json_candidates(raw) {
        match validate_candidate(&candidate) {
            None => continue,
            Some(Ok(valid)) => {
                validated = Some(valid);
                break;
            }
            Some(Err(error)) => {
                validation_error.get_or_insert(error);
            }
        }
    }
    let validated = match validated {
        Some(validated) => validated,
        None => {
            return Err(validation_error.unwrap_or_else(|| ContractError::new("unreadable_json")))
        }
    };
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

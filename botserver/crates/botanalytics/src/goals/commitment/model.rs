//! Pure rules of approved commitments (#4280).
//!
//! Keeping the score/compare/shape rules free of a database lets the 500 → 200
//! example (350 is 50% against 200, 100% against 350, with zero measured
//! improvement) and the deadline/weight/zero-target/closed-period cases share
//! one implementation across preview, approval, list reads and exports.

use super::super::*;
use super::types::*;

/// `f32` rounded to four decimals without clamping, so a negative measurement
/// delta remains visible instead of being silently turned into zero.
pub(crate) fn round_effect(value: f64) -> f32 {
    let rounded = if value.is_finite() {
        (value * 10_000.0).round() / 10_000.0
    } else {
        0.0
    };
    rounded as f32
}

pub(crate) fn decimal_f64(value: &BigDecimal) -> f64 {
    value.to_f64().unwrap_or(0.0)
}

pub(crate) fn decimal_f32(value: &BigDecimal) -> f32 {
    value.to_f32().unwrap_or(1.0)
}

/// Default direction derived from a draft key result: inverse scoring and a
/// lower target than baseline both mean lower-is-better.
pub(crate) fn default_direction(record: &KeyResultRecord) -> CommitmentDirection {
    let lower_scoring = record.scoring_type.eq_ignore_ascii_case("inverse");
    let start = decimal_f64(&record.start_value);
    let target = decimal_f64(&record.target_value);
    if lower_scoring || (target < start && !record.scoring_type.eq_ignore_ascii_case("percentage"))
    {
        CommitmentDirection::LowerIsBetter
    } else {
        CommitmentDirection::HigherIsBetter
    }
}

/// Build the definition a draft key result carries today.
pub(crate) fn definition_from_key_result(
    record: &KeyResultRecord,
    evidence_source: Option<String>,
    project_revision: Option<String>,
) -> CommitmentDefinition {
    CommitmentDefinition {
        baseline: decimal_f64(&record.start_value),
        target_value: decimal_f64(&record.target_value),
        unit: record.unit.clone(),
        measurement_method: record.scoring_type.clone(),
        direction: default_direction(record),
        tolerance: 0.0,
        weight: decimal_f32(&record.weight),
        deadline: record.due_date,
        owner_id: record.owner_id,
        evidence_source,
        project_revision,
    }
}

pub(crate) fn revision_definition(record: &CommitmentRevisionRecord) -> CommitmentDefinition {
    CommitmentDefinition {
        baseline: decimal_f64(&record.baseline),
        target_value: decimal_f64(&record.target_value),
        unit: record.unit.clone(),
        measurement_method: record.measurement_method.clone(),
        direction: CommitmentDirection::from_label(&record.direction),
        tolerance: decimal_f64(&record.tolerance),
        weight: decimal_f32(&record.weight),
        deadline: record.deadline,
        owner_id: record.owner_id,
        evidence_source: record.evidence_source.clone(),
        project_revision: record.project_revision.clone(),
    }
}

pub(crate) fn decimal_from_f64(value: f64) -> BigDecimal {
    BigDecimal::try_from(value).unwrap_or_else(|_| BigDecimal::from(0))
}

/// Scoring semantics of one commitment definition. Tolerance narrows the
/// accepted target band in the metric's own direction; direction maps a linear
/// metric to inverse when lower is better. Zero targets are valid values, not
/// missing data: a lower-is-better zero-defect target reaches 1.0 at zero.
pub(crate) fn definition_score(definition: &CommitmentDefinition, current_value: f64) -> f32 {
    if !current_value.is_finite()
        || !definition.baseline.is_finite()
        || !definition.target_value.is_finite()
        || !definition.tolerance.is_finite()
        || !definition.weight.is_finite()
    {
        return 0.0;
    }
    let tolerance = definition.tolerance.abs();
    let effective_target = if definition.direction.is_lower() {
        definition.target_value + tolerance
    } else {
        definition.target_value - tolerance
    };
    let method = definition.measurement_method.trim().to_ascii_lowercase();
    let scoring = match method.as_str() {
        "percentage" => ScoringType::Percentage,
        "binary" => ScoringType::Binary,
        "inverse" => ScoringType::Inverse,
        "linear" => {
            if definition.direction.is_lower() {
                ScoringType::Inverse
            } else {
                ScoringType::Linear
            }
        }
        _ => {
            if definition.direction.is_lower() {
                ScoringType::Inverse
            } else {
                ScoringType::Linear
            }
        }
    };
    if method == "binary" && definition.direction.is_lower() {
        return if current_value <= effective_target {
            1.0
        } else {
            0.0
        };
    }
    let input = KeyResultScoreInput::new(
        scoring,
        definition.baseline,
        effective_target,
        current_value,
        f64::from(definition.weight),
    );
    key_result_score(&input)
}

/// Standard fields in a stable order for `changed_fields`.
pub(crate) fn changed_fields(
    before: &CommitmentDefinition,
    after: &CommitmentDefinition,
) -> Vec<String> {
    let mut changed = Vec::new();
    if (before.baseline - after.baseline).abs() > 1e-9 {
        changed.push("baseline".to_string());
    }
    if (before.target_value - after.target_value).abs() > 1e-9 {
        changed.push("target_value".to_string());
    }
    if before.unit != after.unit {
        changed.push("unit".to_string());
    }
    if before.measurement_method != after.measurement_method {
        changed.push("measurement_method".to_string());
    }
    if before.direction != after.direction {
        changed.push("direction".to_string());
    }
    if (before.tolerance - after.tolerance).abs() > 1e-9 {
        changed.push("tolerance".to_string());
    }
    if (before.weight - after.weight).abs() > 1e-6 {
        changed.push("weight".to_string());
    }
    if before.deadline != after.deadline {
        changed.push("deadline".to_string());
    }
    if before.owner_id != after.owner_id {
        changed.push("owner_id".to_string());
    }
    if before.evidence_source != after.evidence_source {
        changed.push("evidence_source".to_string());
    }
    if before.project_revision != after.project_revision {
        changed.push("project_revision".to_string());
    }
    changed
}

pub(crate) fn target_changed(before: &CommitmentDefinition, after: &CommitmentDefinition) -> bool {
    (before.target_value - after.target_value).abs() > 1e-9
        || before.direction != after.direction
        || (before.baseline - after.baseline).abs() > 1e-9
        || (before.tolerance - after.tolerance).abs() > 1e-9
}

/// Only the fields stored on `okr_key_results` participate in conflict
/// detection: a check-in moves `current_value`/`updated_at` but must never
/// block a pending definition approval.
pub(crate) fn key_result_matches_definition(
    record: &KeyResultRecord,
    definition: &CommitmentDefinition,
) -> bool {
    (decimal_f64(&record.start_value) - definition.baseline).abs() <= 1e-9
        && (decimal_f64(&record.target_value) - definition.target_value).abs() <= 1e-9
        && record.unit == definition.unit
        && (decimal_f32(&record.weight) - definition.weight).abs() <= 1e-6
        && record.due_date == definition.deadline
        && record.owner_id == definition.owner_id
}

/// Apply a definition to a key-result record in memory. The database writer
/// persists the same mutation inside the approval transaction.
pub(crate) fn apply_definition_to_record(
    record: &KeyResultRecord,
    definition: &CommitmentDefinition,
) -> KeyResultRecord {
    let mut next = record.clone();
    next.start_value = decimal_from_f64(definition.baseline);
    next.target_value = decimal_from_f64(definition.target_value);
    next.unit = definition.unit.clone();
    next.weight = decimal_from_f64(f64::from(definition.weight));
    next.due_date = definition.deadline;
    next.owner_id = definition.owner_id;
    let method = definition.measurement_method.trim().to_ascii_lowercase();
    next.scoring_type = match method.as_str() {
        "percentage" => "percentage".to_string(),
        "binary" => "binary".to_string(),
        "inverse" => "inverse".to_string(),
        "linear" => {
            if definition.direction.is_lower() {
                "inverse".to_string()
            } else {
                "linear".to_string()
            }
        }
        _ => {
            if definition.direction.is_lower() {
                "inverse".to_string()
            } else {
                "linear".to_string()
            }
        }
    };
    next
}

/// A compact JSON snapshot written into `old_value`/`new_value`.
pub(crate) fn definition_activity_value(definition: &CommitmentDefinition) -> serde_json::Value {
    serde_json::json!({
        "baseline": definition.baseline,
        "target_value": definition.target_value,
        "unit": definition.unit,
        "measurement_method": definition.measurement_method,
        "direction": definition.direction.as_str(),
        "tolerance": definition.tolerance,
        "weight": definition.weight,
        "deadline": definition.deadline,
        "owner_id": definition.owner_id,
        "evidence_source": definition.evidence_source,
        "project_revision": definition.project_revision,
    })
}

/// Score comparison for one reading under the original/approved definition.
/// The 500 → 200 example at 350 yields original 0.5, revised 1.0, effective
/// target change +0.5 and measured improvement 0.0.
pub(crate) fn definition_scores(
    original: Option<&CommitmentDefinition>,
    approved: Option<&CommitmentDefinition>,
    proposed: Option<&CommitmentDefinition>,
    current_value: f64,
    previous_original_score: Option<f32>,
) -> (f32, f32, f32, f32, f32) {
    let fallback = approved.or(original).or(proposed);
    let original_score = original
        .or(fallback)
        .map(|definition| definition_score(definition, current_value))
        .unwrap_or(0.0);
    let approved_score = approved
        .or(fallback)
        .map(|definition| definition_score(definition, current_value))
        .unwrap_or(original_score);
    let proposed_score = proposed
        .map(|definition| definition_score(definition, current_value))
        .unwrap_or(approved_score);
    let measurement_improvement = match previous_original_score {
        Some(previous) => round_effect(f64::from(original_score) - f64::from(previous)),
        None => 0.0,
    };
    let target_change_effect = round_effect(f64::from(proposed_score) - f64::from(original_score));
    (
        round_score(f64::from(original_score)),
        round_score(f64::from(approved_score)),
        round_score(f64::from(proposed_score)),
        measurement_improvement,
        target_change_effect,
    )
}

pub(crate) fn valid_date_definition(definition: &CommitmentDefinition) -> bool {
    definition.baseline.is_finite()
        && definition.target_value.is_finite()
        && definition.tolerance.is_finite()
        && definition.tolerance >= 0.0
        && definition.weight.is_finite()
        && definition.weight > 0.0
        && !definition.measurement_method.trim().is_empty()
        && definition.measurement_method.chars().count() <= 100
        && definition
            .unit
            .as_deref()
            .map(|value| value.chars().count() <= 50)
            .unwrap_or(true)
        && definition
            .evidence_source
            .as_deref()
            .map(|value| value.chars().count() <= 500)
            .unwrap_or(true)
        && definition
            .project_revision
            .as_deref()
            .map(|value| value.chars().count() <= 200)
            .unwrap_or(true)
}

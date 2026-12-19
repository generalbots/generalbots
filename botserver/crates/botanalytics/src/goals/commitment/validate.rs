//! Definition patching and validation for approved commitment requests (#4280).

use super::model::*;
use super::types::*;
use super::super::*;

#[derive(Debug, Clone, Default)]
pub(crate) struct DefinitionPatch {
    pub baseline: Option<f64>,
    pub target_value: Option<f64>,
    pub unit: Option<String>,
    pub measurement_method: Option<String>,
    pub direction: Option<String>,
    pub tolerance: Option<f64>,
    pub weight: Option<f32>,
    pub deadline: Option<Option<NaiveDate>>,
    pub owner_id: Option<Uuid>,
    pub evidence_source: Option<String>,
    pub project_revision: Option<String>,
}

impl DefinitionPatch {
    pub(crate) fn from_approve(request: &ApproveCommitmentRequest) -> Self {
        Self {
            baseline: request.baseline,
            target_value: request.target_value,
            unit: request.unit.clone(),
            measurement_method: request.measurement_method.clone(),
            direction: request.direction.clone(),
            tolerance: request.tolerance,
            weight: request.weight,
            deadline: request.deadline,
            owner_id: request.owner_id,
            evidence_source: request.evidence_source.clone(),
            project_revision: request.project_revision.clone(),
        }
    }

    pub(crate) fn from_propose(request: &ProposeCommitmentRequest) -> Self {
        Self {
            baseline: request.baseline,
            target_value: request.target_value,
            unit: request.unit.clone(),
            measurement_method: request.measurement_method.clone(),
            direction: request.direction.clone(),
            tolerance: request.tolerance,
            weight: request.weight,
            deadline: request.deadline,
            owner_id: request.owner_id,
            evidence_source: request.evidence_source.clone(),
            project_revision: request.project_revision.clone(),
        }
    }
}

fn trimmed_optional(value: Option<String>, max: usize) -> Result<Option<String>, GoalsError> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let text = raw.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if text.chars().count() > max {
        return Err(GoalsError::Validation("field_too_long".to_string()));
    }
    Ok(Some(text.to_string()))
}

pub(crate) fn apply_definition_patch(
    base: CommitmentDefinition,
    patch: DefinitionPatch,
) -> Result<CommitmentDefinition, GoalsError> {
    let mut next = base;
    if let Some(baseline) = patch.baseline {
        if !baseline.is_finite() {
            return Err(GoalsError::Validation("invalid_baseline".to_string()));
        }
        next.baseline = baseline;
    }
    if let Some(target) = patch.target_value {
        if !target.is_finite() {
            return Err(GoalsError::Validation("invalid_target_value".to_string()));
        }
        next.target_value = target;
    }
    if let Some(unit) = patch.unit {
        next.unit = trimmed_optional(Some(unit), 50)?;
    }
    if let Some(method) = patch.measurement_method {
        let trimmed = method.trim();
        if trimmed.is_empty() {
            return Err(GoalsError::Validation("measurement_method_required".to_string()));
        }
        if trimmed.chars().count() > 100 {
            return Err(GoalsError::Validation("measurement_method_too_long".to_string()));
        }
        next.measurement_method = trimmed.to_string();
    }
    if let Some(direction) = patch.direction {
        next.direction = CommitmentDirection::parse(&direction)
            .ok_or_else(|| GoalsError::Validation("invalid_direction".to_string()))?;
    }
    if let Some(tolerance) = patch.tolerance {
        if !tolerance.is_finite() || tolerance < 0.0 {
            return Err(GoalsError::Validation("invalid_tolerance".to_string()));
        }
        next.tolerance = tolerance;
    }
    if let Some(weight) = patch.weight {
        if !weight.is_finite() || weight <= 0.0 {
            return Err(GoalsError::Validation("invalid_weight".to_string()));
        }
        next.weight = weight;
    }
    if let Some(deadline) = patch.deadline {
        next.deadline = deadline;
    }
    if let Some(owner_id) = patch.owner_id {
        if owner_id == Uuid::nil() {
            return Err(GoalsError::Validation("invalid_owner".to_string()));
        }
        next.owner_id = owner_id;
    }
    if let Some(source) = patch.evidence_source {
        next.evidence_source = trimmed_optional(Some(source), 500)?;
    }
    if let Some(revision) = patch.project_revision {
        next.project_revision = trimmed_optional(Some(revision), 200)?;
    }
    if !valid_date_definition(&next) {
        return Err(GoalsError::Validation("invalid_commitment_definition".to_string()));
    }
    Ok(next)
}

/// Reason and evidence are mandatory on a proposed change. They are stored on
/// the revision only and redacted for viewers outside the permitted set.
pub(crate) fn validate_proposal_reason(
    reason: Option<&str>,
    evidence: Option<&str>,
) -> Result<(String, String), GoalsError> {
    let reason = reason.unwrap_or_default().trim();
    if reason.is_empty() {
        return Err(GoalsError::Validation("reason_required".to_string()));
    }
    if reason.chars().count() > 4_000 {
        return Err(GoalsError::Validation("reason_too_long".to_string()));
    }
    let evidence = evidence.unwrap_or_default().trim();
    if evidence.is_empty() {
        return Err(GoalsError::Validation("evidence_required".to_string()));
    }
    if evidence.chars().count() > 4_000 {
        return Err(GoalsError::Validation("evidence_too_long".to_string()));
    }
    Ok((reason.to_string(), evidence.to_string()))
}

pub(crate) fn optional_trimmed_reason(value: Option<String>) -> Option<String> {
    let text = value.unwrap_or_default();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.chars().take(4_000).collect())
    }
}

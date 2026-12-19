//! Shared request-scope helpers for commitment handlers (#4280).

use super::model::decimal_from_f64;
use super::types::*;
use super::super::*;
use chrono::DateTime;

pub(crate) struct RevisionDraft<'a> {
    pub(crate) org_id: Uuid,
    pub(crate) bot_id: Uuid,
    pub(crate) branch_id: Uuid,
    pub(crate) objective_id: Uuid,
    pub(crate) key_result_id: Uuid,
    pub(crate) revision: i32,
    pub(crate) status: &'a str,
    pub(crate) definition: &'a CommitmentDefinition,
    pub(crate) reason: Option<String>,
    pub(crate) evidence: Option<String>,
    pub(crate) proposed_by: Uuid,
    pub(crate) proposed_at: DateTime<Utc>,
    pub(crate) approved_by: Option<Uuid>,
    pub(crate) approved_at: Option<DateTime<Utc>>,
    pub(crate) rejected_by: Option<Uuid>,
    pub(crate) rejected_at: Option<DateTime<Utc>>,
    pub(crate) effective_at: Option<DateTime<Utc>>,
    pub(crate) base_revision: i32,
    pub(crate) previous_grade: serde_json::Value,
    pub(crate) impact_snapshot: serde_json::Value,
}

pub(crate) fn build_revision(draft: RevisionDraft<'_>) -> CommitmentRevisionRecord {
    let definition = draft.definition;
    CommitmentRevisionRecord {
        id: Uuid::new_v4(),
        org_id: draft.org_id,
        bot_id: draft.bot_id,
        branch_id: draft.branch_id,
        objective_id: draft.objective_id,
        key_result_id: draft.key_result_id,
        revision: draft.revision,
        status: draft.status.to_string(),
        baseline: decimal_from_f64(definition.baseline),
        target_value: decimal_from_f64(definition.target_value),
        unit: definition.unit.clone(),
        measurement_method: definition.measurement_method.clone(),
        direction: definition.direction.as_str().to_string(),
        tolerance: decimal_from_f64(definition.tolerance),
        weight: decimal_from_f64(f64::from(definition.weight)),
        deadline: definition.deadline,
        owner_id: definition.owner_id,
        evidence_source: definition.evidence_source.clone(),
        project_revision: definition.project_revision.clone(),
        reason: draft.reason,
        evidence: draft.evidence,
        proposed_by: draft.proposed_by,
        proposed_at: draft.proposed_at,
        approved_by: draft.approved_by,
        approved_at: draft.approved_at,
        rejected_by: draft.rejected_by,
        rejected_at: draft.rejected_at,
        effective_at: draft.effective_at,
        base_revision: draft.base_revision,
        previous_grade: draft.previous_grade,
        impact_snapshot: draft.impact_snapshot,
        created_at: draft.proposed_at,
    }
}

pub(crate) fn preview_value(preview: &CommitmentPreview) -> serde_json::Value {
    serde_json::to_value(preview).unwrap_or(serde_json::Value::Null)
}

pub(crate) fn key_results_for(
    conn: &mut PgConnection,
    objective: &ObjectiveRecord,
) -> Result<Vec<KeyResultRecord>, GoalsError> {
    super::super::grade_store::load_objective_key_results(
        conn,
        objective.org_id,
        objective.branch_id,
        objective.id,
    )
}

pub(crate) fn load_scope(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    user_id: Uuid,
    viewer_ids: &[Uuid],
    is_admin: bool,
) -> Result<ActorScope, GoalsError> {
    super::super::org_unit_store::load_scope(
        conn, org_id, branch_id, user_id, viewer_ids, is_admin,
    )
}

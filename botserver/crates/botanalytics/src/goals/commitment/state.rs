//! Read projection and permission helpers for approved commitments (#4280).

use super::model::*;
use super::store::*;
use super::types::*;
use super::super::*;
use std::collections::HashMap;

fn default_evidence_source(
    conn: &mut PgConnection,
    objective: &ObjectiveRecord,
    key_result: &KeyResultRecord,
) -> Option<String> {
    match super::super::metric_source_store::load_metric_source(
        conn,
        objective.org_id,
        objective.branch_id,
        key_result.id,
    ) {
        Ok(Some(source)) => Some(format!("{:?}", source.kind).to_ascii_lowercase()),
        Ok(None) => Some("manual_check_in".to_string()),
        Err(_) => Some("manual_check_in".to_string()),
    }
}

fn redact_preview(preview: &mut CommitmentPreview, sensitive: bool) {
    if !sensitive {
        preview.reporting_impact.manual_override_reason = None;
    }
}

fn build_revision_views(
    scope: &ActorScope,
    objective: &ObjectiveRecord,
    key_result: &KeyResultRecord,
    records: &[CommitmentRevisionRecord],
    read_only: bool,
) -> Vec<RevisionView> {
    let mut approved_defs: HashMap<i32, CommitmentDefinition> = HashMap::new();
    for record in records {
        if record.status == "approved" {
            approved_defs.insert(record.revision, revision_definition(record));
        }
    }
    let latest_approved_revision = approved_defs.keys().copied().max();
    let can_manage = can_manage_commitment(scope, objective, key_result);
    let mut views = Vec::with_capacity(records.len());
    for record in records {
        let definition = revision_definition(record);
        let reference = if record.status == "approved" {
            approved_defs
                .iter()
                .filter(|(revision, _)| **revision < record.revision)
                .max_by_key(|(revision, _)| **revision)
                .map(|(_, definition)| definition.clone())
        } else {
            approved_defs
                .iter()
                .filter(|(revision, _)| **revision <= record.base_revision)
                .max_by_key(|(revision, _)| **revision)
                .map(|(_, definition)| definition.clone())
                .or_else(|| {
                    latest_approved_revision
                        .and_then(|revision| approved_defs.get(&revision).cloned())
                })
        };
        let (target_changed, changed) = match &reference {
            Some(before) => (
                target_changed(before, &definition),
                changed_fields(before, &definition),
            ),
            None => (false, Vec::new()),
        };
        let sensitive = can_view_sensitive(scope, objective, key_result, record);
        let mut preview = serde_json::from_value::<CommitmentPreview>(record.impact_snapshot.clone()).ok();
        if let Some(preview) = preview.as_mut() {
            redact_preview(preview, sensitive);
        }
        let historical_report = if record
            .previous_grade
            .as_object()
            .map(|object| !object.is_empty())
            .unwrap_or(false)
        {
            Some(redact_historical_snapshot(&record.previous_grade, sensitive))
        } else {
            None
        };
        views.push(RevisionView {
            id: record.id,
            revision: record.revision,
            status: record.status.clone(),
            definition,
            reason: if sensitive { record.reason.clone() } else { None },
            evidence: if sensitive { record.evidence.clone() } else { None },
            sensitive_restricted: !sensitive,
            proposed_by: record.proposed_by,
            proposed_at: record.proposed_at,
            approved_by: record.approved_by,
            approved_at: record.approved_at,
            rejected_by: record.rejected_by,
            rejected_at: record.rejected_at,
            effective_at: record.effective_at,
            base_revision: record.base_revision,
            target_changed,
            changed_fields: changed,
            preview,
            historical_report,
            can_decide: record.status == "pending" && can_manage && !read_only,
        });
    }
    views
}

pub(crate) fn build_state(
    conn: &mut PgConnection,
    scope: &ActorScope,
    objective: &ObjectiveRecord,
    key_result: &KeyResultRecord,
    changed: bool,
    code: &str,
) -> Result<CommitmentState, GoalsError> {
    let records = load_revisions(conn, objective.org_id, objective.branch_id, key_result.id)?;
    let original_record = records
        .iter()
        .find(|record| record.status == "approved");
    let latest_record = records
        .iter()
        .rev()
        .find(|record| record.status == "approved");
    let original_definition = original_record.map(revision_definition);
    let approved_definition = latest_record.map(revision_definition);
    let mut current_definition = definition_from_key_result(
        key_result,
        latest_record.and_then(|record| record.evidence_source.clone()),
        latest_record.and_then(|record| record.project_revision.clone()),
    );
    if let Some(latest) = latest_record {
        current_definition.measurement_method = latest.measurement_method.clone();
        current_definition.direction = CommitmentDirection::from_label(&latest.direction);
        current_definition.tolerance = decimal_f64(&latest.tolerance);
    }
    let current_value = decimal_f64(&key_result.current_value);
    let previous_original_score = latest_record
        .and_then(|record| record.previous_grade.get("original_score"))
        .and_then(|value| value.as_f64())
        .map(|value| value as f32);
    let (original_score, approved_score, _proposed, measurement_improvement, target_change_effect) =
        definition_scores(
            original_definition.as_ref(),
            approved_definition.as_ref(),
            None,
            current_value,
            previous_original_score,
        );
    let current_score = definition_score(&current_definition, current_value);
    let record = super::super::grade_store::load_grade(
        conn,
        objective.org_id,
        objective.branch_id,
        objective.id,
        &objective.period,
    )?;
    let period_closed = super::super::grade_status::period_ended(
        objective.period_end,
        Utc::now().date_naive(),
    );
    let pinned_grade = record.as_ref().and_then(|grade| grade.pinned_grade());
    let manual_override = record.as_ref().and_then(|grade| grade.score_override());
    let grade = pinned_grade.or(if period_closed {
        Some(approved_score)
    } else {
        None
    });
    let read_only = objective.archived_at.is_some();
    let can_manage = can_manage_commitment(scope, objective, key_result) && !read_only;
    let can_view = can_manage_commitment(scope, objective, key_result)
        || records
            .iter()
            .any(|record| can_view_sensitive(scope, objective, key_result, record));
    let revisions = build_revision_views(scope, objective, key_result, &records, read_only);
    Ok(CommitmentState {
        key_result_id: key_result.id,
        objective_id: objective.id,
        archived: read_only,
        read_only,
        current_value,
        original: original_definition,
        approved: approved_definition,
        current: current_definition,
        original_score,
        approved_score,
        current_score,
        measurement_improvement,
        target_change_effect,
        grade,
        pinned_grade,
        manual_override,
        manual_override_reason: if can_view {
            record.and_then(|grade| grade.override_reason)
        } else {
            None
        },
        period_closed,
        can_approve: can_manage,
        can_view_sensitive: can_view,
        revisions,
        changed,
        code: code.to_string(),
    })
}

pub(crate) fn default_definition_for_initial(
    conn: &mut PgConnection,
    objective: &ObjectiveRecord,
    key_result: &KeyResultRecord,
) -> CommitmentDefinition {
    let project_revision = latest_linked_project_revision(
        conn,
        objective.org_id,
        objective.branch_id,
        key_result.id,
    )
    .ok()
    .flatten();
    definition_from_key_result(
        key_result,
        default_evidence_source(conn, objective, key_result),
        project_revision,
    )
}

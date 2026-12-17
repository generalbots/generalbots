//! #4270 — milestone gates in the weekly review.
//!
//! A missed or blocked gate surfaces with its project revision, driving
//! predecessor and evidence review state. The denominator is always the full
//! set of active links for the key result, even when a milestone is deleted,
//! inaccessible or its evidence is stale.

use super::milestone_model::{self as model};
use super::milestone_snapshot::{self as snapshot};
use super::milestone_store::{self as store, LinkContextRow};
use super::review_types::ReviewFilters;
use super::*;
use chrono::DateTime;
use std::collections::{HashMap, HashSet};

#[derive(Clone)]
struct GateDetail {
    milestone_id: Uuid,
    milestone_name: String,
    wbs: String,
    state: GateState,
    committed: bool,
    available: bool,
    missed: bool,
    blocked: bool,
    driving_predecessor: Option<MilestoneBlocker>,
    review_state: Option<String>,
    review_reasons: Vec<String>,
    evidence_ref: Option<String>,
    project_name: Option<String>,
    project_revision: Option<u64>,
    measurement_mode: MeasurementMode,
}

fn row_matches_filters(row: &LinkContextRow, filters: &ReviewFilters) -> bool {
    if let Some(period) = filters.period.as_deref() {
        if row.objective_period != period {
            return false;
        }
    }
    if let Some(owner) = filters.owner {
        if row.key_result_owner != owner && row.objective_owner != owner {
            return false;
        }
    }
    if let Some(team) = filters.team {
        if row.team_id != Some(team) && row.department_id != Some(team) {
            return false;
        }
    }
    true
}

pub(crate) fn load_milestone_gates_for_review(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    actor: &ActorScope,
    viewer_ids: &[Uuid],
    filters: &ReviewFilters,
    now: DateTime<Utc>,
) -> Result<Vec<ReviewMilestoneGate>, GoalsError> {
    let rows = store::load_links_with_context(conn, org_id, branch_id, None)?;
    let visible: Vec<LinkContextRow> = rows
        .into_iter()
        .filter(|row| {
            super::objective_visible_in_scope(
                actor,
                &row.visibility,
                row.objective_owner,
                row.department_id,
                row.team_id,
                viewer_ids,
            )
        })
        .collect();
    if visible.is_empty() {
        return Ok(Vec::new());
    }
    let link_ids: Vec<Uuid> = visible.iter().map(|row| row.link_id).collect();
    let events = store::load_events_for_links(conn, org_id, branch_id, &link_ids)?;
    let mut project_ids: Vec<Uuid> = visible.iter().map(|row| row.project_id).collect();
    project_ids.sort_unstable();
    project_ids.dedup();
    let projects =
        snapshot::load_project_map(conn, org_id, org_id, actor.is_admin, &project_ids)?;
    let mut user_ids: HashSet<Uuid> = events.iter().map(|event| event.actor_id).collect();
    for row in &visible {
        if let Some(id) = row.approver_id {
            user_ids.insert(id);
        }
    }
    let user_ids: Vec<Uuid> = user_ids.into_iter().collect();
    let names = store::load_user_names(conn, &user_ids)?;
    let today = now.date_naive();
    let mut details: HashMap<Uuid, GateDetail> = HashMap::new();

    for row in &visible {
        let mode = MeasurementMode::parse(&row.measurement_mode).unwrap_or_default();
        let latest = snapshot::latest_event(row.link_id, &events);
        let latest_type = latest.and_then(|event| snapshot::event_type(&event.event_type));
        let project = projects.get(&row.project_id);
        let task = project.and_then(|project| {
            model::resolve_milestone_task(
                project,
                row.milestone_id,
                row.milestone_source_uid,
            )
        });
        let accepted = events
            .iter()
            .filter(|event| event.link_id == row.link_id && event.event_type == "accepted")
            .max_by(|left, right| left.created_at.cmp(&right.created_at));
        let meta = model::MilestoneMeta {
            measurement_mode: mode,
            acceptance_criteria: row.acceptance_criteria.clone(),
            approver_id: row.approver_id,
            approver_name: row.approver_id.and_then(|id| names.get(&id).cloned()),
            latest_event_type: latest_type,
            evidence_ref: latest
                .and_then(|event| event.evidence_ref.clone())
                .or_else(|| accepted.and_then(|event| event.evidence_ref.clone())),
            evidence_at: accepted
                .map(|event| event.created_at)
                .or_else(|| latest.map(|event| event.created_at)),
            accepted_at: accepted.map(|event| event.created_at),
            accepted_revision: accepted
                .map(|event| u64::try_from(event.project_revision).unwrap_or(0)),
        };
        let detail = match (project, task) {
            (Some(project), Some(task)) => {
                let info = model::milestone_info(project, task, &meta, now);
                let state = info.state;
                let blocked = info.driving_predecessor.is_some()
                    && state != GateState::Accepted;
                GateDetail {
                    milestone_id: info.id,
                    milestone_name: info.name,
                    wbs: info.wbs,
                    state,
                    committed: info.committed,
                    available: true,
                    missed: model::gate_is_missed(Some(task), state, today),
                    blocked,
                    driving_predecessor: info.driving_predecessor,
                    review_state: info.review_state,
                    review_reasons: info.review_reasons,
                    evidence_ref: info.evidence_ref,
                    project_name: Some(project.name.clone()),
                    project_revision: Some(project.revision),
                    measurement_mode: mode,
                }
            }
            (project, _) => {
                let state = model::gate_state(None, latest_type);
                let (review_state, review_reasons) = model::evidence_review_state(
                    project.is_some(),
                    false,
                    latest_type,
                    meta.evidence_ref.as_deref(),
                    meta.evidence_at,
                    false,
                    now,
                );
                GateDetail {
                    milestone_id: row.milestone_id,
                    milestone_name: String::new(),
                    wbs: String::new(),
                    state,
                    committed: false,
                    available: false,
                    missed: false,
                    blocked: false,
                    driving_predecessor: None,
                    review_state,
                    review_reasons,
                    evidence_ref: meta.evidence_ref,
                    project_name: project.map(|project| project.name.clone()),
                    project_revision: project.map(|project| project.revision),
                    measurement_mode: mode,
                }
            }
        };
        details.insert(row.link_id, detail);
    }

    let mut grouped: HashMap<Uuid, Vec<model::GateSnapshot>> = HashMap::new();
    for row in &visible {
        if let Some(detail) = details.get(&row.link_id) {
            grouped
                .entry(row.key_result_id)
                .or_default()
                .push(model::GateSnapshot {
                    state: detail.state,
                    committed: detail.committed,
                    available: detail.available,
                });
        }
    }
    let measurements: HashMap<Uuid, model::MeasurementResult> = grouped
        .into_iter()
        .map(|(key_result_id, gates)| {
            let mode = measurement_mode_for(&visible, key_result_id);
            (key_result_id, model::compute_measurement(mode, &gates))
        })
        .collect();

    let mut out = Vec::new();
    for row in &visible {
        if !row_matches_filters(row, filters) {
            continue;
        }
        let Some(detail) = details.get(&row.link_id) else {
            continue;
        };
        let blocked = detail.blocked || detail.driving_predecessor.is_some();
        if !detail.missed && !blocked && detail.review_state.is_none() {
            continue;
        }
        let mut reasons = detail.review_reasons.clone();
        if detail.missed && !reasons.iter().any(|reason| reason == "missed_gate") {
            reasons.push("missed_gate".to_string());
        }
        if blocked && !reasons.iter().any(|reason| reason == "blocked_gate") {
            reasons.push("blocked_gate".to_string());
        }
        let measurement = measurements
            .get(&row.key_result_id)
            .copied()
            .unwrap_or_default();
        out.push(ReviewMilestoneGate {
            key_result_id: row.key_result_id,
            key_result_title: row.key_result_title.clone(),
            objective_id: row.objective_id,
            objective_title: row.objective_title.clone(),
            period: row.objective_period.clone(),
            owner_id: row.key_result_owner,
            owner_name: row.owner_name.clone(),
            project_id: row.project_id,
            project_name: detail.project_name.clone(),
            project_revision: detail.project_revision,
            milestone_id: detail.milestone_id,
            milestone_name: detail.milestone_name.clone(),
            wbs: detail.wbs.clone(),
            state: detail.state,
            measurement_mode: detail.measurement_mode,
            accepted_by_measurement: detail.state == GateState::Accepted
                && detail.available
                && (detail.measurement_mode != MeasurementMode::Committed || detail.committed),
            missed: detail.missed,
            blocked,
            driving_predecessor: detail.driving_predecessor.clone(),
            review_state: detail.review_state.clone(),
            review_reasons: reasons,
            evidence_ref: detail.evidence_ref.clone(),
            numerator: measurement.numerator,
            denominator: measurement.denominator,
        });
    }
    out.sort_by(|left, right| {
        right
            .missed
            .cmp(&left.missed)
            .then_with(|| right.blocked.cmp(&left.blocked))
            .then_with(|| left.objective_title.cmp(&right.objective_title))
            .then_with(|| left.key_result_title.cmp(&right.key_result_title))
            .then_with(|| left.wbs.cmp(&right.wbs))
            .then_with(|| left.milestone_id.cmp(&right.milestone_id))
    });
    Ok(out)
}

fn measurement_mode_for(rows: &[LinkContextRow], key_result_id: Uuid) -> MeasurementMode {
    rows.iter()
        .find(|row| row.key_result_id == key_result_id)
        .and_then(|row| MeasurementMode::parse(&row.measurement_mode))
        .unwrap_or_default()
}

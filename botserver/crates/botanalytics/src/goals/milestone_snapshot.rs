//! #4270 — snapshot assembly for a key result's milestone links.
//!
//! The snapshot joins the committed project snapshot, the current gate state,
//! the append-only events and the existing tracking/measurement rules. It is
//! used by reads, previews, writes and the weekly review so every surface
//! computes the same numerator and denominator.

use super::milestone_model::{self as model, LoadedProject};
use super::milestone_store::{self as store, KrScope, MilestoneEventRecord, MilestoneLinkRecord};
use super::*;
use std::collections::{HashMap, HashSet};

pub(crate) const CHECKIN_SOURCE: &str = "milestone";

pub(crate) fn load_project_map(
    conn: &mut PgConnection,
    org_id: Uuid,
    actor_org: Uuid,
    is_admin: bool,
    project_ids: &[Uuid],
) -> Result<HashMap<Uuid, LoadedProject>, GoalsError> {
    let orgs = if is_admin {
        None
    } else {
        let mut ids = vec![org_id, actor_org];
        ids.sort_unstable();
        ids.dedup();
        Some(ids)
    };
    let snapshots = store::load_org_snapshots(conn, orgs.as_deref())?;
    let mut projects = HashMap::new();
    for snapshot in &snapshots {
        for project_id in project_ids {
            if projects.contains_key(project_id) {
                continue;
            }
            if let Some(loaded) = model::extract_loaded_project(snapshot, *project_id) {
                if model::project_visible(loaded.organization_id, actor_org, org_id, is_admin) {
                    projects.insert(*project_id, loaded);
                }
            }
        }
    }
    Ok(projects)
}

pub(crate) fn event_type(raw: &str) -> Option<GateEventType> {
    GateEventType::parse(raw)
}

pub(crate) fn latest_event<'a>(
    link_id: Uuid,
    events: &'a [MilestoneEventRecord],
) -> Option<&'a MilestoneEventRecord> {
    events
        .iter()
        .filter(|event| event.link_id == link_id)
        .max_by(|left, right| {
            left.created_at
                .cmp(&right.created_at)
                .then_with(|| left.id.cmp(&right.id))
        })
}

pub(crate) fn event_view(
    event: &MilestoneEventRecord,
    names: &HashMap<Uuid, String>,
) -> MilestoneEventView {
    MilestoneEventView {
        id: event.id,
        link_id: event.link_id,
        project_id: event.project_id,
        milestone_id: event.milestone_id,
        event_type: event_type(&event.event_type).unwrap_or(GateEventType::Submitted),
        project_revision: u64::try_from(event.project_revision).unwrap_or(0),
        evidence_ref: event.evidence_ref.clone(),
        note: event.note.clone(),
        actor_id: event.actor_id,
        actor_name: names.get(&event.actor_id).cloned(),
        created_at: event.created_at,
    }
}

pub(crate) fn generated_marker(prefix: &str, id: Uuid) -> String {
    format!("goal-milestone:{prefix}:{id}")
}

fn approver_and_criteria(
    links: &[MilestoneLinkRecord],
    names: &HashMap<Uuid, String>,
) -> (Option<String>, Option<Uuid>, Option<String>) {
    let criteria = links
        .iter()
        .find_map(|link| link.acceptance_criteria.clone());
    let approver_id = links.iter().find_map(|link| link.approver_id);
    let approver_name = approver_id.and_then(|id| names.get(&id).cloned());
    (criteria, approver_id, approver_name)
}

pub(crate) fn build_snapshot(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    actor_org: Uuid,
    is_admin: bool,
    scope: &KrScope,
    project_filter: Option<Uuid>,
) -> Result<MilestoneLinksResponse, MilestoneError> {
    let links = store::load_links_for_kr(
        conn,
        org_id,
        branch_id,
        scope.key_result_id,
        None,
    )?;
    let link_ids: Vec<Uuid> = links.iter().map(|link| link.id).collect();
    let events = store::load_events_for_links(conn, org_id, branch_id, &link_ids)?;
    let mut project_ids: Vec<Uuid> = links.iter().map(|link| link.project_id).collect();
    if let Some(project_id) = project_filter {
        project_ids.push(project_id);
    }
    project_ids.sort_unstable();
    project_ids.dedup();
    let projects = load_project_map(conn, org_id, actor_org, is_admin, &project_ids)?;

    let mut user_ids: HashSet<Uuid> = events.iter().map(|event| event.actor_id).collect();
    for link in &links {
        if let Some(approver_id) = link.approver_id {
            user_ids.insert(approver_id);
        }
    }
    let user_ids: Vec<Uuid> = user_ids.into_iter().collect();
    let names = store::load_user_names(conn, &user_ids)?;

    let mode = links
        .first()
        .and_then(|link| MeasurementMode::parse(&link.measurement_mode))
        .unwrap_or_default();
    let now = Utc::now();
    let mut views = Vec::with_capacity(links.len());
    let mut gates = Vec::with_capacity(links.len());

    for link in &links {
        let link_mode = MeasurementMode::parse(&link.measurement_mode).unwrap_or(mode);
        let latest = latest_event(link.id, &events);
        let latest_type = latest.and_then(|event| event_type(&event.event_type));
        let evidence_ref = latest
            .and_then(|event| event.evidence_ref.clone())
            .or_else(|| {
                events
                    .iter()
                    .filter(|event| event.link_id == link.id && event.event_type == "accepted")
                    .max_by(|left, right| left.created_at.cmp(&right.created_at))
                    .and_then(|event| event.evidence_ref.clone())
            });
        let evidence_at = latest.map(|event| event.created_at);
        let accepted = events
            .iter()
            .filter(|event| event.link_id == link.id && event.event_type == "accepted")
            .max_by(|left, right| left.created_at.cmp(&right.created_at));
        let meta = model::MilestoneMeta {
            measurement_mode: link_mode,
            acceptance_criteria: link.acceptance_criteria.clone(),
            approver_id: link.approver_id,
            approver_name: link.approver_id.and_then(|id| names.get(&id).cloned()),
            latest_event_type: latest_type,
            evidence_ref: evidence_ref.clone(),
            evidence_at,
            accepted_at: accepted.map(|event| event.created_at),
            accepted_revision: accepted
                .map(|event| u64::try_from(event.project_revision).unwrap_or(0)),
        };
        let project = projects.get(&link.project_id);
        let task = project.and_then(|project| {
            model::resolve_milestone_task(
                project,
                link.milestone_id,
                link.milestone_source_uid,
            )
        });
        let (state, committed, info) = match (project, task) {
            (Some(project), Some(task)) => {
                let info = model::milestone_info(project, task, &meta, now);
                (info.state, info.committed, Some(info))
            }
            (project, _) => {
                let state = model::gate_state(None, latest_type);
                let (review_state, review_reasons) = model::evidence_review_state(
                    project.is_some(),
                    false,
                    latest_type,
                    evidence_ref.as_deref(),
                    meta.evidence_at,
                    false,
                    now,
                );
                let placeholder = MilestoneInfo {
                    id: link.milestone_id,
                    source_uid: link.milestone_source_uid,
                    project_id: link.project_id,
                    project_name: project
                        .map(|project| project.name.clone())
                        .unwrap_or_default(),
                    project_revision: project.map(|project| project.revision).unwrap_or(0),
                    name: String::new(),
                    wbs: String::new(),
                    outline_level: 0,
                    scheduled_finish: None,
                    baseline_finish: None,
                    forecast_finish: None,
                    owner: None,
                    owner_ids: Vec::new(),
                    blockers: Vec::new(),
                    driving_predecessor: None,
                    work_complete: false,
                    committed: false,
                    state,
                    measurement_mode: link_mode,
                    acceptance_criteria: meta.acceptance_criteria.clone(),
                    approver_id: meta.approver_id,
                    approver_name: meta.approver_name.clone(),
                    evidence_ref: meta.evidence_ref.clone(),
                    evidence_at: meta.evidence_at,
                    accepted_at: meta.accepted_at,
                    accepted_revision: meta.accepted_revision,
                    review_state,
                    review_reasons,
                };
                (state, false, Some(placeholder))
            }
        };
        let info = match info {
            Some(info) => info,
            None => continue,
        };
        let link_events: Vec<MilestoneEventView> = events
            .iter()
            .filter(|event| event.link_id == link.id)
            .map(|event| event_view(event, &names))
            .collect();
        gates.push(model::GateSnapshot {
            state,
            committed,
            available: project.is_some() && task.is_some(),
        });
        views.push(MilestoneLinkView {
            id: link.id,
            key_result_id: link.key_result_id,
            project_id: link.project_id,
            milestone_id: link.milestone_id,
            resolved_milestone_id: if task.is_some() {
                Some(info.id)
            } else {
                None
            },
            project_name: if info.project_name.is_empty() {
                None
            } else {
                Some(info.project_name.clone())
            },
            milestone_name: if info.name.is_empty() {
                None
            } else {
                Some(info.name.clone())
            },
            wbs: if info.wbs.is_empty() {
                None
            } else {
                Some(info.wbs.clone())
            },
            baseline_finish: info.baseline_finish.clone(),
            forecast_finish: info.forecast_finish.clone(),
            owner: info.owner.clone(),
            blockers: info.blockers.clone(),
            driving_predecessor: info.driving_predecessor.clone(),
            work_complete: info.work_complete,
            committed: info.committed,
            state: info.state,
            measurement_mode: link_mode,
            acceptance_criteria: info.acceptance_criteria.clone(),
            approver_id: info.approver_id,
            approver_name: info.approver_name.clone(),
            active: link.active,
            evidence_ref: info.evidence_ref.clone(),
            evidence_at: info.evidence_at,
            accepted_at: info.accepted_at,
            accepted_revision: info.accepted_revision,
            project_revision: project.map(|project| project.revision),
            review_state: info.review_state.clone(),
            review_reasons: info.review_reasons.clone(),
            events: link_events,
        });
    }

    let measurement = model::compute_measurement(mode, &gates);
    let source_kind = store::load_metric_source_kind(
        conn,
        org_id,
        branch_id,
        scope.key_result_id,
    )?;
    let active_autotask = store::has_active_autotask_run(conn, scope.key_result_id)?;
    let (criteria, approver_id, approver_name) = approver_and_criteria(&links, &names);
    let preview = model::tracking_effect(
        scope.start_value,
        scope.current_value,
        scope.target_value,
        mode,
        measurement,
        criteria,
        approver_id,
        approver_name,
        source_kind,
        active_autotask,
    );
    let project_revision = project_filter
        .or_else(|| {
            if links.len() == 1 {
                Some(links[0].project_id)
            } else {
                None
            }
        })
        .and_then(|project_id| projects.get(&project_id))
        .map(|project| project.revision);
    let change_count = store::count_milestone_changes(
        conn,
        org_id,
        branch_id,
        scope.key_result_id,
    )?;
    let event_views = events
        .iter()
        .map(|event| event_view(event, &names))
        .collect();
    Ok(MilestoneLinksResponse {
        key_result_id: scope.key_result_id,
        project_id: project_filter,
        project_revision,
        measurement_mode: mode,
        numerator: measurement.numerator,
        denominator: measurement.denominator,
        ratio: measurement.ratio,
        preview,
        links: views,
        events: event_views,
        change_count,
    })
}

pub(crate) struct AppliedMeasurement {
    pub check_in_id: Uuid,
    pub previous_value: f64,
    pub new_value: f64,
}

/// Persist the measurement change as one new check-in. Prior check-ins and
/// approvals stay untouched; a replay is stopped before this function runs.
pub(crate) fn apply_tracking_change(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    actor_id: Uuid,
    scope: &KrScope,
    snapshot: &MilestoneLinksResponse,
    marker_note: &str,
) -> Result<Option<AppliedMeasurement>, GoalsError> {
    if !snapshot.preview.tracks_key_result || !snapshot.preview.conflicts.is_empty() {
        return Ok(None);
    }
    let Some(new_value) = snapshot.preview.measured_value else {
        return Ok(None);
    };
    if !new_value.is_finite() {
        return Ok(None);
    }
    let fresh = match store::load_kr_scope(conn, org_id, branch_id, scope.key_result_id)? {
        Some(fresh) => fresh,
        None => return Ok(None),
    };
    if (new_value - fresh.current_value).abs() <= 0.0001 {
        return Ok(None);
    }
    let input = KeyResultScoreInput::new(
        ScoringType::from_label(&fresh.scoring_type),
        fresh.start_value,
        fresh.target_value,
        new_value,
        fresh.weight,
    );
    let status = key_result_status_for_input(&input).to_str().to_string();
    let note = format!(
        "{marker_note} milestone measurement {}/{} ({})",
        snapshot.numerator,
        snapshot.denominator,
        snapshot.measurement_mode.as_str()
    );
    let check_in_id = store::insert_milestone_check_in(
        conn,
        org_id,
        branch_id,
        fresh.bot_id,
        fresh.key_result_id,
        actor_id,
        fresh.current_value,
        new_value,
        &note,
    )?;
    store::update_key_result_value(conn, fresh.key_result_id, new_value, &status)?;
    let _ = recompute_objective(
        conn,
        &GradeContext {
            org_id,
            branch_id,
            user_id: actor_id,
            today: Utc::now().date_naive(),
        },
        fresh.objective_id,
    )?;
    Ok(Some(AppliedMeasurement {
        check_in_id,
        previous_value: fresh.current_value,
        new_value,
    }))
}

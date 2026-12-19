//! #4270 — pure milestone/gate rules shared by handlers and review.
//!
//! Scheduled finish and 100% work never imply formal acceptance: only an
//! explicit gate event does. The denominator always includes every active link
//! so deleted, inaccessible or stale evidence is visible without shrinking it.

use super::*;
pub(crate) use super::milestone_snapshot_types::*;
use chrono::{DateTime, NaiveDate};

/// A finished acceptance whose evidence has not been checked for this long is
/// shown as stale; it still keeps its place in the denominator.
pub const STALE_EVIDENCE_DAYS: i64 = 30;

#[derive(Debug, Clone)]
pub struct MilestoneMeta {
    pub measurement_mode: MeasurementMode,
    pub acceptance_criteria: Option<String>,
    pub approver_id: Option<Uuid>,
    pub approver_name: Option<String>,
    pub latest_event_type: Option<GateEventType>,
    pub evidence_ref: Option<String>,
    pub evidence_at: Option<DateTime<Utc>>,
    pub accepted_at: Option<DateTime<Utc>>,
    pub accepted_revision: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct GateSnapshot {
    pub state: GateState,
    pub committed: bool,
    pub available: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MeasurementResult {
    pub numerator: u32,
    pub denominator: u32,
    pub ratio: f64,
}

pub fn gate_state(task: Option<&SnapshotTask>, latest_event: Option<GateEventType>) -> GateState {
    if let Some(event) = latest_event {
        return match event {
            GateEventType::Accepted => GateState::Accepted,
            GateEventType::Rejected => GateState::Rejected,
            GateEventType::Reopened => GateState::Reopened,
            GateEventType::Submitted => GateState::AwaitingAcceptance,
        };
    }
    match task {
        Some(task) if task_work_complete(task) => GateState::WorkComplete,
        _ => GateState::Scheduled,
    }
}

fn link_type(dep: &SnapshotDependency) -> String {
    let raw = dep
        .dependency_type
        .as_deref()
        .unwrap_or("finish_to_start")
        .trim()
        .to_ascii_lowercase()
        .replace([' ', '-'], "_");
    match raw.as_str() {
        "ss" | "startstart" => "start_to_start".to_string(),
        "ff" | "finishfinish" => "finish_to_finish".to_string(),
        "sf" | "startfinish" => "start_to_finish".to_string(),
        _ => "finish_to_start".to_string(),
    }
}

fn dependency_block(
    task: &SnapshotTask,
    predecessor: &SnapshotTask,
    dep: &SnapshotDependency,
) -> Option<(String, String)> {
    if task_work_complete(task) || task_work_complete(predecessor) {
        return None;
    }
    let kind = link_type(dep);
    let task_pct = task_percent(task);
    let pred_pct = task_percent(predecessor);
    if kind == "start_to_start" || kind == "start_to_finish" {
        if pred_pct > 0 {
            return None;
        }
        if task_pct > 0 {
            return Some((kind, "successor-started-before-predecessor".to_string()));
        }
        return Some((kind, "predecessor-not-started".to_string()));
    }
    if task_pct > 0 || pred_pct > 0 {
        return Some((kind, "predecessor-not-finished".to_string()));
    }
    Some((kind, "predecessor-not-started".to_string()))
}

pub fn milestone_blockers(task: &SnapshotTask, project: &LoadedProject) -> Vec<MilestoneBlocker> {
    if task_work_complete(task) {
        return Vec::new();
    }
    let by_id = project.tasks_by_id();
    let mut blockers = Vec::new();
    for dep in &task.dependencies {
        let Some(predecessor_id) = dep.predecessor_id else {
            continue;
        };
        let Some(predecessor) = by_id.get(&predecessor_id).copied() else {
            continue;
        };
        let Some((dependency_type, reason)) = dependency_block(task, predecessor, dep) else {
            continue;
        };
        blockers.push(MilestoneBlocker {
            id: predecessor_id,
            predecessor_id,
            name: task_name(predecessor),
            dependency_type,
            state: "blocking".to_string(),
            reason,
        });
    }
    blockers
}

pub fn evidence_review_state(
    project_present: bool,
    task_present: bool,
    latest_event: Option<GateEventType>,
    evidence_ref: Option<&str>,
    evidence_at: Option<DateTime<Utc>>,
    blocked: bool,
    now: DateTime<Utc>,
) -> (Option<String>, Vec<String>) {
    if !project_present {
        return (
            Some("project_inaccessible".to_string()),
            vec!["project_inaccessible".to_string()],
        );
    }
    if !task_present {
        return (
            Some("milestone_deleted".to_string()),
            vec!["milestone_deleted".to_string()],
        );
    }
    let mut reasons = Vec::new();
    let mut state = None;
    if latest_event == Some(GateEventType::Accepted) {
        if evidence_ref.map(|value| value.trim().is_empty()).unwrap_or(true) {
            reasons.push("missing_evidence".to_string());
            state = Some("missing_evidence".to_string());
        }
        if let Some(at) = evidence_at {
            if now.signed_duration_since(at).num_days() > STALE_EVIDENCE_DAYS {
                reasons.push("stale_evidence".to_string());
                if state.is_none() {
                    state = Some("stale_evidence".to_string());
                }
            }
        }
    }
    if blocked {
        reasons.push("blocked".to_string());
        if state.is_none() {
            state = Some("blocked".to_string());
        }
    }
    (state, reasons)
}

pub fn milestone_info(
    project: &LoadedProject,
    task: &SnapshotTask,
    meta: &MilestoneMeta,
    now: DateTime<Utc>,
) -> MilestoneInfo {
    let id = task_id(task).unwrap_or_else(Uuid::nil);
    let blockers = milestone_blockers(task, project);
    let driving_predecessor = blockers.first().cloned();
    let (owner, owner_ids) = task_owner(task, project);
    let baseline_finish =
        latest_approved_baseline_finish(project, id, task.wbs.as_deref());
    let work_complete = task_work_complete(task);
    let state = gate_state(Some(task), meta.latest_event_type);
    let (review_state, review_reasons) = evidence_review_state(
        true,
        true,
        meta.latest_event_type,
        meta.evidence_ref.as_deref(),
        meta.evidence_at,
        driving_predecessor.is_some() && state != GateState::Accepted,
        now,
    );
    MilestoneInfo {
        id,
        source_uid: task_source_uid(task),
        project_id: project.id,
        project_name: project.name.clone(),
        project_revision: project.revision,
        name: task_name(task),
        wbs: task.wbs.clone().unwrap_or_default(),
        outline_level: task.outline_level.unwrap_or(1),
        scheduled_finish: task.end_date.clone(),
        baseline_finish: baseline_finish.clone(),
        forecast_finish: task.end_date.clone(),
        owner,
        owner_ids,
        blockers,
        driving_predecessor,
        work_complete,
        committed: baseline_finish.is_some(),
        state,
        measurement_mode: meta.measurement_mode,
        acceptance_criteria: meta.acceptance_criteria.clone(),
        approver_id: meta.approver_id,
        approver_name: meta.approver_name.clone(),
        evidence_ref: meta.evidence_ref.clone(),
        evidence_at: meta.evidence_at,
        accepted_at: meta.accepted_at,
        accepted_revision: meta.accepted_revision,
        review_state,
        review_reasons,
    }
}

pub fn compute_measurement(mode: MeasurementMode, gates: &[GateSnapshot]) -> MeasurementResult {
    let denominator = gates.len() as u32;
    let accepted = gates
        .iter()
        .filter(|gate| gate.available && gate.state == GateState::Accepted)
        .filter(|gate| match mode {
            MeasurementMode::Committed => gate.committed,
            MeasurementMode::Accepted | MeasurementMode::EvidenceOnly => true,
        })
        .count() as u32;
    let ratio = if denominator > 0 {
        f64::from(accepted) / f64::from(denominator)
    } else {
        0.0
    };
    MeasurementResult {
        numerator: accepted,
        denominator,
        ratio,
    }
}

pub fn measurement_value(start_value: f64, target_value: f64, ratio: f64) -> f64 {
    let ratio = if ratio.is_finite() {
        ratio.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let span = target_value - start_value;
    let raw = if span.abs() < 1e-9 {
        ratio * if target_value.abs() > 1e-9 { target_value } else { 1.0 }
    } else {
        start_value + ratio * span
    };
    (raw * 100.0).round() / 100.0
}

pub fn measurement_conflicts(
    mode: MeasurementMode,
    source_kind: Option<&str>,
    active_autotask_run: bool,
) -> Vec<String> {
    if !mode.changes_tracking() {
        return Vec::new();
    }
    let mut conflicts = Vec::new();
    if let Some(kind) = source_kind {
        let normalized = kind.trim().to_ascii_lowercase();
        if !normalized.is_empty() && normalized != "manual" {
            conflicts.push("metric_source".to_string());
        }
    }
    if active_autotask_run {
        conflicts.push("autotask".to_string());
    }
    conflicts
}

pub fn tracking_effect(
    start_value: f64,
    current_value: f64,
    target_value: f64,
    mode: MeasurementMode,
    measurement: MeasurementResult,
    acceptance_criteria: Option<String>,
    approver_id: Option<Uuid>,
    approver_name: Option<String>,
    existing_source_kind: Option<String>,
    active_autotask_run: bool,
) -> TrackingEffect {
    let conflicts = measurement_conflicts(
        mode,
        existing_source_kind.as_deref(),
        active_autotask_run,
    );
    let measured = if mode.changes_tracking() && conflicts.is_empty() {
        Some(measurement_value(start_value, target_value, measurement.ratio))
    } else {
        None
    };
    let would_change = measured
        .map(|value| (value - current_value).abs() > 0.0001)
        .unwrap_or(false);
    let source_is_manual = existing_source_kind
        .as_deref()
        .map(|kind| kind.trim().is_empty() || kind.eq_ignore_ascii_case("manual"))
        .unwrap_or(true);
    TrackingEffect {
        measurement_mode: mode,
        tracks_key_result: mode.changes_tracking(),
        numerator: measurement.numerator,
        denominator: measurement.denominator,
        ratio: measurement.ratio,
        start_value,
        current_value,
        target_value,
        measured_value: measured,
        would_change,
        acceptance_criteria,
        approver_id,
        approver_name,
        existing_source_kind,
        existing_source_is_manual: source_is_manual,
        active_autotask_run,
        conflicts,
    }
}

pub fn can_manage_milestone(
    actor_id: Uuid,
    is_admin: bool,
    key_result_owner: Uuid,
    objective_owner: Uuid,
    project_owner: Option<Uuid>,
) -> bool {
    is_admin
        || actor_id == key_result_owner
        || actor_id == objective_owner
        || project_owner == Some(actor_id)
}

pub fn project_visible(
    project_org: Option<Uuid>,
    actor_org: Uuid,
    context_org: Uuid,
    is_admin: bool,
) -> bool {
    is_admin
        || project_org
            .map(|org| org == actor_org || org == context_org)
            .unwrap_or(false)
}

pub fn gate_is_missed(task: Option<&SnapshotTask>, state: GateState, today: NaiveDate) -> bool {
    if state == GateState::Accepted {
        return false;
    }
    let Some(task) = task else {
        return false;
    };
    parse_date(task.end_date.as_deref())
        .map(|finish| finish < today)
        .unwrap_or(false)
}

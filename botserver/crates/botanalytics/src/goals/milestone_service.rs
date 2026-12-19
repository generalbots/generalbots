//! #4270 — shared guards and activity helpers for the milestone endpoints.

use super::activity::{ActivityContext, ActivityDraft, OkrActivityType};
use super::milestone_api_types::{MilestoneError, MilestoneGateEventBody};
use super::milestone_model::LoadedProject;
use super::milestone_snapshot::{self as snapshot, build_snapshot};
use super::milestone_store::{self as store, KrScope, MilestoneEventRecord};
use super::*;

pub(crate) fn actor_org(user: &AuthenticatedUser) -> Uuid {
    user.organization_id.unwrap_or(user.user_id)
}

pub(crate) fn require_readable(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    user_id: Uuid,
    is_admin: bool,
    key_result_id: Uuid,
) -> Result<KrScope, MilestoneError> {
    let visible = super::target_visible(
        conn,
        super::ActivityTarget::KeyResult(key_result_id),
        org_id,
        branch_id,
        user_id,
        is_admin,
    )?;
    if !visible {
        return Err(MilestoneError::not_found("key_result_not_found"));
    }
    store::load_kr_scope(conn, org_id, branch_id, key_result_id)?
        .ok_or_else(|| MilestoneError::not_found("key_result_not_found"))
}

pub(crate) fn require_manageable(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    user_id: Uuid,
    is_admin: bool,
    scope: &KrScope,
    project: Option<&LoadedProject>,
) -> Result<(), MilestoneError> {
    super::writable_objective(conn, org_id, branch_id, scope.objective_id)?;
    let project_owner = project.and_then(|project| project.owner_id);
    if !super::milestone_model::can_manage_milestone(
        user_id,
        is_admin,
        scope.key_result_owner,
        scope.objective_owner,
        project_owner,
    ) {
        return Err(MilestoneError::forbidden("milestone_not_authorized"));
    }
    Ok(())
}

pub(crate) fn require_project(
    conn: &mut PgConnection,
    org_id: Uuid,
    actor_org: Uuid,
    is_admin: bool,
    project_id: Uuid,
) -> Result<LoadedProject, MilestoneError> {
    let mut projects = snapshot::load_project_map(
        conn,
        org_id,
        actor_org,
        is_admin,
        &[project_id],
    )?;
    projects
        .remove(&project_id)
        .ok_or_else(|| MilestoneError::not_found("project_not_found"))
}

pub(crate) fn check_project_revision(
    project: &LoadedProject,
    expected: Option<u64>,
) -> Result<(), MilestoneError> {
    if let Some(expected) = expected {
        if expected != project.revision {
            return Err(MilestoneError::conflict(
                "project_revision_stale",
                serde_json::json!({
                    "project_id": project.id,
                    "expected_revision": expected,
                    "current_revision": project.revision,
                }),
            ));
        }
    }
    Ok(())
}

pub(crate) fn parse_measurement_mode(
    raw: Option<&str>,
    fallback: MeasurementMode,
) -> Result<MeasurementMode, MilestoneError> {
    match raw {
        Some(value) if !value.trim().is_empty() => MeasurementMode::parse(value)
            .ok_or_else(|| MilestoneError::validation("invalid_measurement_mode")),
        _ => Ok(fallback),
    }
}

pub(crate) fn parse_event_type(body: &MilestoneGateEventBody) -> Result<GateEventType, MilestoneError> {
    let raw = body
        .event_type
        .as_deref()
        .or(body.event.as_deref())
        .ok_or_else(|| MilestoneError::validation("event_type_required"))?;
    GateEventType::parse(raw).ok_or_else(|| MilestoneError::validation("invalid_event_type"))
}

pub(crate) fn normalize_optional_text(raw: Option<&str>, max_chars: usize) -> Option<String> {
    let text = raw?.trim();
    if text.is_empty() {
        return None;
    }
    Some(text.chars().take(max_chars).collect())
}

pub(crate) fn normalize_idempotency_key(raw: Option<&str>) -> Option<String> {
    normalize_optional_text(raw, 128)
}

pub(crate) fn check_measurement_conflicts(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    scope: &KrScope,
    mode: MeasurementMode,
    current_revision: Option<u64>,
) -> Result<(), MilestoneError> {
    if !mode.changes_tracking() {
        return Ok(());
    }
    let source_kind =
        store::load_metric_source_kind(conn, org_id, branch_id, scope.key_result_id)?;
    let active_autotask = store::has_active_autotask_run(conn, scope.key_result_id)?;
    let conflicts = super::milestone_model::measurement_conflicts(
        mode,
        source_kind.as_deref(),
        active_autotask,
    );
    if conflicts.is_empty() {
        return Ok(());
    }
    Err(MilestoneError::conflict(
        "measurement_conflict",
        serde_json::json!({
            "conflicts": conflicts,
            "project_revision": current_revision,
        }),
    ))
}

pub(crate) fn activity_type_for_gate(event: GateEventType) -> OkrActivityType {
    match event {
        GateEventType::Submitted => OkrActivityType::MilestoneGateSubmitted,
        GateEventType::Accepted => OkrActivityType::MilestoneGateAccepted,
        GateEventType::Rejected => OkrActivityType::MilestoneGateRejected,
        GateEventType::Reopened => OkrActivityType::MilestoneGateReopened,
    }
}

pub(crate) fn record_link_activity(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    bot_id: Uuid,
    actor_id: Uuid,
    objective_id: Uuid,
    key_result_id: Uuid,
    activity_type: OkrActivityType,
    metadata: serde_json::Value,
) -> Result<(), GoalsError> {
    super::activity::insert_activity(
        conn,
        ActivityDraft::new(
            ActivityContext::new(org_id, bot_id, branch_id, actor_id),
            activity_type,
        )
        .objective(objective_id)
        .key_result(key_result_id)
        .metadata(metadata),
    )
}

pub(crate) fn load_event_actor_names(
    conn: &mut PgConnection,
    events: &[MilestoneEventRecord],
) -> Result<std::collections::HashMap<Uuid, String>, GoalsError> {
    let mut ids: Vec<Uuid> = events.iter().map(|event| event.actor_id).collect();
    ids.sort_unstable();
    ids.dedup();
    store::load_user_names(conn, &ids)
}

pub(crate) fn replayed_event_response(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    actor_org: Uuid,
    is_admin: bool,
    scope: &KrScope,
    link_project_id: Uuid,
    event: MilestoneEventRecord,
) -> Result<MilestoneGateEventResponse, MilestoneError> {
    let snapshot = build_snapshot(
        conn,
        org_id,
        branch_id,
        actor_org,
        is_admin,
        scope,
        Some(link_project_id),
    )?;
    let names = load_event_actor_names(conn, std::slice::from_ref(&event))?;
    let view = snapshot::event_view(&event, &names);
    Ok(MilestoneGateEventResponse {
        snapshot,
        event: view,
        replayed: true,
        changed: false,
        check_in_id: None,
        previous_value: None,
        new_value: None,
    })
}

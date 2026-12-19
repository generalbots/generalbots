//! #4270 — append-only gate events (submit, accept, reject, reopen).
//!
//! Every accepted change records the committed project revision and evidence
//! reference once. Replaying an event (by id, idempotency key, or identical
//! latest decision) returns the stored event without adding a second change.

use super::milestone_api_types::{MilestoneError, MilestoneGateEventBody};
use super::milestone_model::{self as model};
use super::milestone_service as service;
use super::milestone_snapshot::{self as snapshot, apply_tracking_change, build_snapshot};
use super::milestone_store::{self as store};
use super::*;
use diesel::sql_types::Text;

/// `POST /api/goals/key-results/:id/milestones/:link_id/events`.
pub async fn record_milestone_gate_event(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path((key_result_id, link_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<MilestoneGateEventBody>,
) -> Result<Json<MilestoneGateEventResponse>, MilestoneError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_org = service::actor_org(&user);
    let user_id = user.user_id;
    let is_admin = user.is_admin();
    let response = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        conn.transaction::<MilestoneGateEventResponse, MilestoneError, _>(|conn| {
            let scope = service::require_readable(
                conn,
                org_id,
                branch_id,
                user_id,
                is_admin,
                key_result_id,
            )?;
            let link = store::load_link(conn, org_id, branch_id, link_id)?
                .filter(|link| link.key_result_id == key_result_id)
                .ok_or_else(|| MilestoneError::not_found("milestone_link_not_found"))?;
            let mut projects = snapshot::load_project_map(
                conn,
                org_id,
                actor_org,
                is_admin,
                &[link.project_id],
            )?;
            let project = projects.remove(&link.project_id).ok_or_else(|| {
                MilestoneError::conflict(
                    "project_inaccessible",
                    serde_json::json!({ "project_id": link.project_id }),
                )
            })?;
            service::require_manageable(
                conn,
                org_id,
                branch_id,
                user_id,
                is_admin,
                &scope,
                Some(&project),
            )?;
            let event_type = service::parse_event_type(&body)?;
            let evidence_ref =
                service::normalize_optional_text(body.evidence_ref.as_deref(), 1_000);
            let note = service::normalize_optional_text(body.note.as_deref(), 1_000);
            let idempotency_key =
                service::normalize_idempotency_key(body.idempotency_key.as_deref());
            if event_type == GateEventType::Accepted && evidence_ref.is_none() {
                return Err(MilestoneError::validation("evidence_required"));
            }
            let lock_key = format!("goal-milestone-event:{link_id}");
            diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1))")
                .bind::<Text, _>(&lock_key)
                .execute(conn)?;

            if let Some(event_id) = body.event_id {
                if let Some(existing) = store::find_event_by_id(conn, org_id, branch_id, event_id)? {
                    if existing.link_id != link_id {
                        return Err(MilestoneError::conflict(
                            "event_link_mismatch",
                            serde_json::json!({ "event_id": event_id }),
                        ));
                    }
                    return service::replayed_event_response(
                        conn,
                        org_id,
                        branch_id,
                        actor_org,
                        is_admin,
                        &scope,
                        link.project_id,
                        existing,
                    );
                }
            }
            if let Some(key) = idempotency_key.as_deref() {
                if let Some(existing) = store::find_event_by_idempotency(
                    conn,
                    org_id,
                    branch_id,
                    link_id,
                    key,
                )? {
                    return service::replayed_event_response(
                        conn,
                        org_id,
                        branch_id,
                        actor_org,
                        is_admin,
                        &scope,
                        link.project_id,
                        existing,
                    );
                }
            }
            service::check_project_revision(&project, body.project_revision)?;
            let link_events =
                store::load_events_for_links(conn, org_id, branch_id, &[link.id])?;
            if let Some(latest) = snapshot::latest_event(link.id, &link_events) {
                if latest.event_type == event_type.as_str()
                    && latest.project_revision
                        == i64::try_from(project.revision).unwrap_or(i64::MAX)
                    && latest.evidence_ref == evidence_ref
                    && latest.note == note
                {
                    return service::replayed_event_response(
                        conn,
                        org_id,
                        branch_id,
                        actor_org,
                        is_admin,
                        &scope,
                        link.project_id,
                        latest.clone(),
                    );
                }
            }

            let task = model::resolve_milestone_task(
                &project,
                link.milestone_id,
                link.milestone_source_uid,
            );
            if event_type == GateEventType::Accepted && task.is_none() {
                return Err(MilestoneError::conflict(
                    "milestone_deleted",
                    serde_json::json!({ "milestone_id": link.milestone_id }),
                ));
            }
            let milestone_id = task
                .and_then(model::task_id)
                .unwrap_or(link.milestone_id);
            let event_id = body.event_id.unwrap_or_else(Uuid::new_v4);
            let event = store::insert_event(
                conn,
                &store::NewMilestoneEvent {
                    id: event_id,
                    org_id,
                    branch_id,
                    bot_id: scope.bot_id,
                    link_id: link.id,
                    key_result_id,
                    project_id: link.project_id,
                    milestone_id,
                    event_type,
                    project_revision: project.revision,
                    evidence_ref: evidence_ref.as_deref(),
                    note: note.as_deref(),
                    actor_id: user_id,
                    idempotency_key: idempotency_key.as_deref(),
                },
            )?;
            service::record_link_activity(
                conn,
                org_id,
                branch_id,
                scope.bot_id,
                user_id,
                scope.objective_id,
                key_result_id,
                service::activity_type_for_gate(event_type),
                serde_json::json!({
                    "event_id": event.id,
                    "link_id": link.id,
                    "project_id": link.project_id,
                    "milestone_id": milestone_id,
                    "event_type": event_type.as_str(),
                    "project_revision": project.revision,
                    "evidence_ref": evidence_ref,
                    "note": note,
                }),
            )?;
            let mut final_snapshot = build_snapshot(
                conn,
                org_id,
                branch_id,
                actor_org,
                is_admin,
                &scope,
                Some(link.project_id),
            )?;
            let mut check_in = None;
            if final_snapshot.preview.tracks_key_result
                && final_snapshot.preview.would_change
                && final_snapshot.preview.conflicts.is_empty()
            {
                let marker = snapshot::generated_marker(
                    &format!("{}:{}", link.id, event_type.as_str()),
                    event.id,
                );
                check_in = apply_tracking_change(
                    conn,
                    org_id,
                    branch_id,
                    user_id,
                    &scope,
                    &final_snapshot,
                    &marker,
                )?;
                if check_in.is_some() {
                    if let Some(fresh) =
                        store::load_kr_scope(conn, org_id, branch_id, key_result_id)?
                    {
                        final_snapshot = build_snapshot(
                            conn,
                            org_id,
                            branch_id,
                            actor_org,
                            is_admin,
                            &fresh,
                            Some(link.project_id),
                        )?;
                    }
                }
            }
            let names = service::load_event_actor_names(conn, std::slice::from_ref(&event))?;
            let event_view = snapshot::event_view(&event, &names);
            let changed = check_in.is_some();
            let (check_in_id, previous_value, new_value) = match check_in {
                Some(applied) => (
                    Some(applied.check_in_id),
                    Some(applied.previous_value),
                    Some(applied.new_value),
                ),
                None => (None, None, None),
            };
            Ok(MilestoneGateEventResponse {
                snapshot: final_snapshot,
                event: event_view,
                replayed: false,
                changed,
                check_in_id,
                previous_value,
                new_value,
            })
        })
    })
    .await
    .map_err(|error| MilestoneError::Goals(GoalsError::Database(error.to_string())))??;
    Ok(Json(response))
}

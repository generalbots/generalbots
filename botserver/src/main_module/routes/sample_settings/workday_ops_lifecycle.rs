//! Turn-off, confirmed reset and post-edit mirror orchestration (#4244).

use axum::http::StatusCode;
use botcore::shared::state::AppState;
use serde_json::json;
use uuid::Uuid;

use super::catalog::catalog;
use super::state::StoredSelection;
use super::workday_ops::{db_pool, groups_of, mirror_run_drive, mirror_single, remove_run_mirror, write_selection, OpsError};
use super::workday_pack::acquire_pack;
use super::workday_store::{
    self, delete_run_owned, load_active_run, insert_event, load_run, mark_run_active, seed_participants, seed_run_content,
    suspend_run, update_run_groups, RunRow,
};

/// Turns every group off: suspend the active run, revoke colleague sessions,
/// remove the Drive mirror and persist the off selection. No network is needed.
pub(crate) async fn turn_off(
    state: &AppState,
    owner_user_id: Uuid,
    current: &StoredSelection,
) -> Result<(StoredSelection, Vec<String>, Option<RunRow>), OpsError> {
    let next_revision = current.revision.saturating_add(1);
    let new_revision = next_revision.min(i64::MAX as u64) as i64;
    let active = load_active_run(db_pool(state), owner_user_id)
        .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
    if let Some(run) = active.as_ref() {
        suspend_run(db_pool(state), run.id, "samples turned off")
            .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
        remove_run_mirror(state, run.id).await;
    }
    let new_selection = StoredSelection {
        template: None,
        groups: Vec::new(),
        revision: next_revision,
        locale: None,
        last_template: current
            .template
            .clone()
            .or_else(|| current.last_template.clone()),
    };
    if let Err(error) = write_selection(db_pool(state), owner_user_id, &new_selection) {
        return Err(OpsError::unavailable("sample_selection_not_saved", error));
    }
    super::workday_pos_pack::sync_store_group(db_pool(state), owner_user_id, &[]);
    let affected = super::preview::affected_apps(current, &None, &[]);
    if let Some(run) = active.as_ref() {
        if let Ok(mut conn) = db_pool(state).get() {
            if let Err(error) = insert_event(
                &mut conn,
                run.id,
                new_revision,
                "selection.disabled",
                &affected,
                Some(owner_user_id),
                None,
                None,
                &json!({"run_id": run.id, "revision": new_revision}),
            ) {
                log::debug!("sample-workday: could not record disable event: {error}");
            }
        }
    }
    Ok((new_selection, affected, active))
}

/// Confirmed Start over: only this run's owned rows and mirror objects are
/// removed, then the day is recreated from the verified cached pack.
pub(crate) async fn reset_run(
    state: &AppState,
    owner_user_id: Uuid,
    run: &RunRow,
) -> Result<RunRow, OpsError> {
    let catalog = catalog().map_err(|error| OpsError::unavailable("sample_catalog_unavailable", error))?;
    let template = catalog
        .templates
        .get(&run.template_id)
        .ok_or_else(|| OpsError::invalid("unknown sample template"))?;
    // Offline reset uses the cached pack if present; acquire_pack may fetch on
    // a cold cache, but never changes the previous run until verification.
    let bundle = acquire_pack(db_pool(state), &run.template_id, &run.locale)
        .await
        .map_err(|failure| OpsError {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code: failure.code,
            message: failure.message,
        })?;
    let groups = groups_of(run);
    remove_run_mirror(state, run.id).await;
    delete_run_owned(db_pool(state), run.id, false)
        .map_err(|error| OpsError::unavailable("sample_reset_failed", error))?;
    let new_revision = run.revision.saturating_add(1);
    let participants = seed_participants(db_pool(state), run.id, template, false)
        .map_err(|error| OpsError::unavailable("sample_participant_failed", error))?;
    let fresh = load_run(db_pool(state), run.id)
        .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?
        .ok_or_else(|| OpsError::unavailable("sample_storage_unavailable", "run disappeared"))?;
    seed_run_content(db_pool(state), &fresh, template, &bundle, &participants, true)
        .map_err(|error| OpsError::unavailable("sample_seed_failed", error))?;
    update_run_groups(db_pool(state), run.id, &groups, &bundle)
        .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
    mark_run_active(db_pool(state), run.id, new_revision, "pending")
        .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
    super::workday_pos_pack::sync_store_group(db_pool(state), owner_user_id, &groups);
    drop(mirror_run_drive(state, &fresh, owner_user_id, &groups).await);
    if let Ok(mut conn) = db_pool(state).get() {
        if let Err(error) = insert_event(
            &mut conn,
            run.id,
            new_revision,
            "run.reset",
            &super::catalog::GROUP_ORDER
                .iter()
                .flat_map(|group| {
                    catalog
                        .app_groups
                        .get(*group)
                        .cloned()
                        .unwrap_or_else(Vec::new)
                })
                .collect::<Vec<_>>(),
            Some(owner_user_id),
            None,
            None,
            &json!({"run_id": run.id, "revision": new_revision}),
        ) {
            log::debug!("sample-workday: could not record reset event: {error}");
        }
    }
    load_run(db_pool(state), run.id)
        .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?
        .ok_or_else(|| OpsError::unavailable("sample_storage_unavailable", "run disappeared"))
}

pub(crate) async fn mirror_after_drive_update(
    state: &AppState,
    run: &RunRow,
    owner_user_id: Uuid,
    object_id: Uuid,
) -> Result<(), String> {
    if !workday_store::run_has_group(run, "collaboration") {
        return Ok(());
    }
    mirror_single(state, run, owner_user_id, object_id)
        .await
        .map(|_| ())
}


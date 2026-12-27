//! Sample workday activation and resume orchestration (#4244).

use axum::http::StatusCode;
use botcore::shared::state::AppState;
use serde_json::json;
use uuid::Uuid;

use super::catalog::catalog;
use super::state::StoredSelection;
use super::workday_pack::acquire_pack;
use super::workday_store::{
    create_run, delete_run_owned, delete_unedited_drive_objects, find_resumable_run,
    insert_event, load_active_run, load_run, mark_run_active, seed_participants, seed_run_content,
    suspend_run, update_run_groups, update_run_locale, DriveObjectRow, RunRow,
};
use super::workday_ops::{
    db_pool, mirror_run_drive, remove_rows_from_drive, remove_run_mirror, write_selection,
    OpsError,
};

/// Applies one complete selection. The pack is verified before the database is
/// touched; a failed download/hash leaves the previously confirmed run and
/// selection untouched.
pub(crate) async fn apply_workday(
    state: &AppState,
    owner_user_id: Uuid,
    template_id: &str,
    groups: &[String],
    locale_code: &str,
    current: &StoredSelection,
) -> Result<(StoredSelection, RunRow, Vec<String>), OpsError> {
    let catalog = catalog().map_err(|error| OpsError::unavailable("sample_catalog_unavailable", error))?;
    let template = catalog
        .templates
        .get(template_id)
        .ok_or_else(|| OpsError::invalid("unknown sample template"))?;
    let bundle = acquire_pack(db_pool(state), template_id, locale_code)
        .await
        .map_err(|failure| OpsError {
            status: if failure.code == "sample_pack_unavailable" {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::UNPROCESSABLE_ENTITY
            },
            code: failure.code,
            message: failure.message,
        })?;
    let reference_date = catalog.reference_date.clone();
    let next_revision = current.revision.saturating_add(1);
    let new_revision = next_revision.min(i64::MAX as u64) as i64;
    let mut previous_active: Option<RunRow> = load_active_run(db_pool(state), owner_user_id)
        .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
    let mut removed_mirror_rows: Vec<DriveObjectRow> = Vec::new();
    let run = if let Some(active) = previous_active.clone() {
        if active.template_id == template_id {
            let locale_changed = active.locale != locale_code;
            if locale_changed {
                let removed = delete_unedited_drive_objects(db_pool(state), active.id)
                    .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
                removed_mirror_rows.extend(removed);
                update_run_locale(db_pool(state), active.id, locale_code, &bundle)
                    .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
            }
            update_run_groups(db_pool(state), active.id, groups, &bundle)
                .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
            let fresh = load_run(db_pool(state), active.id)
                .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?
                .ok_or_else(|| OpsError::unavailable("sample_storage_unavailable", "run disappeared"))?;
            let participants = seed_participants(db_pool(state), active.id, template, false)
                .map_err(|error| OpsError::unavailable("sample_participant_failed", error))?;
            if let Err(error) = seed_run_content(
                db_pool(state),
                &fresh,
                template,
                &bundle,
                &participants,
                locale_changed,
            ) {
                return Err(OpsError::unavailable("sample_seed_failed", error));
            }
            mark_run_active(db_pool(state), active.id, new_revision, "pending")
                .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
            fresh
        } else {
            let resumed = find_resumable_run(db_pool(state), owner_user_id, template_id)
                .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
            let run = if let Some(resumed) = resumed {
                resume_run(state, &resumed, template, &bundle, groups, locale_code).await?
            } else {
                create_fresh_run(
                    state,
                    owner_user_id,
                    template_id,
                    template,
                    &bundle,
                    groups,
                    locale_code,
                    &reference_date,
                )
                .await?
            };
            if let Some(old) = previous_active.take() {
                suspend_run(db_pool(state), old.id, "company switched")
                    .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
                remove_run_mirror(state, old.id).await;
            }
            load_run(db_pool(state), run.id)
                .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?
                .ok_or_else(|| OpsError::unavailable("sample_storage_unavailable", "run disappeared"))?
        }
    } else {
        let resumed = find_resumable_run(db_pool(state), owner_user_id, template_id)
            .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
        if let Some(resumed) = resumed {
            resume_run(state, &resumed, template, &bundle, groups, locale_code).await?
        } else {
            create_fresh_run(
                state,
                owner_user_id,
                template_id,
                template,
                &bundle,
                groups,
                locale_code,
                &reference_date,
            )
            .await?
        }
    };
    if !removed_mirror_rows.is_empty() {
        remove_rows_from_drive(state, &removed_mirror_rows).await;
    }
    let run = load_run(db_pool(state), run.id)
        .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?
        .ok_or_else(|| OpsError::unavailable("sample_storage_unavailable", "run disappeared"))?;
    mark_run_active(db_pool(state), run.id, new_revision, "pending")
        .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
    let (mirror_status, mirror_error) =
        mirror_run_drive(state, &run, owner_user_id, groups).await;
    if let Some(error) = mirror_error {
        log::debug!("sample-workday: mirror {mirror_status}: {error}");
    }
    let new_selection = StoredSelection {
        template: Some(template_id.to_string()),
        groups: groups.to_vec(),
        revision: next_revision,
        locale: Some(locale_code.to_string()),
        last_template: Some(template_id.to_string()),
    };
    if let Err(error) = write_selection(db_pool(state), owner_user_id, &new_selection) {
        return Err(OpsError::unavailable("sample_selection_not_saved", error));
    }
    super::workday_pos_pack::sync_store_group(db_pool(state), owner_user_id, groups);
    let affected = super::preview::affected_apps(
        current,
        &Some(template_id.to_string()),
        groups,
    );
    if let Ok(mut conn) = db_pool(state).get() {
        if let Err(error) = insert_event(
            &mut conn,
            run.id,
            new_revision,
            "selection.applied",
            &affected,
            Some(owner_user_id),
            None,
            None,
            &json!({
                "run_id": run.id,
                "template": template_id,
                "groups": groups,
                "locale": locale_code,
                "revision": new_revision
            }),
        ) {
            log::debug!("sample-workday: could not record selection event: {error}");
        }
    }
    let run = load_run(db_pool(state), run.id)
        .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?
        .ok_or_else(|| OpsError::unavailable("sample_storage_unavailable", "run disappeared"))?;
    Ok((new_selection, run, affected))
}

async fn create_fresh_run(
    state: &AppState,
    owner_user_id: Uuid,
    template_id: &str,
    template: &super::catalog::CatalogTemplate,
    bundle: &super::workday_pack::PackBundle,
    groups: &[String],
    locale_code: &str,
    reference_date: &str,
) -> Result<RunRow, OpsError> {
    let run = create_run(
        db_pool(state),
        owner_user_id,
        template_id,
        locale_code,
        reference_date,
        "UTC",
        groups,
        bundle,
    )
    .map_err(|_| {
        OpsError::unavailable("sample_storage_unavailable", "sample run could not be created")
    })?;
    let participants = seed_participants(db_pool(state), run.id, template, false)
        .map_err(|error| OpsError::unavailable("sample_participant_failed", error))?;
    if let Err(error) = seed_run_content(db_pool(state), &run, template, bundle, &participants, true) {
        if let Err(cleanup) = delete_run_owned(db_pool(state), run.id, true) {
            log::warn!("sample-workday: could not clean up failed run: {cleanup}");
        }
        return Err(OpsError::unavailable("sample_seed_failed", error));
    }
    Ok(run)
}

async fn resume_run(
    state: &AppState,
    run: &RunRow,
    template: &super::catalog::CatalogTemplate,
    bundle: &super::workday_pack::PackBundle,
    groups: &[String],
    locale_code: &str,
) -> Result<RunRow, OpsError> {
    let locale_changed = run.locale != locale_code;
    let mut removed_mirror_rows = Vec::new();
    if locale_changed {
        if let Ok(removed) = delete_unedited_drive_objects(db_pool(state), run.id) {
            removed_mirror_rows.extend(removed);
        }
        update_run_locale(db_pool(state), run.id, locale_code, bundle)
            .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
    }
    update_run_groups(db_pool(state), run.id, groups, bundle)
        .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?;
    let fresh = load_run(db_pool(state), run.id)
        .map_err(|error| OpsError::unavailable("sample_storage_unavailable", error))?
        .ok_or_else(|| OpsError::unavailable("sample_storage_unavailable", "run disappeared"))?;
    let participants = seed_participants(db_pool(state), run.id, template, true)
        .map_err(|error| OpsError::unavailable("sample_participant_failed", error))?;
    if let Err(error) = seed_run_content(
        db_pool(state),
        &fresh,
        template,
        bundle,
        &participants,
        locale_changed,
    ) {
        return Err(OpsError::unavailable("sample_seed_failed", error));
    }
    if !removed_mirror_rows.is_empty() {
        remove_rows_from_drive(state, &removed_mirror_rows).await;
    }
    Ok(fresh)
}


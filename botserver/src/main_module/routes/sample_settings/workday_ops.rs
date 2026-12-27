//! Activation, suspension, reset and Drive-mirror orchestration for sample
//! workday runs (#4244).

use axum::http::StatusCode;
use botcore::shared::state::AppState;
use uuid::Uuid;

use super::state::StoredSelection;
use super::workday_store::{
    self, drive_rows_for_run, list_drive_objects, load_drive_content, mark_drive_mirror,
    update_mirror_status, DriveObjectRow, RunRow,
};

#[derive(Debug)]
pub(crate) struct OpsError {
    pub(crate) status: StatusCode,
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

impl OpsError {
    pub(crate) fn unavailable(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::SERVICE_UNAVAILABLE,
            code,
            message: message.into(),
        }
    }

    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            code: "sample_activation_failed",
            message: message.into(),
        }
    }
}

pub(crate) fn db_pool(state: &AppState) -> &botlib::db_pool::DbPool {
    &state.conn
}

pub(crate) fn write_selection(
    pool: &botlib::db_pool::DbPool,
    owner_user_id: Uuid,
    selection: &StoredSelection,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| error.to_string())?;
    let value = serde_json::to_value(selection).map_err(|error| error.to_string())?;
    botsettings::settings_api::try_write_pref(
        &mut conn,
        owner_user_id,
        super::SAMPLE_PREF_KEY,
        &value,
    )
    .map(|_| ())
    .map_err(|error| error.to_string())
}

pub(crate) fn persist_selection(
    pool: &botlib::db_pool::DbPool,
    owner_user_id: Uuid,
    selection: &StoredSelection,
) {
    if let Err(error) = write_selection(pool, owner_user_id, selection) {
        log::warn!("sample-workday: could not persist selection after reset: {error}");
    }
}

pub(crate) fn groups_of(run: &RunRow) -> Vec<String> {
    serde_json::from_value(run.enabled_groups.clone()).unwrap_or_else(|_| Vec::new())
}

pub(crate) fn drive_location(run_id: Uuid, owner_user_id: Uuid, relative_path: &str) -> (String, String) {
    let owner = owner_user_id.to_string();
    let bucket = botdrive::user_scope::get_user_bucket(&owner);
    // Keep the training mirror in the reserved `.sample/` namespace outside the
    // ordinary `users/<owner>/` tree so normal Drive listings and search never
    // expose sample files. The learner sees these copies through the sample
    // Drive endpoints and the marked sample panel in the apps.
    let key = format!(
        ".sample/{}/{}/{}",
        owner,
        workday_store::run_short(run_id),
        relative_path.trim_matches('/')
    );
    (bucket, key)
}

pub(crate) async fn remove_rows_from_drive(state: &AppState, rows: &[DriveObjectRow]) {
    let Some(drive) = state.drive.as_ref() else {
        return;
    };
    for row in rows {
        if !row.drive_mirrored {
            continue;
        }
        if let (Some(bucket), Some(key)) = (row.drive_bucket.as_deref(), row.drive_key.as_deref()) {
            if let Err(error) = drive.delete_object(bucket, key).await {
                log::debug!("sample-workday: mirror delete skipped for {}: {error}", row.path);
            }
        }
    }
}

pub(crate) async fn remove_run_mirror(state: &AppState, run_id: Uuid) {
    if let Ok(rows) = drive_rows_for_run(db_pool(state), run_id) {
        remove_rows_from_drive(state, &rows).await;
        if let Err(error) =
            workday_store::clear_drive_mirror_columns(db_pool(state), run_id)
        {
            log::debug!("sample-workday: could not clear mirror columns: {error}");
        }
    }
}

async fn remove_stale_mirror_key(
    drive: &std::sync::Arc<dyn botlib::traits::DriveRepository>,
    bucket: &str,
    row: &DriveObjectRow,
    next_key: &str,
) {
    if !row.drive_mirrored {
        return;
    }
    let Some(previous) = row.drive_key.as_deref() else {
        return;
    };
    if previous == next_key {
        return;
    }
    let previous_bucket = row.drive_bucket.as_deref().unwrap_or(bucket);
    if let Err(error) = drive.delete_object(previous_bucket, previous).await {
        log::debug!("sample-workday: could not remove relocated mirror {}: {error}", row.path);
    }
}

pub(crate) async fn mirror_single(
    state: &AppState,
    run: &RunRow,
    owner_user_id: Uuid,
    object_id: Uuid,
) -> Result<(String, String), String> {
    let Some(drive) = state.drive.as_ref() else {
        return Err("Drive storage is not configured".to_string());
    };
    let content = load_drive_content(db_pool(state), run.id, &object_id.to_string())?
        .ok_or_else(|| "sample drive object disappeared".to_string())?;
    let rows = list_drive_objects(db_pool(state), run.id)?;
    let row = rows
        .into_iter()
        .find(|row| row.id == object_id)
        .ok_or_else(|| "sample drive object is missing".to_string())?;
    let (bucket, key) = drive_location(run.id, owner_user_id, &row.path);
    drive
        .create_bucket_if_not_exists(&bucket)
        .await
        .map_err(|error| format!("create sample drive bucket: {error}"))?;
    drive
        .put_object(&bucket, &key, content.content, Some(row.mime_type.as_str()))
        .await
        .map_err(|error| format!("mirror sample drive file: {error}"))?;
    remove_stale_mirror_key(drive, &bucket, &row, &key).await;
    mark_drive_mirror(db_pool(state), run.id, row.id, &bucket, &key, true)?;
    Ok((bucket, key))
}

pub(crate) async fn mirror_run_drive(
    state: &AppState,
    run: &RunRow,
    owner_user_id: Uuid,
    groups: &[String],
) -> (String, Option<String>) {
    if !groups.iter().any(|group| group == "collaboration") {
        remove_run_mirror(state, run.id).await;
        return ("not_enabled".to_string(), None);
    }
    let Some(drive) = state.drive.as_ref() else {
        if let Err(error) = update_mirror_status(
            db_pool(state),
            run.id,
            "unavailable",
            Some("Drive storage is not configured; working copies stay in the sample store"),
        ) {
            log::debug!("sample-workday: could not store unavailable mirror status: {error}");
        }
        return (
            "unavailable".to_string(),
            Some("Drive storage is not configured; working copies stay in the sample store".to_string()),
        );
    };
    let rows = match list_drive_objects(db_pool(state), run.id) {
        Ok(rows) => rows,
        Err(error) => {
            if let Err(store_error) =
                update_mirror_status(db_pool(state), run.id, "failed", Some(&error))
            {
                log::debug!("sample-workday: could not store failed mirror status: {store_error}");
            }
            return ("failed".to_string(), Some(error));
        }
    };
    // Remove stale mirrors from a previous locale/group set.
    let mut failed: Option<String> = None;
    for row in &rows {
        let (bucket, key) = drive_location(run.id, owner_user_id, &row.path);
        let content = match load_drive_content(db_pool(state), run.id, &row.id.to_string()) {
            Ok(Some(content)) => content,
            Ok(None) => continue,
            Err(error) => {
                failed = Some(error);
                continue;
            }
        };
        if let Err(error) = drive.create_bucket_if_not_exists(&bucket).await {
            failed = Some(format!("create sample drive bucket: {error}"));
            continue;
        }
        match drive
            .put_object(&bucket, &key, content.content, Some(row.mime_type.as_str()))
            .await
        {
            Ok(()) => {
                remove_stale_mirror_key(drive, &bucket, row, &key).await;
                if let Err(error) =
                    mark_drive_mirror(db_pool(state), run.id, row.id, &bucket, &key, true)
                {
                    log::debug!("sample-workday: could not mark mirrored drive object: {error}");
                }
            }
            Err(error) => {
                failed = Some(format!("mirror sample drive file {}: {error}", row.path));
            }
        }
    }
    if let Some(error) = failed {
        if let Err(store_error) =
            update_mirror_status(db_pool(state), run.id, "failed", Some(&error))
        {
            log::debug!("sample-workday: could not store failed mirror status: {store_error}");
        }
        ("failed".to_string(), Some(error))
    } else {
        if let Err(store_error) = update_mirror_status(db_pool(state), run.id, "mirrored", None) {
            log::debug!("sample-workday: could not store mirrored status: {store_error}");
        }
        ("mirrored".to_string(), None)
    }
}

pub(crate) use super::workday_ops_apply::apply_workday;
pub(crate) use super::workday_ops_lifecycle::{mirror_after_drive_update, reset_run, turn_off};
pub(crate) use super::workday_ops_summary::{run_summary, selection_summary};

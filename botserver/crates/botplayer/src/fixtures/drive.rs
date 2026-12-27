//! Idempotent Drive upload for the Player sample media.
//!
//! Objects are written only when absent, so a rerun never replaces a file the
//! user edited. The personal Drive path (`users/<id>/Player/...`) is what the
//! Player library lists with `scope=user`; the sample bot workspace copy lets
//! the `/api/player/{bot_id}/...` routes exercise the same media.

use std::sync::Arc;

use botcore::shared::state::AppState;
use uuid::Uuid;

use super::{sample_media, SAMPLE_MEDIA_FOLDER};

fn user_bucket(user_id: Uuid) -> String {
    format!("user-{user_id}")
}

fn user_key(user_id: Uuid, file_name: &str) -> String {
    format!("users/{user_id}/{SAMPLE_MEDIA_FOLDER}{file_name}")
}

/// Uploads the four sample files into one user's personal Drive and, when
/// asked, into the sample bot workspace. Returns `true` when every target
/// object exists at the end of the run.
pub async fn seed_drive_for_user(
    state: &Arc<AppState>,
    user_id: Uuid,
    include_bot_workspace: bool,
) -> bool {
    let Some(drive) = state.drive.as_ref() else {
        return false;
    };
    let bucket = user_bucket(user_id);
    if let Err(error) = drive.create_bucket_if_not_exists(&bucket).await {
        log::warn!("player fixture: could not prepare user bucket: {error}");
        return false;
    }
    let mut ok = true;
    for media in sample_media() {
        let key = user_key(user_id, media.file_name);
        match drive.object_exists(&bucket, &key).await {
            Ok(true) => continue,
            Ok(false) => {}
            Err(error) => {
                log::warn!("player fixture: object check failed for {}: {error}", media.file_name);
                ok = false;
                continue;
            }
        }
        if let Err(error) = drive
            .put_object(&bucket, &key, media.bytes.to_vec(), Some(media.mime_type))
            .await
        {
            log::warn!("player fixture: upload failed for {}: {error}", media.file_name);
            ok = false;
        }
    }

    if include_bot_workspace {
        let location = crate::bot_location(state, "sample");
        if let Err(error) = drive.create_bucket_if_not_exists(&location.bucket).await {
            log::warn!("player fixture: could not prepare sample bot bucket: {error}");
            return false;
        }
        for media in sample_media() {
            let key = location.key_for(&format!("media/{}", media.file_name));
            match drive.object_exists(&location.bucket, &key).await {
                Ok(true) => continue,
                Ok(false) => {}
                Err(error) => {
                    log::warn!("player fixture: sample bot check failed for {}: {error}", media.file_name);
                    ok = false;
                    continue;
                }
            }
            if let Err(error) = drive
                .put_object(
                    &location.bucket,
                    &key,
                    media.bytes.to_vec(),
                    Some(media.mime_type),
                )
                .await
            {
                log::warn!("player fixture: sample bot upload failed for {}: {error}", media.file_name);
                ok = false;
            }
        }
    }
    ok
}

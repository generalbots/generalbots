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
    branch: Uuid,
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
                log::warn!(
                    "player fixture: object check failed for {}: {error}",
                    media.file_name
                );
                ok = false;
                continue;
            }
        }
        if let Err(error) = drive
            .put_object(&bucket, &key, media.bytes.to_vec(), Some(media.mime_type))
            .await
        {
            log::warn!(
                "player fixture: upload failed for {}: {error}",
                media.file_name
            );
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
                    log::warn!(
                        "player fixture: sample bot check failed for {}: {error}",
                        media.file_name
                    );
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
                log::warn!(
                    "player fixture: sample bot upload failed for {}: {error}",
                    media.file_name
                );
                ok = false;
            }
        }
    }
    if !ok {
        return false;
    }
    let pool = state.conn.clone();
    tokio::task::spawn_blocking(move || {
        let Ok(mut conn) = pool.get() else {
            return false;
        };
        index_media(&mut conn, branch, user_id).is_ok()
    })
    .await
    .unwrap_or(false)
}

fn index_media(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    user: Uuid,
) -> diesel::QueryResult<()> {
    use diesel::prelude::*;
    use diesel::sql_types::{BigInt, Text, Uuid as SqlUuid};
    conn.transaction(|conn| {
        for media in sample_media() {
            let path = user_key(user, media.file_name);
            let id = super::fixture_id(branch, &format!("drive:{path}"));
            diesel::sql_query(
                "INSERT INTO drive_files
                (id, branch_id, user_id, scope, file_path, path, name, file_type, mime_type, file_size)
                VALUES ($1,$2,$3,'user',$4,$4,$5,$6,$7,$8)
                ON CONFLICT DO NOTHING"
            )
            .bind::<SqlUuid,_>(id)
            .bind::<SqlUuid,_>(branch)
            .bind::<SqlUuid,_>(user)
            .bind::<Text,_>(path)
            .bind::<Text,_>(media.file_name)
            .bind::<Text,_>(media.file_name.rsplit('.').next().unwrap_or_default())
            .bind::<Text,_>(media.mime_type)
            .bind::<BigInt,_>(media.bytes.len() as i64)
            .execute(conn)?;
        }
        Ok(())
    })
}

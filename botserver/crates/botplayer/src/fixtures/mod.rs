//! Deterministic, idempotent, branch-scoped sample fixture for the Player app (#4765).
//!
//! The fixture seeds one branch-scoped playlist with the four small media
//! formats the MVP exercises (document/PDF, image, audio and video) plus
//! deterministic playback events. The matching Drive objects are small real
//! media files embedded in this crate and uploaded under the caller's personal
//! Drive (`users/<id>/Player/...`) so the library lists them on a fresh sample
//! tenant. Every database row derives its UUID from the branch and uses
//! `ON CONFLICT DO NOTHING`, and every Drive write checks `object_exists`, so
//! re-running never duplicates rows or overwrites a user file. Real tenants
//! never auto-seed the fixture; only the dedicated sample branch does.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use axum::extract::{Json, State};
use axum::http::{HeaderMap, StatusCode};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text, Uuid as SqlUuid};
use serde::Serialize;
use uuid::Uuid;

use botcore::shared::state::AppState;

pub mod drive;
pub mod media;

pub use media::{sample_media, SampleMedia};

/// Dedicated sample branch (mirrors `botsampledata::sample::SAMPLE_BRANCH_ID`).
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
/// Dedicated sample bot bound to the sample branch.
pub const SAMPLE_BOT_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004);
/// Primary demo user (`user@sample.com`).
pub const SAMPLE_USER_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010);
/// Folder inside the personal Drive where the sample media lives.
pub const SAMPLE_MEDIA_FOLDER: &str = "Player/";
/// Stable fixture version returned by the explicit seed action.
pub const FIXTURE_VERSION: &str = "player-mvp-v1";

/// Playlist fixture metadata. Paths are relative to the caller's personal
/// Drive root so any sample-branch user can play the same branch fixture.
pub const SAMPLE_PLAYLIST_NAME: &str = "Sample media";
pub const SAMPLE_PLAYLIST_VISIBILITY: &str = "org";

pub struct SamplePlaylistItem {
    pub key: &'static str,
    pub media_path: &'static str,
    pub title: &'static str,
    pub position: i32,
}

pub const SAMPLE_PLAYLIST_ITEMS: [SamplePlaylistItem; 4] = [
    SamplePlaylistItem {
        key: "document",
        media_path: "Player/sample-document.pdf",
        title: "sample-document.pdf",
        position: 0,
    },
    SamplePlaylistItem {
        key: "image",
        media_path: "Player/sample-image.png",
        title: "sample-image.png",
        position: 1,
    },
    SamplePlaylistItem {
        key: "audio",
        media_path: "Player/sample-audio.mp3",
        title: "sample-audio.mp3",
        position: 2,
    },
    SamplePlaylistItem {
        key: "video",
        media_path: "Player/sample-video.mp4",
        title: "sample-video.mp4",
        position: 3,
    },
];

pub struct SamplePlaybackEvent {
    pub key: &'static str,
    pub item_key: &'static str,
    pub media_path: &'static str,
    pub event_type: &'static str,
    pub position_seconds: i32,
}

pub const SAMPLE_PLAYBACK_EVENTS: [SamplePlaybackEvent; 2] = [
    SamplePlaybackEvent {
        key: "play-audio",
        item_key: "audio",
        media_path: "Player/sample-audio.mp3",
        event_type: "play",
        position_seconds: 0,
    },
    SamplePlaybackEvent {
        key: "complete-video",
        item_key: "video",
        media_path: "Player/sample-video.mp4",
        event_type: "complete",
        position_seconds: 5,
    },
];

/// Deterministic fixture UUID in the same `gb-sample` namespace as the other
/// app packs; includes the branch so two branches never collide.
pub fn fixture_id(branch: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{branch}:player:{key}").as_bytes(),
    )
}

pub fn sample_playlist_id(branch: Uuid) -> Uuid {
    fixture_id(branch, "playlist-main")
}

pub fn sample_item_id(branch: Uuid, item_key: &str) -> Uuid {
    fixture_id(branch, &format!("item:{item_key}"))
}

pub fn sample_event_id(branch: Uuid, event_key: &str) -> Uuid {
    fixture_id(branch, &format!("event:{event_key}"))
}

#[derive(Debug, Serialize)]
pub struct FixtureReport {
    pub fixture: String,
    pub branch_id: Uuid,
    pub playlist_id: Uuid,
    pub media_files: usize,
    pub inserted_rows: usize,
    pub drive_seeded: bool,
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    n: i64,
}

fn branch_exists(conn: &mut PgConnection, branch: Uuid) -> Result<bool, diesel::result::Error> {
    let row: CountRow =
        diesel::sql_query("SELECT COUNT(*)::bigint AS n FROM branches WHERE id = $1")
            .bind::<SqlUuid, _>(branch)
            .get_result(conn)?;
    Ok(row.n > 0)
}

/// Inserts the branch-scoped playlist, its ordered items and deterministic
/// playback events. Safe to call repeatedly.
pub fn ensure_rows(
    conn: &mut PgConnection,
    branch: Uuid,
    owner: Option<Uuid>,
) -> Result<usize, diesel::result::Error> {
    if !branch_exists(conn, branch)? {
        return Ok(0);
    }
    let playlist_id = sample_playlist_id(branch);
    let mut inserted = 0usize;
    inserted += diesel::sql_query(
        "INSERT INTO player_playlists
            (id, branch_id, user_id, name, visibility, created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5,
                 TIMESTAMPTZ '2026-12-01T09:00:00Z',
                 TIMESTAMPTZ '2026-12-01T09:00:00Z')
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(playlist_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<Nullable<SqlUuid>, _>(owner)
    .bind::<Text, _>(SAMPLE_PLAYLIST_NAME)
    .bind::<Text, _>(SAMPLE_PLAYLIST_VISIBILITY)
    .execute(conn)?;

    for item in &SAMPLE_PLAYLIST_ITEMS {
        let id = sample_item_id(branch, item.key);
        inserted += diesel::sql_query(
            "INSERT INTO player_playlist_items
                (id, playlist_id, media_path, title, position, added_at)
             VALUES ($1, $2, $3, $4, $5, TIMESTAMPTZ '2026-12-01T09:00:00Z')
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(playlist_id)
        .bind::<Text, _>(item.media_path)
        .bind::<Text, _>(item.title)
        .bind::<diesel::sql_types::Int4, _>(item.position)
        .execute(conn)?;
    }

    for event in &SAMPLE_PLAYBACK_EVENTS {
        let id = sample_event_id(branch, event.key);
        let item_id = sample_item_id(branch, event.item_key);
        inserted += diesel::sql_query(
            "INSERT INTO player_playback_events
                (id, playlist_id, item_id, user_id, media_path, event_type,
                 position_seconds, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7,
                     TIMESTAMPTZ '2026-12-01T09:00:00Z')
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<Nullable<SqlUuid>, _>(Some(playlist_id))
        .bind::<Nullable<SqlUuid>, _>(Some(item_id))
        .bind::<Nullable<SqlUuid>, _>(owner)
        .bind::<Text, _>(event.media_path)
        .bind::<Text, _>(event.event_type)
        .bind::<diesel::sql_types::Int4, _>(event.position_seconds)
        .execute(conn)?;
    }
    Ok(inserted)
}

static SAMPLE_DRIVE_SEEDED: AtomicBool = AtomicBool::new(false);

/// Auto-seeds the sample branch fixture on player API requests. Real branches
/// are left untouched, and the Drive upload only runs once per process for the
/// sample user after it succeeds.
pub async fn ensure_for_request(state: &Arc<AppState>, headers: &HeaderMap) {
    let pool = state.conn.clone();
    let hdrs = headers.clone();
    let scope = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;
        let scope = crate::playlists::resolve_scope(&hdrs, &mut conn);
        let branch = scope.branch_id;
        if branch == SAMPLE_BRANCH_ID && branch_exists(&mut conn, branch).unwrap_or(false) {
            if let Err(error) = ensure_rows(&mut conn, branch, Some(SAMPLE_USER_ID)) {
                log::warn!("player fixture rows: {error}");
            }
        }
        Some(scope)
    })
    .await;

    let scope = match scope {
        Ok(Some(scope)) => scope,
        _ => return,
    };
    if scope.branch_id != SAMPLE_BRANCH_ID {
        return;
    }
    let caller = scope.user_id.unwrap_or(SAMPLE_USER_ID);
    if caller == SAMPLE_USER_ID {
        if SAMPLE_DRIVE_SEEDED.load(Ordering::Relaxed) {
            return;
        }
        if drive::seed_drive_for_user(state, SAMPLE_USER_ID, SAMPLE_BRANCH_ID, true).await {
            SAMPLE_DRIVE_SEEDED.store(true, Ordering::Relaxed);
        }
        return;
    }
    drive::seed_drive_for_user(state, caller, scope.branch_id, false).await;
}

/// `POST /api/player/fixtures/seed` — explicitly seeds the caller's branch
/// fixture (or the sample branch when no branch claim is present).
pub async fn seed_fixture(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<FixtureReport>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.conn.clone();
    let hdrs = headers.clone();
    let seeded =
        tokio::task::spawn_blocking(move || -> Result<(Uuid, Uuid, usize, bool), String> {
            let mut conn = pool.get().map_err(|error| format!("Pool error: {error}"))?;
            let scope = crate::playlists::resolve_scope(&hdrs, &mut conn);
            let branch = if scope.branch_id.is_nil() {
                SAMPLE_BRANCH_ID
            } else {
                scope.branch_id
            };
            let owner = scope.user_id.unwrap_or(SAMPLE_USER_ID);
            let inserted =
                ensure_rows(&mut conn, branch, Some(owner)).map_err(|error| error.to_string())?;
            Ok((branch, owner, inserted, branch == SAMPLE_BRANCH_ID))
        })
        .await;

    let (branch, owner, inserted, sample_branch) = match seeded {
        Ok(Ok(value)) => value,
        Ok(Err(error)) => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &error, "botplayer::fixtures::seed_fixture", None
                    )
                })),
            ))
        }
        Err(error) => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &error, "botplayer::fixtures::seed_fixture", None
                    )
                })),
            ))
        }
    };
    let drive_seeded = drive::seed_drive_for_user(&state, owner, branch, sample_branch).await;
    Ok(Json(FixtureReport {
        fixture: FIXTURE_VERSION.to_string(),
        branch_id: branch,
        playlist_id: sample_playlist_id(branch),
        media_files: sample_media().len(),
        inserted_rows: inserted,
        drive_seeded,
    }))
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

//! Playlist persistence for the media player.
//!
//! Playlists are stored per branch (org scope) with an optional owner; items
//! reference drive media paths with an explicit order. Playback events are
//! recorded for per-item analytics (plays, watch time, completion).

pub(crate) use axum::{ extract::{Path, State}, http::{HeaderMap, StatusCode}, response::Json, };
pub(crate) use chrono::Utc;
pub(crate) use diesel::prelude::*;
pub(crate) use diesel::result::OptionalExtension;
pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use std::sync::Arc;
pub(crate) use uuid::Uuid;
pub(crate) use botcore::shared::state::AppState;

/// Maximum playlist length and item-title length to keep the surface sane.
const MAX_PLAYLIST_ITEMS: usize = 500;
const MAX_TITLE_LEN: usize = 255;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistSummary {
    pub id: Uuid,
    pub name: String,
    pub visibility: String,
    pub item_count: i64,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistItem {
    pub id: Uuid,
    pub media_path: String,
    pub title: String,
    pub position: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaylistDetail {
    pub id: Uuid,
    pub name: String,
    pub visibility: String,
    pub items: Vec<PlaylistItem>,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreatePlaylistRequest {
    pub name: String,
    #[serde(default = "default_visibility")]
    pub visibility: String,
}

#[derive(Debug, Deserialize)]
pub struct AddItemRequest {
    pub media_path: String,
    pub title: String,
}

#[derive(Debug, Deserialize)]
pub struct ReorderRequest {
    pub item_ids: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct PlaybackEventRequest {
    pub playlist_id: Option<Uuid>,
    pub item_id: Option<Uuid>,
    pub media_path: String,
    #[serde(default = "default_event_type")]
    pub event_type: String,
    pub position_seconds: Option<i32>,
}

#[derive(diesel::QueryableByName)]
struct PlaylistSummaryRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    name: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    visibility: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: chrono::DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    updated_at: chrono::DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Int8)]
    item_count: i64,
}

#[derive(diesel::QueryableByName)]
struct PlaylistItemRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    media_path: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    title: String,
    #[diesel(sql_type = diesel::sql_types::Int4)]
    position: i32,
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = diesel::sql_types::Int8)]
    count: i64,
}

#[derive(diesel::QueryableByName)]
struct AnalyticsRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    media_path: String,
    #[diesel(sql_type = diesel::sql_types::Int8)]
    plays: i64,
    #[diesel(sql_type = diesel::sql_types::Int8)]
    completions: i64,
    #[diesel(sql_type = diesel::sql_types::Int8)]
    watch_seconds: i64,
}

mod db_err;
mod default_visibility;
mod default_event_type;
mod resolve_branch;
mod into_summary;
mod update_playlist;
mod remove_item;

use db_err::*;
use default_visibility::*;
use default_event_type::*;
pub(crate) use resolve_branch::*;
pub use into_summary::*;
pub use update_playlist::*;
pub use remove_item::*;

/// True when the playlist exists in the caller's branch and the caller may see
/// it (`private` playlists belong to their user; `org`/`public` are branch-wide).
pub(super) fn playlist_accessible(
    conn: &mut PgConnection,
    playlist_id: Uuid,
    scope: PlaylistScope,
) -> Result<bool, diesel::result::Error> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Int8)]
        n: i64,
    }
    let row: Row = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS n FROM player_playlists
         WHERE id = $1 AND branch_id = $2
           AND (visibility <> 'private' OR user_id IS NULL OR user_id = $3)",
    )
    .bind::<diesel::sql_types::Uuid, _>(playlist_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(scope.user_id)
    .get_result(conn)?;
    Ok(row.n > 0)
}

/// Trims a playlist title and enforces the stored length limit. Returns `None`
/// when the title is empty or longer than `MAX_TITLE_LEN` characters, so the
/// caller can answer 400 (create) or treat the field as absent (patch).
fn normalize_playlist_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_TITLE_LEN {
        return None;
    }
    Some(trimmed.to_string())
}

/// Visibility is a closed set: anything else is rejected instead of being
/// stored, so a typo cannot produce a playlist nobody (or everybody) can see.
fn normalize_visibility(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    match trimmed {
        "private" | "org" | "public" => Some(trimmed.to_string()),
        _ => None,
    }
}

#[cfg(test)]
#[path = "validation_tests.rs"]
mod validation_tests;

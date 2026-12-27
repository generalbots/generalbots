//! Deterministic, idempotent sample data for the Video AI MVP (#4787).
//!
//! The fixture is written through the same tenant columns the app reads:
//! `monitoring_cameras` and `monitoring_events` carry `organization_id` plus
//! `bot_id` (the bot is bound to the sample branch), and `video_projects`
//! carries the creating organization/user. Every id is a UUIDv5 derived from
//! `(branch, "video", key)` using the shared `gb-sample` namespace, so running
//! the seed twice never duplicates a row and never overwrites user edits.
//!
//! `seed_drive_objects` writes the matching snapshots and clip object into the
//! bot's Drive bucket. Callers supply the bucket and prefix resolved for that
//! bot; no credentials, cameras or network endpoints are embedded here.

use chrono::{Duration, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{
    BigInt, Bool, Double, Integer, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid,
};
use serde_json::json;
use uuid::Uuid;

pub(crate) use crate::fixture_data::{CameraSeed, EventSeed, SnapshotSeed, CAMERAS, EVENTS, SNAPSHOTS};
pub use crate::fixture_drive::{
    sample_clip_mp4, seed_drive_objects, snapshot_svg, DRIVE_LOBBY_CLIP, DRIVE_LOBBY_SNAPSHOT,
    DRIVE_PARKING_CLIP, DRIVE_PARKING_SNAPSHOT, DRIVE_VIDEO_DIR, DRIVE_WAREHOUSE_SNAPSHOT,
};

pub const SAMPLE_MARKER: &str = "gb-sample";

/// Scope supplied by the sample-data caller. Nil ids are rejected so a bad
/// caller can never write demo rows into the global scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixtureScope {
    pub organization_id: Uuid,
    pub bot_id: Uuid,
    pub branch_id: Uuid,
    pub user_id: Uuid,
}

impl FixtureScope {
    pub fn is_scoped(&self) -> bool {
        !self.organization_id.is_nil()
            && !self.bot_id.is_nil()
            && !self.branch_id.is_nil()
            && !self.user_id.is_nil()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeededRow {
    pub table: &'static str,
    pub id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureReport {
    pub inserted: usize,
    pub rows: Vec<SeededRow>,
}

/// Same deterministic id formula as `botsampledata::branch::row_id` so the
/// branch ledger can register these rows without a second mapping.
pub fn fixture_id(branch_id: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("{SAMPLE_MARKER}:{branch_id}:video:{key}").as_bytes(),
    )
}

/// Seed monitoring cameras, detection events, snapshots, a sample project,
/// two clips, one completed export and its analytics row.
pub fn seed_sample(
    conn: &mut PgConnection,
    scope: &FixtureScope,
) -> Result<FixtureReport, String> {
    if !scope.is_scoped() {
        return Err("video fixture requires non-nil org, bot, branch and user scope".to_string());
    }
    let now = Utc::now();
    let branch_meta = json!({
        "marker": SAMPLE_MARKER,
        "branch_id": scope.branch_id,
        "fixture": "video",
    });
    let mut rows = Vec::new();
    let mut inserted = 0usize;

    for camera in CAMERAS {
        let id = fixture_id(scope.branch_id, camera.key);
        let seen = if camera.online {
            now
        } else {
            now - Duration::hours(2)
        };
        inserted += sql_query(
            "INSERT INTO monitoring_cameras \
             (id, bot_id, organization_id, name, rtsp_url, location, enabled, status, \
              detection_zones, fps_target, resolution, last_frame_at, last_seen_at, \
              created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, true, $7, '[]'::jsonb, 5, '1280x720', $8, $8, NOW(), NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(scope.organization_id)
        .bind::<Text, _>(camera.name)
        .bind::<Text, _>(camera.rtsp_url)
        .bind::<Text, _>(camera.location)
        .bind::<Text, _>(camera.status)
        .bind::<Timestamptz, _>(seen)
        .execute(conn)
        .map_err(|error| format!("video fixture camera {}: {error}", camera.key))?;
        rows.push(SeededRow {
            table: "monitoring_cameras",
            id,
        });
    }

    for event in EVENTS {
        let id = fixture_id(scope.branch_id, event.key);
        let detected_at = now - Duration::minutes(event.minutes_ago);
        let acknowledged_at = event
            .ack_minutes_ago
            .map(|minutes| now - Duration::minutes(minutes));
        inserted += sql_query(
            "INSERT INTO monitoring_events \
             (id, bot_id, camera_id, organization_id, event_type, severity, confidence, \
              description, snapshot_url, metadata, detected_at, acknowledged_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NULL, $9, $10, $11) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(scope.bot_id)
        .bind::<SqlUuid, _>(fixture_id(scope.branch_id, event.camera_key))
        .bind::<SqlUuid, _>(scope.organization_id)
        .bind::<Text, _>(event.event_type)
        .bind::<Text, _>(event.severity)
        .bind::<Double, _>(event.confidence)
        .bind::<Text, _>(event.description)
        .bind::<Jsonb, _>(&branch_meta)
        .bind::<Timestamptz, _>(detected_at)
        .bind::<Nullable<Timestamptz>, _>(acknowledged_at)
        .execute(conn)
        .map_err(|error| format!("video fixture event {}: {error}", event.key))?;
        rows.push(SeededRow {
            table: "monitoring_events",
            id,
        });
    }

    for snapshot in SNAPSHOTS {
        let id = fixture_id(scope.branch_id, snapshot.key);
        let captured_at = now - Duration::minutes(snapshot.minutes_ago);
        inserted += sql_query(
            "INSERT INTO monitoring_snapshots \
             (id, camera_id, event_id, storage_path, thumbnail_path, width, height, \
              file_size, captured_at) \
             VALUES ($1, $2, $3, $4, $4, $5, $6, $7, $8) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(fixture_id(scope.branch_id, snapshot.camera_key))
        .bind::<SqlUuid, _>(fixture_id(scope.branch_id, snapshot.event_key))
        .bind::<Text, _>(snapshot.storage_path)
        .bind::<Integer, _>(snapshot.width)
        .bind::<Integer, _>(snapshot.height)
        .bind::<BigInt, _>(snapshot.file_size)
        .bind::<Timestamptz, _>(captured_at)
        .execute(conn)
        .map_err(|error| format!("video fixture snapshot {}: {error}", snapshot.key))?;
        rows.push(SeededRow {
            table: "monitoring_snapshots",
            id,
        });
    }

    let project_id = fixture_id(scope.branch_id, "project-lobby-review");
    inserted += sql_query(
        "INSERT INTO video_projects \
         (id, organization_id, created_by, name, description, resolution_width, resolution_height, \
          fps, total_duration_ms, timeline_json, layers_json, audio_tracks_json, playhead_ms, \
          selection_json, zoom_level, thumbnail_url, status, created_at, updated_at) \
         VALUES ($1, $2, $3, 'Sample lobby review', 'Recorded lobby and parking clips', \
                 1280, 720, 25, 20000, '{\"clips\":[]}'::jsonb, '[]'::jsonb, '[]'::jsonb, 0, \
                 '{\"type\":\"None\"}'::jsonb, 1.0, NULL, 'completed', NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(project_id)
    .bind::<SqlUuid, _>(scope.organization_id)
    .bind::<SqlUuid, _>(scope.user_id)
    .execute(conn)
    .map_err(|error| format!("video fixture project: {error}"))?;
    rows.push(SeededRow {
        table: "video_projects",
        id: project_id,
    });

    let clips = [
        ("clip-lobby", "Lobby person detected", DRIVE_LOBBY_CLIP, 0i32, 12_000i64),
        (
            "clip-parking",
            "Parking vehicle detected",
            DRIVE_PARKING_CLIP,
            1i32,
            8_000i64,
        ),
    ];
    for (key, name, source, order, duration) in clips {
        let id = fixture_id(scope.branch_id, key);
        inserted += sql_query(
            "INSERT INTO video_clips \
             (id, project_id, name, source_url, start_ms, duration_ms, trim_in_ms, trim_out_ms, \
              volume, clip_order, transition_in, transition_out, created_at) \
             VALUES ($1, $2, $3, $4, 0, $5, 0, $5, 1.0, $6, NULL, NULL, NOW()) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(id)
        .bind::<SqlUuid, _>(project_id)
        .bind::<Text, _>(name)
        .bind::<Text, _>(source)
        .bind::<BigInt, _>(duration)
        .bind::<Integer, _>(order)
        .execute(conn)
        .map_err(|error| format!("video fixture clip {key}: {error}"))?;
        rows.push(SeededRow {
            table: "video_clips",
            id,
        });
    }

    let export_id = fixture_id(scope.branch_id, "export-lobby-clip");
    inserted += sql_query(
        "INSERT INTO video_exports \
         (id, project_id, format, quality, status, progress, output_url, error_message, \
          created_at, completed_at, gbdrive_path) \
         VALUES ($1, $2, 'mp4', '720p', 'completed', 100, NULL, NULL, \
                 NOW(), NOW(), $3) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(export_id)
    .bind::<SqlUuid, _>(project_id)
    .bind::<Text, _>(DRIVE_LOBBY_CLIP)
    .execute(conn)
    .map_err(|error| format!("video fixture export: {error}"))?;
    rows.push(SeededRow {
        table: "video_exports",
        id: export_id,
    });

    let analytics_id = fixture_id(scope.branch_id, "analytics-lobby-clip");
    inserted += sql_query(
        "INSERT INTO video_analytics \
         (id, project_id, export_id, views, unique_viewers, total_watch_time_ms, \
          avg_watch_percent, completions, shares, likes, engagement_score, \
          viewer_retention_json, geography_json, device_json, created_at, updated_at) \
         VALUES ($1, $2, $3, 128, 64, 480000, 0.74, 71, 9, 27, 48.5, \
                 '[]'::jsonb, '{\"BR\":96,\"US\":32}'::jsonb, \
                 '{\"desktop\":80,\"mobile\":44,\"tablet\":4,\"tv\":0}'::jsonb, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(analytics_id)
    .bind::<SqlUuid, _>(project_id)
    .bind::<SqlUuid, _>(export_id)
    .execute(conn)
    .map_err(|error| format!("video fixture analytics: {error}"))?;
    rows.push(SeededRow {
        table: "video_analytics",
        id: analytics_id,
    });

    if table_exists(conn, "drive_files") {
        for (key, path, ftype, mime, size) in [
            (
                "drive-lobby-snapshot",
                "/video/snapshots/lobby-frame.svg",
                "svg",
                "image/svg+xml",
                1_824i64,
            ),
            (
                "drive-parking-snapshot",
                "/video/snapshots/parking-lot-frame.svg",
                "svg",
                "image/svg+xml",
                1_640i64,
            ),
            (
                "drive-warehouse-snapshot",
                "/video/snapshots/warehouse-frame.svg",
                "svg",
                "image/svg+xml",
                1_512i64,
            ),
            (
                "drive-lobby-clip",
                "/video/clips/lobby-excerpt.mp4",
                "mp4",
                "video/mp4",
                2_946i64,
            ),
            (
                "drive-parking-clip",
                "/video/clips/parking-excerpt.mp4",
                "mp4",
                "video/mp4",
                2_946i64,
            ),
        ] {
            let id = fixture_id(scope.branch_id, key);
            let name = path.rsplit('/').next().unwrap_or(path);
            inserted += sql_query(
                "INSERT INTO drive_files \
                 (id, file_path, file_type, last_modified, file_size, indexed, user_id, scope, \
                  branch_id, path, name, mime_type, created_at, updated_at) \
                 VALUES ($1, $2, $3, NOW(), $4, true, $5, 'user', $6, $7, $8, $9, NOW(), NOW()) \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(id)
            .bind::<Text, _>(path)
            .bind::<Text, _>(ftype)
            .bind::<BigInt, _>(size)
            .bind::<SqlUuid, _>(scope.user_id)
            .bind::<SqlUuid, _>(scope.branch_id)
            .bind::<Text, _>(path)
            .bind::<Text, _>(name)
            .bind::<Text, _>(mime)
            .execute(conn)
            .map_err(|error| format!("video fixture drive row {key}: {error}"))?;
            rows.push(SeededRow {
                table: "drive_files",
                id,
            });
        }
    }

    Ok(FixtureReport { inserted, rows })
}

fn table_exists(conn: &mut PgConnection, name: &str) -> bool {
    #[derive(diesel::QueryableByName)]
    struct Exists {
        #[diesel(sql_type = Bool)]
        exists: bool,
    }
    let result: Result<Exists, _> =
        sql_query("SELECT to_regclass($1) IS NOT NULL AS exists")
            .bind::<Text, _>(format!("public.{name}"))
            .get_result(conn);
    result.map(|row| row.exists).unwrap_or(false)
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod fixture_tests;

//! Deterministic, token-free sample fixture for the o365 MVP flows.
//!
//! `POST /api/o365/fixtures/seed` (and the `/api/m365/...` alias) inserts a
//! small, branch-scoped dataset into the same stores the app reads:
//!
//! * SharePoint items in `m365_sharepoint_items`
//! * calendar events in `m365_calendar_events`
//! * Drive folder/files in `external_drive_files`
//! * token-free connection rows in `external_drive_connections` showing an
//!   errored OneDrive sync (Drive `error`, Calendar `not_synced`) and a
//!   disconnected SharePoint row (`not_connected` when an OAuth client exists,
//!   otherwise honest `not_configured`).
//!
//! Every row ID is a UUIDv5 derived from the branch and a stable label, and
//! every insert uses `ON CONFLICT DO NOTHING`, so re-running never duplicates
//! rows or overwrites a real user connection. No tokens, real PII, outbound
//! calls, payments, VM starts or model calls are involved.

use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use diesel::RunQueryDsl;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::scope;
use crate::{db, storage};

const FIXTURE_VERSION: &str = "o365-mvp-v1";

/// Dedicated sample branch, matching `botsampledata::sample::SAMPLE_BRANCH_ID`.
/// Only this branch auto-loads the fixture; real workspaces require the explicit
/// seed action.
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);

/// Namespace for deterministic fixture UUIDs.
fn fixture_namespace() -> Uuid {
    Uuid::from_u128(0x6f333635_6669_7874_7572_65735f7631_00)
}

/// Counts for one fixture run.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct FixtureCounts {
    pub sharepoint_items: i64,
    pub calendar_events: i64,
    pub drive_files: i64,
    pub connections: i64,
}

/// Response of the fixture seed endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FixtureReport {
    pub fixture: String,
    pub branch_id: Uuid,
    pub inserted: FixtureCounts,
    pub totals: FixtureCounts,
}

struct SampleSharePointItem {
    site: &'static str,
    list: &'static str,
    item: &'static str,
    title: &'static str,
    doc_count: i64,
}

const SHAREPOINT_ITEMS: [SampleSharePointItem; 3] = [
    SampleSharePointItem {
        site: "sample-engineering",
        list: "sample-docs",
        item: "sample-item-1",
        title: "Sample onboarding checklist",
        doc_count: 4,
    },
    SampleSharePointItem {
        site: "sample-marketing",
        list: "sample-assets",
        item: "sample-item-2",
        title: "Sample campaign brief",
        doc_count: 2,
    },
    SampleSharePointItem {
        site: "sample-operations",
        list: "sample-requests",
        item: "sample-item-3",
        title: "Sample vendor request",
        doc_count: 1,
    },
];

struct SampleDriveItem {
    remote_id: &'static str,
    parent_remote_id: Option<&'static str>,
    name: &'static str,
    path: &'static str,
    mime_type: Option<&'static str>,
    size_bytes: i64,
    is_folder: bool,
}

const DRIVE_ITEMS: [SampleDriveItem; 3] = [
    SampleDriveItem {
        remote_id: "sample-folder-quality",
        parent_remote_id: None,
        name: "Sample quality",
        path: "Sample quality",
        mime_type: None,
        size_bytes: 0,
        is_folder: true,
    },
    SampleDriveItem {
        remote_id: "sample-file-checklist",
        parent_remote_id: Some("sample-folder-quality"),
        name: "sample-checklist.txt",
        path: "Sample quality/sample-checklist.txt",
        mime_type: Some("text/plain"),
        size_bytes: 2048,
        is_folder: false,
    },
    SampleDriveItem {
        remote_id: "sample-file-notes",
        parent_remote_id: None,
        name: "sample-notes.md",
        path: "sample-notes.md",
        mime_type: Some("text/markdown"),
        size_bytes: 1024,
        is_folder: false,
    },
];

/// Stable UUID for a fixture row in one branch.
pub fn fixture_id(branch: Uuid, label: &str) -> Uuid {
    Uuid::new_v5(&fixture_namespace(), format!("{branch}:{label}").as_bytes())
}

fn internal_error(error: impl std::fmt::Display, context: &str) -> (StatusCode, String) {
    botsecurity_core::error_sanitizer::log_and_sanitize_tuple(
        &error,
        context,
        StatusCode::INTERNAL_SERVER_ERROR,
    )
}

/// Seed the deterministic fixture into the caller's workspace branch.
pub async fn seed_fixtures(
    headers: HeaderMap,
) -> Result<Json<FixtureReport>, (StatusCode, String)> {
    storage::ensure_schema_sync()?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| internal_error(e, "botm365::fixtures::pool"))?;
    botdrive::external::db::ensure_schema(&mut conn)
        .map_err(|e| internal_error(e, "botm365::fixtures::external_schema"))?;
    let branch = scope::branch(&headers, &mut conn);
    let organization_id = scope::organization(&headers, &mut conn, branch);
    let bot_id = scope::bot(&mut conn, branch);
    let inserted = seed_rows(&mut conn, branch, organization_id, bot_id)?;
    let totals = fixture_totals(&mut conn, branch)?;
    Ok(Json(FixtureReport {
        fixture: FIXTURE_VERSION.to_string(),
        branch_id: branch,
        inserted,
        totals,
    }))
}

/// Auto-seed only the dedicated sample branch on first API access.
pub fn ensure_sample_fixture(
    headers: &HeaderMap,
    conn: &mut diesel::PgConnection,
    branch: Uuid,
) -> Result<(), (StatusCode, String)> {
    if branch != SAMPLE_BRANCH_ID {
        return Ok(());
    }
    storage::ensure_schema_sync()?;
    botdrive::external::db::ensure_schema(conn)
        .map_err(|e| internal_error(e, "botm365::fixtures::external_schema"))?;
    let organization_id = scope::organization(headers, conn, branch);
    let bot_id = scope::bot(conn, branch);
    seed_rows(conn, branch, organization_id, bot_id)?;
    Ok(())
}

fn seed_rows(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    organization_id: Uuid,
    bot_id: Uuid,
) -> Result<FixtureCounts, (StatusCode, String)> {
    let mut inserted = FixtureCounts::default();

    for item in &SHAREPOINT_ITEMS {
        let id = fixture_id(
            branch,
            &format!("sp:{}:{}:{}", item.site, item.list, item.item),
        );
        let fields = serde_json::json!({ "doc_count": item.doc_count });
        let affected = diesel::sql_query(
            "INSERT INTO m365_sharepoint_items
                (id, bot_id, organization_id, branch_id, site_id, list_id, item_id,
                 title, fields, author, modified_at, synced_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'Sample User',
                     TIMESTAMPTZ '2026-12-01T09:00:00Z', TIMESTAMPTZ '2026-12-01T09:00:00Z')
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .bind::<diesel::sql_types::Uuid, _>(organization_id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Text, _>(item.site)
        .bind::<diesel::sql_types::Text, _>(item.list)
        .bind::<diesel::sql_types::Text, _>(item.item)
        .bind::<diesel::sql_types::Text, _>(item.title)
        .bind::<diesel::sql_types::Jsonb, _>(fields)
        .execute(conn)
        .map_err(db::map_diesel_err)?;
        inserted.sharepoint_items += affected as i64;
    }

    for (label, subject, location, attendees, start, end) in [
        (
            "calendar:planning",
            "Sample planning meeting",
            Some("Sample room"),
            serde_json::json!(["sample.user@example.invalid"]),
            "2027-03-10T09:00:00Z",
            "2027-03-10T10:00:00Z",
        ),
        (
            "calendar:follow-up",
            "Sample follow-up review",
            None,
            serde_json::json!([]),
            "2027-03-11T14:00:00Z",
            "2027-03-11T14:30:00Z",
        ),
    ] {
        let id = fixture_id(branch, label);
        let affected = diesel::sql_query(format!(
            "INSERT INTO m365_calendar_events
                (id, bot_id, branch_id, subject, start_time, end_time, location, attendees, status)
             VALUES ($1, $2, $3, $4, TIMESTAMPTZ '{start}', TIMESTAMPTZ '{end}', $5, $6, 'confirmed')
             ON CONFLICT (id) DO NOTHING"
        ))
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(bot_id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Text, _>(subject)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(location)
        .bind::<diesel::sql_types::Jsonb, _>(attendees)
        .execute(conn)
        .map_err(db::map_diesel_err)?;
        inserted.calendar_events += affected as i64;
    }

    for item in &DRIVE_ITEMS {
        let id = fixture_id(branch, &format!("drive:{}", item.remote_id));
        let affected = diesel::sql_query(
            "INSERT INTO external_drive_files
                (id, branch_id, provider, remote_id, parent_remote_id, name, path,
                 mime_type, size_bytes, is_folder, revision, modified_at, synced_at)
             VALUES ($1, $2, 'onedrive', $3, $4, $5, $6, $7, $8, $9, 'fixture-v1',
                     TIMESTAMPTZ '2026-12-01T10:00:00Z', TIMESTAMPTZ '2026-12-01T10:00:00Z')
             ON CONFLICT (branch_id, provider, remote_id) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Text, _>(item.remote_id)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(item.parent_remote_id)
        .bind::<diesel::sql_types::Text, _>(item.name)
        .bind::<diesel::sql_types::Text, _>(item.path)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(item.mime_type)
        .bind::<diesel::sql_types::BigInt, _>(item.size_bytes)
        .bind::<diesel::sql_types::Bool, _>(item.is_folder)
        .execute(conn)
        .map_err(db::map_diesel_err)?;
        inserted.drive_files += affected as i64;
    }

    // OneDrive: a connected row carrying a stored sync error so the app can
    // show the honest `error` state (Drive) and `not_synced` (Calendar) without
    // any token material. SharePoint: a disconnected row that maps to
    // `not_connected` when an OAuth client is configured and `not_configured`
    // otherwise. Existing real connections are never overwritten.
    for (provider, status, account, last_sync, last_error, scopes) in [
        (
            "onedrive",
            "connected",
            Some("sample@example.invalid"),
            Some("2026-12-01T10:00:00Z"),
            Some("Sample fixture: provider token is not available offline"),
            "offline_access Files.Read.All User.Read",
        ),
        ("sharepoint", "disconnected", None, None, None, "Sites.Read.All"),
    ] {
        let last_sync = last_sync.and_then(|value| {
            chrono::DateTime::parse_from_rfc3339(value)
                .ok()
                .map(|parsed| parsed.with_timezone(&chrono::Utc))
        });
        let affected = diesel::sql_query(
            "INSERT INTO external_drive_connections
                (branch_id, provider, access_token_enc, refresh_token_enc, expires_at,
                 status, sync_minutes, account, last_sync, last_error, attempt_count,
                 next_retry_at, scopes, visibility, consented_at, created_at, updated_at)
             VALUES ($1, $2, '', NULL, NULL, $3, 30, $4, $5,
                     $6, 0, NULL, $7, 'private', NULL,
                     NOW(), NOW())
             ON CONFLICT (branch_id, provider) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Text, _>(provider)
        .bind::<diesel::sql_types::Text, _>(status)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(account)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(last_sync)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(last_error)
        .bind::<diesel::sql_types::Text, _>(scopes)
        .execute(conn)
        .map_err(db::map_diesel_err)?;
        inserted.connections += affected as i64;
    }

    Ok(inserted)
}

fn fixture_totals(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
) -> Result<FixtureCounts, (StatusCode, String)> {
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        sharepoint_items: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        calendar_events: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        drive_files: i64,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        connections: i64,
    }
    let row: Row = diesel::sql_query(
        "SELECT
            (SELECT count(*) FROM m365_sharepoint_items WHERE branch_id = $1) AS sharepoint_items,
            (SELECT count(*) FROM m365_calendar_events WHERE branch_id = $1) AS calendar_events,
            (SELECT count(*) FROM external_drive_files
              WHERE branch_id = $1 AND provider = 'onedrive') AS drive_files,
            (SELECT count(*) FROM external_drive_connections
              WHERE branch_id = $1 AND provider IN ('onedrive', 'sharepoint')) AS connections",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(conn)
    .map_err(|e| internal_error(e, "botm365::fixtures::totals"))?;
    Ok(FixtureCounts {
        sharepoint_items: row.sharepoint_items,
        calendar_events: row.calendar_events,
        drive_files: row.drive_files,
        connections: row.connections,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_ids_are_deterministic_per_branch_and_label() {
        let branch = Uuid::from_u128(42);
        let other = Uuid::from_u128(43);
        assert_eq!(
            fixture_id(branch, "calendar:planning"),
            fixture_id(branch, "calendar:planning")
        );
        assert_ne!(
            fixture_id(branch, "calendar:planning"),
            fixture_id(other, "calendar:planning")
        );
        assert_ne!(
            fixture_id(branch, "calendar:planning"),
            fixture_id(branch, "calendar:follow-up")
        );
    }

    #[test]
    fn fixture_rows_are_unique_and_token_free() {
        let branch = Uuid::from_u128(7);
        let ids: Vec<Uuid> = SHAREPOINT_ITEMS
            .iter()
            .map(|item| fixture_id(branch, &format!("sp:{}:{}:{}", item.site, item.list, item.item)))
            .chain(
                DRIVE_ITEMS
                    .iter()
                    .map(|item| fixture_id(branch, &format!("drive:{}", item.remote_id))),
            )
            .chain(
                ["calendar:planning", "calendar:follow-up"]
                    .iter()
                    .map(|label| fixture_id(branch, label)),
            )
            .collect();
        let unique: std::collections::BTreeSet<_> = ids.iter().collect();
        assert_eq!(ids.len(), unique.len());
        // No fixture text carries a token or a real-looking account address.
        for item in &SHAREPOINT_ITEMS {
            assert!(!item.title.to_ascii_lowercase().contains("token"));
            assert!(!item.title.contains("@"));
        }
        assert!(SHAREPOINT_ITEMS.len() >= 2);
        assert!(DRIVE_ITEMS.iter().any(|item| !item.is_folder));
        assert!(DRIVE_ITEMS.iter().any(|item| item.is_folder));
    }
}

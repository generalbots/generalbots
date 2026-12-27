//! #4545 — Archive bucket/key resolution helpers.
//!
//! The archive bucket is a sibling of the branch workspace:
//! * org bot: `{org}.gborg/{branch}.gbai/{bot}.gbdrive/...` ->
//!   `{branch}.gbarchive/{branch}.gbai/{bot}.gbdrive/...`
//! * standalone bot: `{bot}.gbai/{bot}.gbdrive/...` ->
//!   `{bot}.gbarchive/{bot}.gbdrive/...`
//!
//! Every key keeps the exact relative path it had in `.gbdrive`; only the
//! bucket changes, so `Clients/Acme/Proposals/2026/p.pdf` mirrors unchanged.

use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, PooledConnection};
use diesel::sql_types::{Nullable, Text};

use botbasic_core::utils::{normalize_drive_relative_path, BotDriveLocation};

use super::types::ArchiveError;

const BOT_SCOPE_SELECT: &str = "SELECT b.name, br.slug AS branch_slug, o.slug AS org_slug \
     FROM bots b \
     LEFT JOIN branches br ON br.id = b.branch_id \
     LEFT JOIN organizations o ON o.org_id = b.org_id";

#[derive(diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct BotScopeRow {
    #[diesel(sql_type = Text)]
    name: String,
    #[diesel(sql_type = Nullable<Text>)]
    branch_slug: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    org_slug: Option<String>,
}

/// Loads the bot's org/branch layout from the authoritative `bots` row.
/// Returns `None` on a missing row or DB error so callers keep the already
/// validated bucket fallback instead of guessing a different tenant.
pub fn load_bot_location(
    conn: &mut PooledConnection<ConnectionManager<PgConnection>>,
    bot: &str,
) -> Option<BotDriveLocation> {
    let row = diesel::sql_query(format!("{BOT_SCOPE_SELECT} WHERE b.name = $1 LIMIT 1"))
        .bind::<Text, _>(bot)
        .get_result::<BotScopeRow>(conn);
    match row {
        Ok(row) => Some(botbasic_core::utils::resolve_bot_drive_location(
            &row.name,
            row.branch_slug.as_deref(),
            row.org_slug.as_deref(),
        )),
        Err(error) => {
            log::warn!("drive gbarchive: bot location lookup failed for '{bot}': {error}");
            None
        }
    }
}

/// Normalizes a caller-supplied relative path and refuses traversal,
/// backslashes, control characters and empty paths.
pub fn normalize_archive_path(raw: &str) -> Result<String, ArchiveError> {
    let trimmed = raw.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Err(ArchiveError::BadRequest("path is empty".to_string()));
    }
    normalize_drive_relative_path(trimmed)
        .map_err(|error| ArchiveError::BadRequest(format!("Invalid path: {error}")))
}

/// Extracts `{bot}` from a workspace key such as
/// `{branch}.gbai/{bot}.gbdrive/Clients/a.pdf`.
pub fn infer_bot_name_from_key(key: &str) -> Option<String> {
    let mut segments = key.trim_start_matches('/').split('/');
    let workspace = segments.next()?;
    if !workspace.ends_with(".gbai") {
        return None;
    }
    let bot_dir = segments.next()?;
    bot_dir
        .strip_suffix(".gbdrive")
        .filter(|name| !name.is_empty())
        .map(str::to_string)
}

/// Sibling archive bucket fallback when no bot row is available.
/// The org bucket knows only the org slug, so the branch is read from the key;
/// when even that is absent the bucket base is used as the safest fallback.
pub fn fallback_archive_bucket(active_bucket: &str, key_hint: &str) -> String {
    let bucket = active_bucket.trim();
    if let Some(segment) = key_hint.trim_start_matches('/').split('/').next() {
        if let Some(workspace) = segment
            .strip_suffix(".gbai")
            .filter(|value| !value.is_empty())
        {
            return format!("{workspace}.gbarchive");
        }
    }
    if let Some(base) = bucket
        .strip_suffix(".gborg")
        .or_else(|| bucket.strip_suffix(".gbai"))
        .or_else(|| bucket.strip_suffix(".gbdrive"))
    {
        if !base.is_empty() {
            return format!("{base}.gbarchive");
        }
    }
    format!("{bucket}.gbarchive")
}

/// Resolved active/archive addressing for one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveTargets {
    pub active_bucket: String,
    pub active_prefix: String,
    pub archive_bucket: String,
    pub archive_prefix: String,
    pub workspace: String,
    pub is_org: bool,
}

pub fn build_targets(
    active_bucket: &str,
    active_prefix: &str,
    key_hint: &str,
    location: Option<&BotDriveLocation>,
) -> ArchiveTargets {
    let archive_bucket = match location {
        Some(loc) => loc.archive_bucket(),
        None => fallback_archive_bucket(active_bucket, key_hint),
    };
    let resolved_active_prefix = if active_prefix.is_empty() {
        location
            .map(|loc| loc.key_prefix.clone())
            .unwrap_or_default()
    } else {
        active_prefix.to_string()
    };
    let workspace = location
        .and_then(|loc| {
            loc.bot_prefix
                .trim_end_matches('/')
                .strip_suffix(".gbai")
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
        .or_else(|| {
            resolved_active_prefix
                .split('/')
                .next()
                .and_then(|segment| segment.strip_suffix(".gbai"))
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
        .or_else(|| {
            key_hint
                .trim_start_matches('/')
                .split('/')
                .next()
                .and_then(|segment| segment.strip_suffix(".gbai"))
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| {
            active_bucket
                .trim()
                .trim_end_matches(".gborg")
                .trim_end_matches(".gbai")
                .trim_end_matches(".gbarchive")
                .to_string()
        });
    let is_org = active_bucket.trim().ends_with(".gborg")
        || location
            .map(|loc| loc.bucket.trim().ends_with(".gborg"))
            .unwrap_or(false);
    ArchiveTargets {
        active_bucket: active_bucket.to_string(),
        active_prefix: resolved_active_prefix.clone(),
        archive_bucket,
        // Archive keys mirror the active key exactly, so the key prefix is
        // the same string in both buckets.
        archive_prefix: resolved_active_prefix,
        workspace,
        is_org,
    }
}

/// Strips the active scope/key prefix from a normalized path and builds the
/// mirrored active key. Paths supplied either relative to `.gbdrive` or as a
/// full bucket key resolve to the same pair `(key, relative_path)`.
pub fn resolve_active_key(
    raw_path: &str,
    active_prefix: &str,
) -> Result<(String, String), ArchiveError> {
    let normalized = normalize_archive_path(raw_path)?;
    let prefix = active_prefix.trim_start_matches('/');
    let relative = if prefix.is_empty() {
        normalized.clone()
    } else if let Some(rest) = normalized.strip_prefix(prefix) {
        rest.to_string()
    } else {
        normalized.clone()
    };
    if relative.is_empty() || relative.ends_with('/') {
        return Err(ArchiveError::BadRequest(
            "path must name a file, not a folder".to_string(),
        ));
    }
    let key = if prefix.is_empty() {
        relative.clone()
    } else {
        format!("{prefix}{relative}")
    };
    Ok((key, relative))
}

/// Rejects internal Drive namespaces that are never user-archivable files.
pub fn ensure_archivable_key(key: &str) -> Result<(), ArchiveError> {
    if key.is_empty() || key.ends_with('/') {
        return Err(ArchiveError::BadRequest(
            "path must name a file, not a folder".to_string(),
        ));
    }
    let first = key.trim_start_matches('/').split('/').next().unwrap_or("");
    if matches!(first, ".trash" | ".versions" | ".gbarchive" | ".sample") {
        return Err(ArchiveError::BadRequest(
            "This Drive namespace cannot be archived".to_string(),
        ));
    }
    if key
        .split('/')
        .any(|segment| segment == ".." || segment == "." || segment.is_empty())
    {
        return Err(ArchiveError::BadRequest("Invalid path".to_string()));
    }
    Ok(())
}

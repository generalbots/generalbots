//! Drive-backed workbook catalogue: listing (#789, #3052).
//!
//! Listing used to be an unbounded walk over the user's Drive prefix: it fetched
//! one sidecar per workbook sequentially (and a full workbook for every legacy
//! document that had no sidecar), so `/api/sheet/list` grew past any request
//! budget as the library filled up (#3052).
//!
//! The catalogue below keeps every Drive round-trip concurrent and bounded.
//! Deletion lives in [`super::drive_delete`] and is authoritative there: it
//! enumerates the workbook's objects, deletes them in parallel batches and
//! refuses to report success while the verification listing still shows any.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;

use super::*;

/// Message returned when a delete targets a workbook that is not in the
/// caller's namespace. The HTTP layer maps it to `404`.
pub const SHEET_NOT_FOUND: &str = "Sheet not found";

/// True when a Drive read error means the object is absent rather than that the
/// storage could not be read (#3731).
///
/// The distinction is load-bearing on every write path: an absent workbook may
/// become a fresh draft, while a failed read must abort the write. Treating the
/// two the same let a transient storage failure replace an existing workbook
/// with a blank one. Only the absence markers a Drive backend actually emits
/// are matched, so a timeout, a 5xx or a permission error stays a failure.
pub fn drive_error_is_not_found(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("404")
        || lower.contains("nosuchkey")
        || lower.contains("no such key")
        || lower.contains("no such object")
}

/// Sidecar reads issued per batch (and therefore in flight at once).
const META_BATCH: usize = 16;
/// Legacy documents need a full object read; keep that batch small.
const LEGACY_BATCH: usize = 4;
/// Budget for one sidecar/metadata read (also used to probe presence before a
/// delete answers "not found").
pub(super) const META_READ_TIMEOUT: Duration = Duration::from_secs(8);
/// Budget for the whole catalogue operation, so a slow Drive can never hold a
/// request open indefinitely.
const CATALOG_DEADLINE: Duration = Duration::from_secs(20);

/// Everything that may hold one workbook in a user's `sheets/` prefix.
pub(super) fn canonical_keys(prefix: &str, sheet_id: &str) -> Vec<String> {
    vec![
        format!("{prefix}{sheet_id}.json"),
        format!("{prefix}{sheet_id}.meta.json"),
        format!("{prefix}{sheet_id}.xlsx"),
        // #3208 — the durable oplog mirror belongs to the workbook.
        format!("{prefix}{sheet_id}.ops.json"),
        // #4693 — the committed save-back revision ledger belongs to the workbook.
        format!("{prefix}{sheet_id}.save-back"),
    ]
}

/// True when `key` belongs to `sheet_id` in this namespace. Workbook ids are
/// UUIDs, so `{id}.` never collides with another workbook's key.
pub(super) fn belongs_to(key: &str, prefix: &str, sheet_id: &str) -> bool {
    let Some(name) = key.strip_prefix(prefix) else {
        return false;
    };
    if name == sheet_id {
        return true;
    }
    match name.strip_prefix(sheet_id) {
        Some(rest) => rest.starts_with('.'),
        None => false,
    }
}

/// Splits the prefix listing into `(id, has_sidecar)` pairs; the sidecar is the
/// cheap source for a workbook, the plain `.json` key never is.
fn workbook_ids(keys: &[String], prefix: &str) -> Vec<(String, bool)> {
    let mut sidecars: HashSet<String> = HashSet::new();
    let mut plain: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for key in keys {
        let Some(name) = key.strip_prefix(prefix) else {
            continue;
        };
        if let Some(id) = name.strip_suffix(".meta.json") {
            if !id.is_empty() && id != "current" {
                sidecars.insert(id.to_string());
            }
        } else if name.ends_with(".ops.json") {
            // #3208 — the durable oplog mirror sits next to the workbook and is
            // not a document of its own.
            continue;
        } else if let Some(id) = name.strip_suffix(".json") {
            if !id.is_empty() && id != "current" && seen.insert(id.to_string()) {
                plain.push(id.to_string());
            }
        }
    }
    let mut ids: Vec<(String, bool)> = plain
        .into_iter()
        .map(|id| {
            let has_sidecar = sidecars.remove(&id);
            (id, has_sidecar)
        })
        .collect();
    // A sidecar whose workbook key is missing still names a document.
    ids.extend(sidecars.into_iter().map(|id| (id, true)));
    ids
}

/// Minimal view of a workbook written before the listing sidecar existed. Cell
/// data is skipped without allocation, so a legacy library stays cheap.
///
/// `created_at`/`updated_at` are required on purpose: a stray JSON object in the
/// prefix (a note, an export) must not become a workbook row, and every real
/// workbook carries both fields (`Spreadsheet` cannot be parsed without them).
#[derive(serde::Deserialize)]
pub(super) struct WorkbookProbe {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    owner_id: String,
    created_at: chrono::DateTime<Utc>,
    updated_at: chrono::DateTime<Utc>,
    #[serde(default)]
    worksheets: Vec<serde::de::IgnoredAny>,
    #[serde(default)]
    acl: HashMap<String, String>,
}

pub(super) fn probe_metadata(probe: WorkbookProbe, fallback_id: &str) -> SpreadsheetMetadata {
    let id = if probe.id.trim().is_empty() {
        fallback_id.to_string()
    } else {
        probe.id
    };
    SpreadsheetMetadata {
        name: if probe.name.trim().is_empty() {
            id.clone()
        } else {
            probe.name
        },
        id,
        owner_id: probe.owner_id,
        created_at: probe.created_at,
        updated_at: probe.updated_at,
        worksheet_count: probe.worksheets.len(),
        acl: probe.acl,
    }
}

async fn read_sidecar(
    drive: Arc<dyn DriveOps>,
    key: String,
    user_id: String,
) -> Option<SpreadsheetMetadata> {
    let bytes = match tokio::time::timeout(META_READ_TIMEOUT, drive.get_object("gbo", &key)).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(e)) => {
            log::debug!("sheet list: sidecar {key} unreadable: {e}");
            return None;
        }
        Err(_) => {
            log::warn!("sheet list: sidecar {key} read timed out");
            return None;
        }
    };
    let meta: SpreadsheetMetadata = match serde_json::from_slice(&bytes) {
        Ok(meta) => meta,
        Err(e) => {
            log::debug!("sheet list: sidecar {key} unparsable: {e}");
            return None;
        }
    };
    if !can_read_sheet(&user_id, &metadata_shell(&meta)) {
        return None;
    }
    Some(meta)
}

async fn read_legacy_metadata(
    drive: Arc<dyn DriveOps>,
    key: String,
    sheet_id: String,
    user_id: String,
) -> Option<SpreadsheetMetadata> {
    let bytes = match tokio::time::timeout(META_READ_TIMEOUT, drive.get_object("gbo", &key)).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(e)) => {
            log::debug!("sheet list: legacy read of {key} failed: {e}");
            return None;
        }
        Err(_) => {
            log::warn!("sheet list: legacy read of {key} timed out");
            return None;
        }
    };
    let probe: WorkbookProbe = match serde_json::from_slice(&bytes) {
        Ok(probe) => probe,
        Err(e) => {
            log::debug!("sheet list: {key} is not a workbook: {e}");
            return None;
        }
    };
    let meta = probe_metadata(probe, &sheet_id);
    if !can_read_sheet(&user_id, &metadata_shell(&meta)) {
        return None;
    }
    Some(meta)
}

/// Builds a bare spreadsheet-shaped record from sidecar metadata purely for
/// the access-control check; it never carries cell data.
fn metadata_shell(meta: &SpreadsheetMetadata) -> Spreadsheet {
    Spreadsheet {
        id: meta.id.clone(),
        name: meta.name.clone(),
        owner_id: meta.owner_id.clone(),
        worksheets: Vec::new(),
        created_at: meta.created_at,
        updated_at: meta.updated_at,
        named_ranges: None,
        external_links: None,
        source_bucket: None,
        source_path: None,
        source_bytes: None,
        acl: meta.acl.clone(),
    }
}

/// Lists every workbook the caller can open: their own namespace first, then
/// the workbooks explicitly shared with them (#4130). The one-argument form is
/// kept for background callers that have no display identity; the HTTP list
/// passes the name so an address-keyed grant is found.
pub async fn list_sheets_from_drive(
    state: &SheetState,
    user_id: &str,
) -> Result<Vec<SpreadsheetMetadata>, String> {
    list_sheets_for(state, user_id, "").await
}

/// Lists own and shared workbooks, resolving the caller by id and display name.
pub async fn list_sheets_for(
    state: &SheetState,
    user_id: &str,
    user_name: &str,
) -> Result<Vec<SpreadsheetMetadata>, String> {
    let mut sheets = list_own_sheets_from_drive(state, user_id).await?;
    super::append_shared_sheets(state, user_id, user_name, &mut sheets).await;
    Ok(sheets)
}

/// Only the caller's own `users/{id}/sheets/` namespace.
///
/// `resolve_sheet_id("current")` uses this list: a placeholder must never
/// resolve to a workbook someone else owns, or sharing would target a file the
/// caller cannot administer.
pub async fn list_own_sheets_from_drive(
    state: &SheetState,
    user_id: &str,
) -> Result<Vec<SpreadsheetMetadata>, String> {
    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| "Drive not available".to_string())?;

    let prefix = format!("{}/", get_user_sheets_path(user_id));
    let keys =
        match tokio::time::timeout(CATALOG_DEADLINE, drive.list_objects("gbo", &prefix)).await {
            Ok(Ok(keys)) => keys,
            Ok(Err(e)) => return Err(e),
            Err(_) => return Err(format!("listing {prefix} timed out")),
        };

    let ids = workbook_ids(&keys, &prefix);
    let deadline = tokio::time::Instant::now() + CATALOG_DEADLINE;
    let mut sheets = Vec::with_capacity(ids.len());
    let mut dropped = 0usize;

    // Sidecars first: one small object per workbook, read in parallel batches.
    let mut sidecar_ids: Vec<String> = Vec::new();
    let mut legacy_ids: Vec<String> = Vec::new();
    for (id, has_sidecar) in ids {
        if has_sidecar {
            sidecar_ids.push(id);
        } else {
            legacy_ids.push(id);
        }
    }

    let mut done = 0usize;
    for batch in sidecar_ids.chunks(META_BATCH) {
        if tokio::time::Instant::now() >= deadline {
            dropped += sidecar_ids.len().saturating_sub(done);
            break;
        }
        let mut tasks = tokio::task::JoinSet::new();
        for id in batch {
            tasks.spawn(read_sidecar(
                Arc::clone(drive),
                format!("{prefix}{id}.meta.json"),
                user_id.to_string(),
            ));
        }
        while let Some(joined) = tasks.join_next().await {
            match joined {
                Ok(Some(meta)) => sheets.push(meta),
                Ok(None) => {}
                Err(e) => log::warn!("sheet list: sidecar task failed: {e}"),
            }
        }
        done += batch.len();
    }

    // Documents written before the sidecar existed: read them concurrently and
    // skip the cell data, so this stays bounded too.
    let mut done = 0usize;
    for batch in legacy_ids.chunks(LEGACY_BATCH) {
        if tokio::time::Instant::now() >= deadline {
            dropped += legacy_ids.len().saturating_sub(done);
            break;
        }
        let mut tasks = tokio::task::JoinSet::new();
        for id in batch {
            tasks.spawn(read_legacy_metadata(
                Arc::clone(drive),
                format!("{prefix}{id}.json"),
                id.clone(),
                user_id.to_string(),
            ));
        }
        while let Some(joined) = tasks.join_next().await {
            match joined {
                Ok(Some(meta)) => sheets.push(meta),
                Ok(None) => {}
                Err(e) => log::warn!("sheet list: legacy task failed: {e}"),
            }
        }
        done += batch.len();
    }

    if dropped > 0 {
        log::warn!(
            "sheet list for {user_id}: {dropped} workbooks skipped after {}s budget",
            CATALOG_DEADLINE.as_secs()
        );
    }

    sheets.sort_by_key(|s| std::cmp::Reverse(s.updated_at));
    Ok(sheets)
}

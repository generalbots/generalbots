//! Drive-backed workbook catalogue: listing and deletion (#789, #3052).
//!
//! Both operations used to be unbounded walks over the user's Drive prefix:
//! listing fetched one sidecar per workbook sequentially (and a full workbook
//! for every legacy document that had no sidecar), so `/api/sheet/list` grew
//! past any request budget as the library filled up (#3052). Deleting removed
//! three fixed keys and reported success without checking they were gone.
//!
//! The catalogue below keeps every Drive round-trip concurrent and bounded, and
//! makes a delete authoritative: it enumerates the objects that belong to the
//! workbook, deletes them, re-reads the prefix and refuses to report success
//! while any object is still there.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;

use super::*;
use crate::types::forget_workbook_settings;

/// Message returned when a delete targets a workbook that is not in the
/// caller's namespace. The HTTP layer maps it to `404`.
pub const SHEET_NOT_FOUND: &str = "Sheet not found";

/// Sidecar reads issued per batch (and therefore in flight at once).
const META_BATCH: usize = 16;
/// Legacy documents need a full object read; keep that batch small.
const LEGACY_BATCH: usize = 4;
/// Budget for one sidecar/metadata read.
const META_READ_TIMEOUT: Duration = Duration::from_secs(8);
/// Budget for the whole catalogue operation, so a slow Drive can never hold a
/// request open indefinitely.
const CATALOG_DEADLINE: Duration = Duration::from_secs(20);

/// Everything that may hold one workbook in a user's `sheets/` prefix.
fn canonical_keys(prefix: &str, sheet_id: &str) -> Vec<String> {
    vec![
        format!("{prefix}{sheet_id}.json"),
        format!("{prefix}{sheet_id}.meta.json"),
        format!("{prefix}{sheet_id}.xlsx"),
    ]
}

/// True when `key` belongs to `sheet_id` in this namespace. Workbook ids are
/// UUIDs, so `{id}.` never collides with another workbook's key.
fn belongs_to(key: &str, prefix: &str, sheet_id: &str) -> bool {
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
struct WorkbookProbe {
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

fn probe_metadata(probe: WorkbookProbe, fallback_id: &str) -> SpreadsheetMetadata {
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

/// Lists the caller's workbooks, fastest source first and always bounded.
pub async fn list_sheets_from_drive(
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

/// Lists the objects that belong to one workbook, bounded by the catalogue
/// deadline.
async fn workbook_keys(
    drive: &Arc<dyn DriveOps>,
    prefix: &str,
    sheet_id: &str,
) -> Result<Vec<String>, String> {
    match tokio::time::timeout(CATALOG_DEADLINE, drive.list_objects("gbo", prefix)).await {
        Ok(Ok(keys)) => Ok(keys
            .into_iter()
            .filter(|key| belongs_to(key, prefix, sheet_id))
            .collect()),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("listing timed out".to_string()),
    }
}

/// Deletes one workbook, then proves it is gone.
///
/// Returns [`SHEET_NOT_FOUND`] when the caller's namespace holds no object for
/// the id, and an error when the Drive delete did not take effect — a delete
/// endpoint must never answer success for a workbook that still loads.
pub async fn delete_sheet_from_drive(
    state: &SheetState,
    user_id: &str,
    sheet_id: &str,
) -> Result<(), String> {
    let id = sheet_id.trim();
    if id.is_empty() || id == "current" {
        return Err("A resolved sheet id is required".to_string());
    }
    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| "Drive not available".to_string())?;

    let prefix = format!("{}/", get_user_sheets_path(user_id));

    // Enumerate every object of the workbook (`.json`, `.meta.json`, `.xlsx`,
    // save-back siblings). A listing failure falls back to the canonical keys
    // instead of pretending the workbook does not exist.
    let mut targets: HashSet<String> = canonical_keys(&prefix, id).into_iter().collect();
    let listing = workbook_keys(drive, &prefix, id).await;
    let listing_ok = listing.is_ok();
    let mut existed = false;
    if let Ok(keys) = listing {
        existed = !keys.is_empty();
        targets.extend(keys);
    }
    if !existed {
        if listing_ok {
            forget_workbook_settings(id);
            return Err(SHEET_NOT_FOUND.to_string());
        }
        // The listing failed, so it says nothing about presence: probe the
        // workbook itself before answering, and never answer "not found" for
        // an unreachable Drive.
        match tokio::time::timeout(
            META_READ_TIMEOUT,
            drive.get_object("gbo", &format!("{prefix}{id}.json")),
        )
        .await
        {
            Ok(Ok(_)) => {}
            Ok(Err(e)) if e.contains("404") => {
                forget_workbook_settings(id);
                return Err(SHEET_NOT_FOUND.to_string());
            }
            Ok(Err(e)) => {
                log::warn!("delete sheet {id}: existence probe failed: {e}");
                return Err("Failed to check the workbook in Drive".to_string());
            }
            Err(_) => {
                return Err("Failed to check the workbook in Drive".to_string());
            }
        }
    }
    forget_workbook_settings(id);

    // Two delete passes: a debounced session save that was already in flight
    // can land between them, and the second pass removes that resurrected copy.
    for _pass in 0..2 {
        for key in &targets {
            if let Err(e) = drive.delete_object("gbo", key).await {
                log::warn!("delete sheet {id}: deleting {key} failed: {e}");
            }
        }
    }

    // Prove it: the workbook is only gone when the prefix no longer holds it.
    let mut remaining = match workbook_keys(drive, &prefix, id).await {
        Ok(keys) => keys,
        Err(e) => {
            log::warn!("delete sheet {id}: verification listing failed: {e}");
            return Err("Failed to verify the delete in Drive".to_string());
        }
    };
    for key in &remaining {
        if let Err(e) = drive.delete_object("gbo", key).await {
            log::warn!("delete sheet {id}: retry deleting {key} failed: {e}");
        }
    }
    if remaining.is_empty() {
        return Ok(());
    }
    remaining = match workbook_keys(drive, &prefix, id).await {
        Ok(keys) => keys,
        Err(e) => {
            log::warn!("delete sheet {id}: second verification failed: {e}");
            return Err("Failed to verify the delete in Drive".to_string());
        }
    };
    if remaining.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "Sheet still present in Drive after delete: {}",
            remaining.join(", ")
        ))
    }
}

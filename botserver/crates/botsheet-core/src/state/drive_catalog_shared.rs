//! #4130 — the shared half of the workbook catalogue.
//!
//! `resource_permissions` says which workbooks another owner shared with the
//! caller, but the Sheet sidebar used to list only the caller's own namespace.
//! The recipient therefore had no UI path to the workbook they were invited to.
//!
//! This module resolves each grant to the owner's storage namespace and reads
//! the owner's listing sidecar (falling back to the workbook JSON for legacy
//! files). The grant already authorises the read; the projection only uses the
//! role vocabulary the loader understands, and a miss is simply skipped.
//!
//! Bucket is always the sheet bucket (`gbo`), where every saved workbook and
//! every working copy is written. Owner namespaces are read, never borrowed:
//! the returned metadata carries the caller's role so the existing read gate
//! agrees with the list.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use super::drive_catalog::{probe_metadata, WorkbookProbe};
use super::*;

/// Sidecar reads in flight at once.
const SHARED_BATCH: usize = 8;
/// Budget for one shared sidecar/workbook metadata read.
const SHARED_READ_TIMEOUT: Duration = Duration::from_secs(8);

/// Appends every workbook shared with the caller to `sheets`, skipping ids
/// already listed from the caller's own namespace.
pub(super) async fn append_shared_sheets(
    state: &SheetState,
    user_id: &str,
    user_name: &str,
    sheets: &mut Vec<SpreadsheetMetadata>,
) {
    // The permission lookup opens a Diesel connection; keep it off the async
    // worker so a saturated pool cannot stall the whole list request.
    let caller = user_id.to_string();
    let name = user_name.to_string();
    let targets = tokio::task::spawn_blocking(move || shared_sheet_targets(&caller, &name))
        .await
        .unwrap_or_default();
    append_shared_targets(state, user_id, &targets, sheets).await;
}

/// Same merge with the targets already resolved. Split out so the storage
/// projection can be tested without a permission database.
pub(super) async fn append_shared_targets(
    state: &SheetState,
    user_id: &str,
    targets: &[SharedSheetTarget],
    sheets: &mut Vec<SpreadsheetMetadata>,
) {
    if targets.is_empty() {
        return;
    }
    let Some(drive) = state.drive.as_ref().cloned() else {
        return;
    };
    let mut seen: HashSet<String> = sheets.iter().map(|sheet| sheet.id.clone()).collect();
    for batch in targets.chunks(SHARED_BATCH) {
        let mut tasks = tokio::task::JoinSet::new();
        for target in batch {
            if seen.contains(&target.sheet_id) {
                continue;
            }
            let drive = Arc::clone(&drive);
            let caller = user_id.to_string();
            let sheet_id = target.sheet_id.clone();
            let candidates = if target.owner_candidates.is_empty() {
                vec![target.owner_id.clone()]
            } else {
                target.owner_candidates.clone()
            };
            let role = target.role.clone();
            tasks.spawn(async move {
                for owner_id in candidates {
                    if let Some(meta) = read_shared_metadata(
                        Arc::clone(&drive),
                        &owner_id,
                        &sheet_id,
                        &caller,
                        &role,
                    )
                    .await
                    {
                        return Some(meta);
                    }
                }
                None
            });
        }
        while let Some(joined) = tasks.join_next().await {
            match joined {
                Ok(Some(meta)) => {
                    if seen.insert(meta.id.clone()) {
                        sheets.push(meta);
                    }
                }
                Ok(None) => {}
                Err(e) => log::warn!("sheet shared list: metadata task failed: {e}"),
            }
        }
    }
    sheets.sort_by_key(|sheet| std::cmp::Reverse(sheet.updated_at));
}

/// Reads the owner's sidecar for one granted workbook. A legacy workbook has
/// no sidecar, so the plain JSON is probed with the same cheap reader the
/// own-namespace catalogue uses. The caller's role is projected onto the
/// returned ACL so `can_read_sheet` accepts the row.
async fn read_shared_metadata(
    drive: Arc<dyn DriveOps>,
    owner_id: &str,
    sheet_id: &str,
    caller: &str,
    role: &str,
) -> Option<SpreadsheetMetadata> {
    let prefix = format!("{}/", get_user_sheets_path(owner_id));
    let sidecar = format!("{prefix}{sheet_id}.meta.json");
    let bytes = match tokio::time::timeout(
        SHARED_READ_TIMEOUT,
        drive.get_object("gbo", &sidecar),
    )
    .await
    {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(e)) => {
            log::debug!("sheet shared list: sidecar {sidecar} unreadable: {e}");
            return read_shared_legacy(drive, &prefix, sheet_id, caller, role).await;
        }
        Err(_) => {
            log::warn!("sheet shared list: sidecar {sidecar} read timed out");
            return None;
        }
    };
    let mut meta: SpreadsheetMetadata = match serde_json::from_slice(&bytes) {
        Ok(meta) => meta,
        Err(e) => {
            log::debug!("sheet shared list: sidecar {sidecar} unparsable: {e}");
            return read_shared_legacy(drive, &prefix, sheet_id, caller, role).await;
        }
    };
    if meta.id.trim().is_empty() {
        meta.id = sheet_id.to_string();
    }
    if meta.id != sheet_id {
        log::warn!(
            "sheet shared list: sidecar {sidecar} names '{}' instead of '{sheet_id}'",
            meta.id
        );
        return None;
    }
    meta.acl.insert(caller.to_string(), role.to_string());
    Some(meta)
}

/// Legacy fallback: a workbook written before the listing sidecar existed.
/// The probe skips cell data, so a shared library stays bounded.
async fn read_shared_legacy(
    drive: Arc<dyn DriveOps>,
    prefix: &str,
    sheet_id: &str,
    caller: &str,
    role: &str,
) -> Option<SpreadsheetMetadata> {
    let key = format!("{prefix}{sheet_id}.json");
    let bytes = match tokio::time::timeout(SHARED_READ_TIMEOUT, drive.get_object("gbo", &key)).await
    {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(e)) => {
            log::debug!("sheet shared list: legacy {key} unreadable: {e}");
            return None;
        }
        Err(_) => {
            log::warn!("sheet shared list: legacy {key} read timed out");
            return None;
        }
    };
    let probe: WorkbookProbe = serde_json::from_slice(&bytes).ok()?;
    let mut meta = probe_metadata(probe, sheet_id);
    meta.acl.insert(caller.to_string(), role.to_string());
    Some(meta)
}

//! Drive-backed workbook deletion (#3052).
//!
//! A delete used to walk the workbook's objects twice, one request at a time,
//! and then re-list the prefix twice more: on a slow Drive a handful of objects
//! cost ~55 s while the caller waited. Here every round-trip is bounded and the
//! objects are deleted in concurrent batches, so the same delete is a few
//! round-trips. The truthfulness guarantee stays: success is reported only when
//! the verification listing shows the prefix empty, otherwise the caller gets a
//! clear error, and an absent workbook is [`SHEET_NOT_FOUND`].

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use super::drive_catalog::{belongs_to, canonical_keys, META_READ_TIMEOUT};
use super::*;
use crate::types::{forget_workbook_scenarios, forget_workbook_settings};

/// Objects deleted concurrently in one batch.
const DELETE_BATCH: usize = 8;
/// Budget for one delete round-trip.
const DELETE_TIMEOUT: Duration = Duration::from_secs(6);
/// Budget for one delete-time listing (the enumeration and each verification).
/// A delete never needs the catalogue's full allowance: one request must not
/// hold the endpoint for the 20 s a whole library walk may take.
const DELETE_LIST_TIMEOUT: Duration = Duration::from_secs(8);
/// Budget for the whole delete, so an unhealthy Drive cannot keep the request
/// open: once it is spent the caller gets a clear "still present" error.
const DELETE_DEADLINE: Duration = Duration::from_secs(25);
/// Delete passes: the first, plus one retry for a copy that a debounced session
/// save landed in between. Never more — the verification listing decides.
const DELETE_PASSES: usize = 2;

/// Lists the objects that belong to one workbook within `budget`.
async fn workbook_keys(
    drive: &Arc<dyn DriveOps>,
    prefix: &str,
    sheet_id: &str,
    budget: Duration,
) -> Result<Vec<String>, String> {
    match tokio::time::timeout(budget, drive.list_objects("gbo", prefix)).await {
        Ok(Ok(keys)) => Ok(keys
            .into_iter()
            .filter(|key| belongs_to(key, prefix, sheet_id))
            .collect()),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("listing timed out".to_string()),
    }
}

/// Deletes `keys` in concurrent batches, bounded per round-trip.
///
/// Returns the keys whose single delete request failed or timed out; the caller
/// never trusts that list alone — the verification listing is what decides
/// whether the workbook is gone.
async fn delete_keys(drive: &Arc<dyn DriveOps>, keys: &[String], budget: Duration) -> Vec<String> {
    let per_call = budget.min(DELETE_TIMEOUT);
    let mut failed = Vec::new();
    for batch in keys.chunks(DELETE_BATCH) {
        let mut tasks = tokio::task::JoinSet::new();
        for key in batch {
            let drive = Arc::clone(drive);
            let key = key.clone();
            tasks.spawn(async move {
                let name = key.clone();
                match tokio::time::timeout(per_call, drive.delete_object("gbo", &key)).await {
                    Ok(Ok(())) => None,
                    Ok(Err(e)) => {
                        log::warn!("delete sheet: deleting {name} failed: {e}");
                        Some(name)
                    }
                    Err(_) => {
                        log::warn!("delete sheet: deleting {name} timed out");
                        Some(name)
                    }
                }
            });
        }
        while let Some(joined) = tasks.join_next().await {
            match joined {
                Ok(Some(key)) => failed.push(key),
                Ok(None) => {}
                Err(e) => log::warn!("delete sheet: delete task failed: {e}"),
            }
        }
    }
    failed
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
    // save-back siblings). Only a listing failure falls back to the canonical
    // keys; a successful listing is authoritative, so keys it did not return
    // must not cost a delete request.
    let listing = workbook_keys(drive, &prefix, id, DELETE_LIST_TIMEOUT).await;
    let listing_ok = listing.is_ok();
    let mut existed = false;
    let mut targets: HashSet<String> = HashSet::new();
    match listing {
        Ok(keys) => {
            existed = !keys.is_empty();
            targets.extend(keys);
        }
        Err(_) => {
            targets.extend(canonical_keys(&prefix, id));
        }
    }
    if !existed {
        if listing_ok {
            forget_workbook_settings(id);
            forget_workbook_scenarios(id);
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
                forget_workbook_scenarios(id);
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
    forget_workbook_scenarios(id);

    // Bounded passes of concurrent deletes, each followed by a verification
    // listing. Success is reported only when the prefix no longer holds the
    // workbook; the second pass exists solely for a copy that a debounced
    // session save landed between the passes.
    let deadline = tokio::time::Instant::now() + DELETE_DEADLINE;
    let mut pending: Vec<String> = targets.into_iter().collect();
    let mut last_seen: Vec<String> = pending.clone();
    for pass in 0..DELETE_PASSES {
        // Every round spends the budget that is still left, so a second pass can
        // never restart the clock a slow Drive already used.
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            log::warn!(
                "delete sheet {id}: out of budget after {}s",
                DELETE_DEADLINE.as_secs()
            );
            break;
        }
        if !pending.is_empty() {
            let failed = delete_keys(drive, &pending, remaining).await;
            if !failed.is_empty() {
                log::warn!(
                    "delete sheet {id}: {} object(s) reported a failed delete; the verification listing decides",
                    failed.len()
                );
            }
        }
        match workbook_keys(drive, &prefix, id, remaining.min(DELETE_LIST_TIMEOUT)).await {
            Ok(keys) if keys.is_empty() => return Ok(()),
            Ok(keys) => {
                pending = keys.clone();
                last_seen = keys;
            }
            Err(e) => {
                log::warn!("delete sheet {id}: verification listing failed: {e}");
                if pass + 1 == DELETE_PASSES {
                    return Err("Failed to verify the delete in Drive".to_string());
                }
                // The listing said nothing about what is left: retry once with
                // everything that may still exist.
                pending = last_seen.clone();
            }
        }
    }
    Err(format!(
        "Sheet still present in Drive after delete: {}",
        last_seen.join(", ")
    ))
}

//! In-memory planning draft and publication receipt registry. Drafts are
//! isolated from committed Project rows; only an explicit publish creates or
//! replaces project records.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use uuid::Uuid;

use super::types::*;

static DRAFTS: OnceLock<Mutex<HashMap<Uuid, PlanningDraft>>> = OnceLock::new();
static RECEIPTS: OnceLock<Mutex<HashMap<String, PublishReceipt>>> = OnceLock::new();
static PUBLISH_GUARD: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

fn lock_drafts() -> &'static Mutex<HashMap<Uuid, PlanningDraft>> {
    DRAFTS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_receipts() -> &'static Mutex<HashMap<String, PublishReceipt>> {
    RECEIPTS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub async fn publish_guard() -> tokio::sync::MutexGuard<'static, ()> {
    PUBLISH_GUARD
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await
}

pub fn insert_draft(draft: PlanningDraft) {
    let mut guard = lock_drafts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.insert(draft.id, draft);
}

pub fn get_draft(id: Uuid) -> Option<PlanningDraft> {
    let guard = lock_drafts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.get(&id).cloned()
}

pub fn update_draft<F>(id: Uuid, update: F) -> Option<PlanningDraft>
where
    F: FnOnce(&mut PlanningDraft),
{
    let mut guard = lock_drafts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let draft = guard.get_mut(&id)?;
    update(draft);
    Some(draft.clone())
}

pub fn remove_draft(id: Uuid) -> Option<PlanningDraft> {
    let mut guard = lock_drafts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.remove(&id)
}

pub fn list_drafts(organization_id: Uuid, owner_id: Uuid, is_admin: bool) -> Vec<PlanningDraftSummary> {
    let guard = lock_drafts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut rows: Vec<PlanningDraftSummary> = guard
        .values()
        .filter(|d| is_admin || (d.organization_id == organization_id && d.owner_id == owner_id))
        .map(PlanningDraft::summary)
        .collect();
    rows.sort_by(|a, b| b.id.cmp(&a.id));
    rows
}

pub fn get_receipt(key: &str) -> Option<PublishReceipt> {
    let guard = lock_receipts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.get(key).cloned()
}

pub fn save_receipt(key: String, receipt: PublishReceipt) {
    let mut guard = lock_receipts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.insert(key, receipt);
}

pub fn receipt_for_revision(draft_id: Uuid, revision: u32) -> Option<PublishReceipt> {
    let key = format!("{draft_id}:{revision}");
    get_receipt(&key)
}

pub fn update_receipt<F>(key: &str, update: F) -> Option<PublishReceipt>
where
    F: FnOnce(&mut PublishReceipt),
{
    let mut guard = lock_receipts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let receipt = guard.get_mut(key)?;
    update(receipt);
    Some(receipt.clone())
}

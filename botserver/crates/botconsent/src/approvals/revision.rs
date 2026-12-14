//! Exact document revision bound to one approval (issue #3476).
//!
//! An approval binds a decision to one `version_hash`. The review point must
//! show the bytes behind that hash beside the route, even when the live Docs
//! store denies the reviewer read access or the document was edited in another
//! session. The snapshot captured here is that immutable bound revision; the
//! live document is only used by the UI to detect a later external change.

use std::collections::HashMap;
use std::sync::RwLock;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::store::ApprovalStore;
use super::types::{ApprovalRecord, ApprovalStatus, ApprovalStep};

/// Content and metadata captured with the hash a decision is signed against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionSnapshot {
    pub doc_id: String,
    pub title: String,
    pub doc_class: String,
    /// Hash of `content`, which is normally the record's `version_hash`.
    pub content_hash: String,
    pub content: String,
    pub captured_at: DateTime<Utc>,
}

impl RevisionSnapshot {
    #[must_use]
    pub fn capture(record: &ApprovalRecord, content: &str, now: DateTime<Utc>) -> Self {
        Self {
            doc_id: record.doc_id.clone(),
            title: record.title.clone(),
            doc_class: record.doc_class.clone(),
            content_hash: record.version_hash.clone(),
            content: content.to_string(),
            captured_at: now,
        }
    }
}

/// What the review point receives: the bound revision plus the route it
/// belongs to. Keeping both in one response means a narrow panel can render
/// "this text, this step" without a second lookup that could race the route.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionView {
    pub approval_id: Uuid,
    pub doc_id: String,
    pub doc_class: String,
    pub title: String,
    pub owner: String,
    pub status: ApprovalStatus,
    /// Hash decisions bind to. It can differ from `content_hash` after an
    /// invalidation, which is exactly what the UI must warn about.
    pub version_hash: String,
    pub content_hash: String,
    pub content: String,
    pub captured_at: DateTime<Utc>,
    pub route: Vec<ApprovalStep>,
    pub current_step: usize,
    pub step_progress: usize,
    pub due_at: Option<DateTime<Utc>>,
    pub message: String,
}

impl RevisionView {
    #[must_use]
    pub fn from_record(record: &ApprovalRecord, snapshot: RevisionSnapshot) -> Self {
        Self {
            approval_id: record.id,
            doc_id: record.doc_id.clone(),
            doc_class: record.doc_class.clone(),
            title: record.title.clone(),
            owner: record.owner.clone(),
            status: record.status,
            version_hash: record.version_hash.clone(),
            content_hash: snapshot.content_hash,
            content: snapshot.content,
            captured_at: snapshot.captured_at,
            route: record.route.clone(),
            current_step: record.current_step,
            step_progress: record.step_progress,
            due_at: record.due_at,
            message: record.message.clone(),
        }
    }
}

/// Tenant-scoped snapshots, written with every create and draft content edit.
/// The map is separate from the records so lists stay light.
#[derive(Debug, Default)]
pub struct RevisionRegistry {
    snapshots: RwLock<HashMap<(String, Uuid), RevisionSnapshot>>,
}

impl RevisionRegistry {
    fn read(
        &self,
    ) -> Result<std::sync::RwLockReadGuard<'_, HashMap<(String, Uuid), RevisionSnapshot>>, String>
    {
        self.snapshots
            .read()
            .map_err(|_| "approval revision lock poisoned".to_string())
    }

    fn write(
        &self,
    ) -> Result<std::sync::RwLockWriteGuard<'_, HashMap<(String, Uuid), RevisionSnapshot>>, String>
    {
        self.snapshots
            .write()
            .map_err(|_| "approval revision lock poisoned".to_string())
    }

    pub fn capture(
        &self,
        tenant: &str,
        record: &ApprovalRecord,
        content: &str,
        now: DateTime<Utc>,
    ) -> Result<(), String> {
        let snapshot = RevisionSnapshot::capture(record, content, now);
        self.write()?
            .insert((tenant.to_string(), record.id), snapshot);
        Ok(())
    }

    pub fn get(&self, tenant: &str, id: Uuid) -> Result<Option<RevisionSnapshot>, String> {
        Ok(self.read()?.get(&(tenant.to_string(), id)).cloned())
    }
}

impl ApprovalStore {
    /// The exact revision this approval binds to. Only the owner and the
    /// people on the route (or an active delegation) may read the bytes; the
    /// response must not widen the Docs ACL to every member of the tenant.
    /// Records created before this contract existed fall back to a
    /// metadata-only snapshot so the queue still renders.
    pub fn revision(
        &self,
        tenant: &str,
        id: Uuid,
        actor: &str,
    ) -> Result<RevisionView, String> {
        let record = self
            .get(tenant, id)?
            .ok_or_else(|| "approval not found".to_string())?;
        if !can_read_revision(&record, actor) {
            return Err("not_authorized".to_string());
        }
        let snapshot = self
            .revisions
            .get(tenant, id)?
            .unwrap_or_else(|| RevisionSnapshot::capture(&record, "", record.created_at));
        Ok(RevisionView::from_record(&record, snapshot))
    }
}

/// The owner and every route participant may compare the bound revision. A
/// delegate can read the case they were handed; no other tenant member can.
fn can_read_revision(record: &ApprovalRecord, actor: &str) -> bool {
    if actor == record.owner {
        return true;
    }
    if record.route.iter().any(|step| {
        step.approvers.iter().any(|name| name == actor)
            || step.groups.iter().any(|name| name == actor)
    }) {
        return true;
    }
    let now = Utc::now();
    record.delegations.iter().any(|delegation| {
        delegation.is_active(now) && (delegation.from == actor || delegation.to == actor)
    })
}

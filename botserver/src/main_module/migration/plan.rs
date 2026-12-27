//! The dry run: what the importer *would* do, item by item.
//!
//! The dry run writes nothing. It answers the three questions an operator has
//! before committing: how many objects of each type are in the bundle, which
//! of them are already here, and which of them will be refused. The answer is
//! a plan the apply later executes — and the counts in the verification report
//! are recomputed from the same item list, so a report can never disagree with
//! what was applied.

use botcore::shared::state::AppState;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use uuid::Uuid;

use super::bundle::{BundleDefect, ImportBundle, ImportItem, ItemKind, ItemStatus, ReasonCode};
use super::identity;
use super::parse::{MAX_CONVERSATIONS, MAX_FILES, MAX_MEMORIES, MAX_SKILLS, ParsedBundle};
use super::scope::TenantScope;
use super::store;

/// One item of the plan, and later one item of the verification report: the
/// same shape, because they describe the same objects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemReport {
    pub kind: ItemKind,
    pub source_key: String,
    pub label: String,
    pub status: ItemStatus,
    pub fingerprint: String,
    pub bytes: u64,
    /// Why an item was refused, or why an item failed. `None` when there is
    /// nothing to explain.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The stable code behind [`Self::reason`], so a client branches on the
    /// code instead of matching prose.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<ReasonCode>,
    /// What the item resolved to in GB7: a session id, a memory key, a tool
    /// name or a Drive key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// Counts of one object type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KindCounts {
    pub kind: ItemKind,
    pub total: u64,
    pub new: u64,
    pub duplicate: u64,
    pub rejected: u64,
    pub imported: u64,
    pub skipped: u64,
    pub failed: u64,
    pub bytes: u64,
}

impl KindCounts {
    /// An empty bucket for one object type.
    pub(super) fn empty(kind: ItemKind) -> Self {
        Self {
            kind,
            total: 0,
            new: 0,
            duplicate: 0,
            rejected: 0,
            imported: 0,
            skipped: 0,
            failed: 0,
            bytes: 0,
        }
    }

    /// Adds one item to this bucket.
    pub(super) fn tally(&mut self, item: &ItemReport) {
        self.total += 1;
        self.bytes += item.bytes;
        match item.status {
            ItemStatus::New => self.new += 1,
            ItemStatus::Duplicate => self.duplicate += 1,
            ItemStatus::Rejected => self.rejected += 1,
            ItemStatus::Imported => self.imported += 1,
            ItemStatus::Skipped => self.skipped += 1,
            ItemStatus::Failed => self.failed += 1,
        }
    }
}

/// Counts of the whole import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Totals {
    pub total: u64,
    pub new: u64,
    pub duplicate: u64,
    pub rejected: u64,
    pub imported: u64,
    pub skipped: u64,
    pub failed: u64,
    pub bytes: u64,
}

/// The dry-run plan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DryRunPlan {
    pub phase: String,
    pub source: String,
    pub bundle_sha256: String,
    pub bundle_bytes: u64,
    pub planned_at: DateTime<Utc>,
    pub items: Vec<ItemReport>,
    pub counts: Vec<KindCounts>,
    pub totals: Totals,
}

impl DryRunPlan {
    /// The report as the browser and the API return it.
    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::Value::Null)
    }
}

/// Plans a parsed bundle against the current contents of one tenant. Nothing
/// is written.
///
/// The lookups use the very same identity functions the apply writes with, so
/// "already here" in the dry run means exactly "the apply will skip it".
pub fn plan_bundle(
    parsed: &ParsedBundle,
    scope: &TenantScope,
    state: &Arc<AppState>,
) -> Result<DryRunPlan, super::ApiError> {
    let existing = store::existing_targets(
        state,
        scope,
        &session_ids(&parsed.bundle, scope),
        &memory_keys(&parsed.bundle),
        &tool_names(&parsed.bundle),
        &file_paths(&parsed.bundle, scope),
    )?;
    let mut items: Vec<ItemReport> = Vec::new();
    for item in parsed.bundle.items() {
        let (status, target) = match item.kind {
            ItemKind::Conversation => {
                let session = super::identity::session_id(scope, &item.source_key);
                let target = session.to_string();
                let status = if existing.has_session(session) {
                    ItemStatus::Duplicate
                } else {
                    ItemStatus::New
                };
                (status, Some(target))
            }
            ItemKind::Memory => {
                let key = super::identity::memory_key(&item.source_key);
                let status = if existing.has_memory(&key) {
                    ItemStatus::Duplicate
                } else {
                    ItemStatus::New
                };
                (status, Some(key))
            }
            ItemKind::Skill => {
                match existing.has_skill(&skill_tools(&parsed.bundle, &item.source_key)) {
                    true => (ItemStatus::Duplicate, Some(item.source_key.clone())),
                    false => (ItemStatus::New, None),
                }
            }
            ItemKind::File => {
                match existing.has_file(&file_path_of(&parsed.bundle, &item, scope)) {
                    true => (ItemStatus::Duplicate, Some(item.source_key.clone())),
                    false => (ItemStatus::New, None),
                }
            }
        };
        let mut report = ItemReport {
            kind: item.kind,
            source_key: item.source_key,
            label: item.label,
            status,
            fingerprint: item.fingerprint,
            bytes: item.bytes,
            reason: None,
            reason_code: None,
            target,
        };
        if report.status == ItemStatus::Duplicate {
            report.reason = Some("already present in this workspace".to_string());
            report.reason_code = Some(ReasonCode::AlreadyPresent);
        }
        items.push(report);
    }
    for defect in &parsed.defects {
        items.push(defect_item(defect));
    }
    apply_limits(&mut items);
    let counts = counts_of(&items);
    let totals = Totals {
        total: counts.iter().map(|kind| kind.total).sum(),
        new: counts.iter().map(|kind| kind.new).sum(),
        duplicate: counts.iter().map(|kind| kind.duplicate).sum(),
        rejected: counts.iter().map(|kind| kind.rejected).sum(),
        imported: counts.iter().map(|kind| kind.imported).sum(),
        skipped: counts.iter().map(|kind| kind.skipped).sum(),
        failed: counts.iter().map(|kind| kind.failed).sum(),
        bytes: counts.iter().map(|kind| kind.bytes).sum(),
    };
    Ok(DryRunPlan {
        phase: "dry-run".to_string(),
        source: parsed.bundle.source.clone(),
        bundle_sha256: parsed.bundle_sha256.clone(),
        bundle_bytes: parsed.bundle_bytes,
        planned_at: Utc::now(),
        items,
        counts,
        totals,
    })
}

/// The identity lists the four lookups need, computed with the same functions
/// the apply writes with — so "already here" in the dry run means exactly "the
/// apply will skip it".
pub(super) fn session_ids(bundle: &ImportBundle, scope: &TenantScope) -> Vec<Uuid> {
    bundle
        .conversations
        .iter()
        .map(|conversation| identity::session_id(scope, &conversation.source_key()))
        .collect()
}

pub(super) fn memory_keys(bundle: &ImportBundle) -> Vec<String> {
    bundle
        .memories
        .iter()
        .map(|memory| identity::memory_key(&memory.source_key()))
        .collect()
}

pub(super) fn tool_names(bundle: &ImportBundle) -> Vec<String> {
    let mut names = Vec::new();
    for skill in &bundle.skills {
        for tool in &skill.tools {
            names.push(identity::tool_name(&skill.slug, &tool.name));
        }
    }
    names
}

pub(super) fn file_paths(bundle: &ImportBundle, scope: &TenantScope) -> Vec<String> {
    bundle
        .files
        .iter()
        .map(|file| {
            identity::file_index_path(
                scope,
                &file.source_key(),
                &file.fingerprint(),
                &identity::file_name(&file.path),
            )
        })
        .collect()
}

/// The Drive path of one file item.
pub(super) fn file_path_of(
    bundle: &ImportBundle,
    item: &ImportItem,
    scope: &TenantScope,
) -> String {
    let Some(file) = bundle
        .files
        .iter()
        .find(|file| file.source_key() == item.source_key)
    else {
        return String::new();
    };
    identity::file_index_path(
        scope,
        &file.source_key(),
        &file.fingerprint(),
        &identity::file_name(&file.path),
    )
}

/// The tool names one skill package registers. A package counts as already
/// here when any of its tools is, because the apply registers them together.
pub(super) fn skill_tools(bundle: &ImportBundle, source_key: &str) -> Vec<String> {
    let Some(skill) = bundle
        .skills
        .iter()
        .find(|skill| skill.source_key() == source_key)
    else {
        return Vec::new();
    };
    skill
        .tools
        .iter()
        .map(|tool| identity::tool_name(&skill.slug, &tool.name))
        .collect()
}

/// A defect the parser found is reported as a refused item, with the parser's
/// own reason — never as a silent omission.
fn defect_item(defect: &BundleDefect) -> ItemReport {
    ItemReport {
        kind: defect.kind,
        source_key: defect.source_key.clone(),
        label: defect.label.clone(),
        status: ItemStatus::Rejected,
        fingerprint: String::new(),
        bytes: 0,
        reason: Some(defect.reason.clone()),
        reason_code: Some(defect.reason_code),
        target: None,
    }
}

/// The bundle-level cap of each object type. Items beyond the cap are refused,
/// so a hostile bundle cannot turn into an unbounded import.
fn apply_limits(items: &mut [ItemReport]) {
    for (kind, limit) in [
        (ItemKind::Conversation, MAX_CONVERSATIONS),
        (ItemKind::Memory, MAX_MEMORIES),
        (ItemKind::Skill, MAX_SKILLS),
        (ItemKind::File, MAX_FILES),
    ] {
        let mut accepted = 0usize;
        for item in items.iter_mut().filter(|item| item.kind == kind) {
            if item.status != ItemStatus::New {
                continue;
            }
            accepted += 1;
            if accepted > limit {
                item.status = ItemStatus::Rejected;
                item.reason = Some(format!("bundle exceeds the {limit} {kind:?} limit"));
                item.reason_code = Some(ReasonCode::LimitReached);
            }
        }
    }
}

fn counts_of(items: &[ItemReport]) -> Vec<KindCounts> {
    let mut counts: Vec<KindCounts> = ItemKind::ALL
        .iter()
        .map(|kind| KindCounts::empty(*kind))
        .collect();
    for item in items {
        if let Some(entry) = counts.iter_mut().find(|entry| entry.kind == item.kind) {
            entry.tally(item);
        }
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: ItemKind, status: ItemStatus) -> ItemReport {
        ItemReport {
            kind,
            source_key: format!("{}-a", kind.as_str()),
            label: "a".to_string(),
            status,
            fingerprint: "f".to_string(),
            bytes: 10,
            reason: None,
            reason_code: None,
            target: None,
        }
    }

    #[test]
    fn counts_group_every_item_by_kind_and_status() {
        let items = vec![
            item(ItemKind::Conversation, ItemStatus::New),
            item(ItemKind::Conversation, ItemStatus::Duplicate),
            item(ItemKind::Memory, ItemStatus::Rejected),
            item(ItemKind::File, ItemStatus::Imported),
            item(ItemKind::Skill, ItemStatus::Skipped),
        ];
        let counts = counts_of(&items);
        let Some(conversations) = counts
            .iter()
            .find(|entry| entry.kind == ItemKind::Conversation)
        else {
            log::warn!("conversation counts missing");
            return;
        };
        assert_eq!(conversations.total, 2);
        assert_eq!(conversations.new, 1);
        assert_eq!(conversations.duplicate, 1);
        assert_eq!(conversations.bytes, 20);
        let Some(skills) = counts.iter().find(|entry| entry.kind == ItemKind::Skill) else {
            log::warn!("skill counts missing");
            return;
        };
        assert_eq!(skills.skipped, 1);
        assert_eq!(skills.total, 1);
    }

    #[test]
    fn a_limit_refuses_only_the_items_beyond_it() {
        let mut items: Vec<ItemReport> = (0..(MAX_MEMORIES + 2))
            .map(|index| ItemReport {
                kind: ItemKind::Memory,
                source_key: format!("memory-{index}"),
                label: format!("memory-{index}"),
                status: ItemStatus::New,
                fingerprint: "f".to_string(),
                bytes: 1,
                reason: None,
                reason_code: None,
                target: None,
            })
            .collect();
        items.push(item(ItemKind::Conversation, ItemStatus::New));
        apply_limits(&mut items);
        let refused = items
            .iter()
            .filter(|entry| entry.status == ItemStatus::Rejected)
            .count();
        assert_eq!(refused, 2);
        assert!(
            items
                .iter()
                .filter(
                    |entry| entry.kind == ItemKind::Memory && entry.status == ItemStatus::Rejected
                )
                .all(|entry| entry.reason.is_some())
        );
    }

    #[test]
    fn an_already_present_item_is_not_refused_by_a_limit() {
        let mut items = vec![
            item(ItemKind::Memory, ItemStatus::Duplicate),
            item(ItemKind::Memory, ItemStatus::Duplicate),
        ];
        apply_limits(&mut items);
        assert!(
            items
                .iter()
                .all(|entry| entry.status == ItemStatus::Duplicate)
        );
    }
}

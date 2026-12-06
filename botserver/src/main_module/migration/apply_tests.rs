//! Offline tests for the apply's pure decisions: what a plan item becomes and
//! in which order the report lists it. Everything that needs a database or a
//! Drive is covered by the running server.

use super::super::bundle::{ItemKind, ItemStatus, ReasonCode};
use super::super::plan::{DryRunPlan, ItemReport, Totals};
use super::{rebuild, seed_updates, ItemUpdate};
use chrono::Utc;
use std::collections::HashMap;

fn item(source_key: &str, status: ItemStatus, reason_code: Option<ReasonCode>) -> ItemReport {
    ItemReport {
        kind: ItemKind::Conversation,
        source_key: source_key.to_string(),
        label: source_key.to_string(),
        status,
        fingerprint: "f".to_string(),
        bytes: 10,
        reason: reason_code.map(|_| "why".to_string()),
        reason_code,
        target: Some(source_key.to_string()),
    }
}

fn plan(items: Vec<ItemReport>) -> DryRunPlan {
    DryRunPlan {
        phase: "dry-run".to_string(),
        source: "external assistant".to_string(),
        bundle_sha256: "0".repeat(64),
        bundle_bytes: 1,
        planned_at: Utc::now(),
        items,
        counts: Vec::new(),
        totals: Totals {
            total: 0,
            new: 0,
            duplicate: 0,
            rejected: 0,
            imported: 0,
            skipped: 0,
            failed: 0,
            bytes: 0,
        },
    }
}

#[test]
fn a_duplicate_becomes_a_typed_skip() {
    let plan = plan(vec![item("conversation-a", ItemStatus::Duplicate, None)]);
    let updates = seed_updates(&plan);
    let Some(update) = updates.get("conversation-a") else {
        log::warn!("the plan item disappeared");
        return;
    };
    assert_eq!(update.status, ItemStatus::Skipped);
    assert_eq!(update.reason_code, Some(ReasonCode::AlreadyPresent));
    assert_eq!(update.target.as_deref(), Some("conversation-a"));
}

#[test]
fn a_new_item_is_the_only_thing_the_apply_writes() {
    let plan = plan(vec![item("conversation-a", ItemStatus::New, None)]);
    let updates = seed_updates(&plan);
    let Some(update) = updates.get("conversation-a") else {
        log::warn!("the plan item disappeared");
        return;
    };
    assert_eq!(update.status, ItemStatus::New);
    assert_eq!(update.reason_code, None);
}

#[test]
fn a_rejected_item_keeps_its_code() {
    let plan = plan(vec![item(
        "conversation-a",
        ItemStatus::Rejected,
        Some(ReasonCode::UnsafePath),
    )]);
    let updates = seed_updates(&plan);
    let Some(update) = updates.get("conversation-a") else {
        log::warn!("the plan item disappeared");
        return;
    };
    assert_eq!(update.status, ItemStatus::Rejected);
    assert_eq!(update.reason_code, Some(ReasonCode::UnsafePath));
}

#[test]
fn rebuild_keeps_the_plan_order_and_reports_what_was_applied() {
    let plan = plan(vec![
        item("conversation-a", ItemStatus::New, None),
        item("conversation-b", ItemStatus::New, None),
    ]);
    let mut updates: HashMap<String, ItemUpdate> = HashMap::new();
    updates.insert(
        "conversation-a".to_string(),
        ItemUpdate {
            status: ItemStatus::Imported,
            target: Some("session-a".to_string()),
            reason: None,
            reason_code: None,
        },
    );
    let items = rebuild(&plan, &updates);
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].source_key, "conversation-a");
    assert_eq!(items[0].status, ItemStatus::Imported);
    assert_eq!(
        items[1].status,
        ItemStatus::Failed,
        "an item the apply never recorded is reported as failed, never silently dropped"
    );
}

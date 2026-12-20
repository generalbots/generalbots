//! Signed snapshot routes (#3198): create, verify, tamper, server ownership.

use std::sync::Arc;

use axum::extract::{Extension, Query, State};
use axum::Json;
use botsheet_core::state::get_user_sheets_path;
use botsheet_core::types::{
    enterprise_policy, policy_from_workbook_bytes, update_enterprise_policy, AuditEntry,
    EnterprisePolicy, PolicyQuery, PolicySnapshotRequest, PolicyUpdateRequest, SnapshotReason,
    WatermarkPolicy, WorkbookSnapshot, SNAPSHOT_VERSION,
};
use chrono::{Duration, Utc};

use super::{handle_create_snapshot, handle_verify_snapshot};
use crate::handlers::policy::policy_test_support::*;
use crate::state::{DriveOps, SheetState};

fn snapshot_request(sheet_id: &str) -> Json<PolicySnapshotRequest> {
    Json(PolicySnapshotRequest {
        sheet_id: sheet_id.to_string(),
    })
}

async fn create_snapshot(state: &Arc<SheetState>, sheet_id: &str) {
    let Json(reply) = handle_create_snapshot(
        State(state.clone()),
        Some(Extension(alice())),
        snapshot_request(sheet_id),
    )
    .await
    .expect("snapshot created");
    assert!(reply.policy.snapshot.is_some());
}

async fn verify(state: &Arc<SheetState>, sheet_id: &str) -> botsheet_core::types::SnapshotVerification {
    handle_verify_snapshot(
        State(state.clone()),
        Some(Extension(alice())),
        snapshot_request(sheet_id),
    )
    .await
    .expect("verification answered")
    .0
}

#[tokio::test]
async fn a_created_snapshot_carries_a_signature_and_verifies() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    let view = handle_create_snapshot(
        State(state.clone()),
        Some(Extension(alice())),
        snapshot_request(&sheet_id),
    )
    .await
    .expect("snapshot created")
    .0;
    let record = view.policy.snapshot.clone().expect("record stored");
    assert!(!record.signature.is_empty(), "the signature is empty");
    assert_eq!(record.version, SNAPSHOT_VERSION);
    assert_eq!(record.created_by, "Alice");
    assert_eq!(record.signature.len(), 64, "not a sha256 hex digest");

    let verified = verify(&state, &sheet_id).await;
    assert!(verified.valid, "a fresh snapshot must verify");
    assert_eq!(verified.reason, SnapshotReason::Match);
    assert_eq!(verified.current_hash.as_deref(), Some(record.hash.as_str()));
}

#[tokio::test]
async fn a_policy_change_makes_the_stored_signature_invalid() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    create_snapshot(&state, &sheet_id).await;

    put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.watermark = WatermarkPolicy {
                required: true,
                text: "CONFIDENTIAL".to_string(),
            };
        }),
    )
    .await
    .expect("policy updated");

    let verified = verify(&state, &sheet_id).await;
    assert!(
        !verified.valid,
        "a changed rule must invalidate the signature"
    );
    assert_eq!(verified.reason, SnapshotReason::Modified);
    assert!(verified.stored.is_some(), "the record must still be shown");
}

#[tokio::test]
async fn a_workbook_without_a_snapshot_answers_missing_not_valid() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    let verified = verify(&state, &sheet_id).await;
    assert!(!verified.valid);
    assert_eq!(verified.reason, SnapshotReason::Missing);
    assert!(verified.stored.is_none());
}

#[tokio::test]
async fn a_client_payload_cannot_replace_the_server_snapshot() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    create_snapshot(&state, &sheet_id).await;
    let stored = enterprise_policy(&sheet_id).snapshot.expect("record stored");

    // A client posts a forged record with its own signature.
    let forged = EnterprisePolicy {
        snapshot: Some(WorkbookSnapshot {
            version: 1,
            hash: "forged".to_string(),
            signature: "forged".to_string(),
            algorithm: "sha256".to_string(),
            created_at: Utc::now(),
            created_by: "Mallory".to_string(),
        }),
        ..EnterprisePolicy::default()
    };
    put_policy(
        &state,
        &sheet_id,
        alice(),
        PolicyUpdateRequest {
            sheet_id: sheet_id.clone(),
            policy: serde_json::to_value(forged).unwrap_or(serde_json::json!({})),
            note: None,
        },
    )
    .await
    .expect("policy updated");

    let after = enterprise_policy(&sheet_id).snapshot.expect("record stored");
    assert_eq!(after, stored, "the server record was overwritten");
}

#[tokio::test]
async fn a_policy_write_trims_expired_audit_entries_from_the_document() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive.clone());
    let sheet_id = new_workbook(&state).await;
    // Warm the session first: the first get_or_load registers the workbook
    // policy, which would otherwise replace the seeded entries below.
    let _ = crate::handlers::policy::handle_get_policy(
        State(state.clone()),
        Some(Extension(alice())),
        Query(PolicyQuery {
            sheet_id: Some(sheet_id.clone()),
        }),
    )
    .await;
    let old = Utc::now() - Duration::days(40);
    update_enterprise_policy(&sheet_id, |policy| {
        policy.audit.entries.push(AuditEntry {
            id: "a-old".to_string(),
            kind: "edit".to_string(),
            who: "Alice".to_string(),
            at: old,
            detail: "A1".to_string(),
        });
        policy.audit.entries.push(AuditEntry {
            id: "a-new".to_string(),
            kind: "edit".to_string(),
            who: "Alice".to_string(),
            at: Utc::now(),
            detail: "A2".to_string(),
        });
    });

    put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.audit.retention_days = 10;
        }),
    )
    .await
    .expect("policy updated");

    let ids: Vec<String> = enterprise_policy(&sheet_id)
        .audit
        .entries
        .iter()
        .map(|entry| entry.id.clone())
        .collect();
    assert_eq!(ids, vec!["a-new".to_string()], "expired entry not trimmed");

    // The document on Drive (not just the registry) carries the trimmed trail.
    let path = format!("{}/{}.json", get_user_sheets_path("u-alice"), sheet_id);
    let bytes = DriveOps::get_object(drive.as_ref(), "gbo", &path)
        .await
        .expect("persisted document read");
    let stored = policy_from_workbook_bytes(&bytes);
    assert!(
        !stored.audit.entries.iter().any(|entry| entry.id == "a-old"),
        "the expired entry is still persisted"
    );
    assert!(stored.audit.entries.iter().any(|entry| entry.id == "a-new"));
}

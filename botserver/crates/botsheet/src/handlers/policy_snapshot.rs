//! Signed workbook snapshot routes (#3198).
//!
//! | Route | Answers |
//! |-------|---------|
//! | `POST /api/sheet/policy/snapshot` | signs the current rules and stores the record |
//! | `POST /api/sheet/policy/snapshot/verify` | recomputes the signature and says valid/invalid |
//!
//! The record lives inside the workbook `policy` document (no new table). Its
//! signature is keyed with `GB_SHEET_SNAPSHOT_SECRET` when that server secret
//! is configured; otherwise it carries the canonical SHA-256 digest, which
//! still detects a client-side edit because only the server can recompute it.

use crate::auth::{resolve_user_id, resolve_user_name, SheetError, SheetUser};
use crate::handlers::policy::{load_session, persist_policy};
use crate::state::SheetState;
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use botsheet_core::types::{
    canonical_snapshot_rules, create_workbook_snapshot, enterprise_policy, snapshot_digest,
    update_enterprise_policy, verify_workbook_snapshot, PolicySnapshotRequest, PolicyView,
    SnapshotReason, SnapshotVerification, MIN_SNAPSHOT_SECRET_LEN,
};
use chrono::Utc;
use std::sync::Arc;

/// Environment variable holding the server secret used to key the signature.
pub const SNAPSHOT_SECRET_ENV: &str = "GB_SHEET_SNAPSHOT_SECRET";

/// The configured server secret, or `None` when signing uses the canonical
/// digest. A short value is ignored (and logged) rather than weakening the key.
#[must_use]
pub fn snapshot_secret() -> Option<String> {
    match std::env::var(SNAPSHOT_SECRET_ENV) {
        Ok(value) if value.trim().len() >= MIN_SNAPSHOT_SECRET_LEN => Some(value),
        Ok(_) => {
            log::warn!(
                "sheet snapshot: {SNAPSHOT_SECRET_ENV} is shorter than {MIN_SNAPSHOT_SECRET_LEN} characters; using the unkeyed digest"
            );
            None
        }
        Err(_) => None,
    }
}

/// `POST /api/sheet/policy/snapshot` — signs the rules as they are now.
pub async fn handle_create_snapshot(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<PolicySnapshotRequest>,
) -> Result<Json<PolicyView>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let user_name = resolve_user_name(user.as_deref())?;
    let session = load_session(&state, &user_id, &req.sheet_id).await?;
    let sheet = session.sheet.read().await;
    if let Err(error) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        log::warn!("snapshot creation refused for {user_id}: {error}");
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": error, "code": "sheet_read_only" })),
        ));
    }
    let sheet_id = sheet.id.clone();
    let can_edit = sheet.owner_id == user_id;
    drop(sheet);

    let secret = snapshot_secret();
    let now = Utc::now();
    update_enterprise_policy(&sheet_id, |policy| {
        let record = create_workbook_snapshot(policy, &user_name, now, secret.as_deref());
        log::debug!(
            "sheet snapshot created for {sheet_id}: algorithm={} created_by={user_name}",
            record.algorithm
        );
        policy.snapshot = Some(record);
    });
    persist_policy(&state, &user_id, &session).await?;

    let policy = enterprise_policy(&sheet_id).effective(Utc::now());
    Ok(Json(PolicyView::new(&sheet_id, policy, can_edit)))
}

/// `POST /api/sheet/policy/snapshot/verify` — the server's verdict.
pub async fn handle_verify_snapshot(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<PolicySnapshotRequest>,
) -> Result<Json<SnapshotVerification>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let session = load_session(&state, &user_id, &req.sheet_id).await?;
    let sheet = session.sheet.read().await;
    let sheet_id = sheet.id.clone();
    drop(sheet);

    let policy = enterprise_policy(&sheet_id);
    let current_hash = snapshot_digest(&canonical_snapshot_rules(&policy));
    let (valid, reason) = match policy.snapshot.as_ref() {
        Some(stored) => {
            if verify_workbook_snapshot(&policy, stored, snapshot_secret().as_deref()) {
                (true, SnapshotReason::Match)
            } else {
                (false, SnapshotReason::Modified)
            }
        }
        None => (false, SnapshotReason::Missing),
    };
    if !valid {
        log::info!("sheet snapshot invalid for {sheet_id}: {reason:?}");
    }
    Ok(Json(SnapshotVerification {
        sheet_id,
        valid,
        reason,
        stored: policy.snapshot.clone(),
        current_hash: Some(current_hash),
        checked_at: Utc::now(),
    }))
}

#[cfg(test)]
#[path = "policy_snapshot_tests.rs"]
mod policy_snapshot_tests;

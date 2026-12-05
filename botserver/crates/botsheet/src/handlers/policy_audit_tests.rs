//! Audit retention and capacity (#3198): what the server serves and accepts.

use std::sync::Arc;

use axum::extract::{Extension, Query, State};
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::types::{
    update_enterprise_policy, AuditEntry, ExportRequest, PolicyAuditRequest, PolicyQuery,
    MAX_AUDIT_ENTRIES,
};
use chrono::{Duration, Utc};

use super::policy_test_support::*;
use crate::handlers::export_import::handle_export_sheet;
use crate::handlers::policy::{handle_append_audit, handle_get_policy};

fn entry(id: &str, at: chrono::DateTime<Utc>) -> AuditEntry {
    AuditEntry {
        id: id.to_string(),
        kind: "edit".to_string(),
        who: "Alice".to_string(),
        at,
        detail: "A1".to_string(),
    }
}

fn seed_entries(sheet_id: &str, entries: Vec<AuditEntry>) {
    update_enterprise_policy(sheet_id, |policy| {
        policy.audit.entries = entries;
    });
}

async fn live_audit(state: &Arc<crate::state::SheetState>, sheet_id: &str) -> Vec<String> {
    let view = handle_get_policy(
        State(state.clone()),
        Some(Extension(alice())),
        Query(PolicyQuery {
            sheet_id: Some(sheet_id.to_string()),
        }),
    )
    .await
    .expect("policy read")
    .0;
    view.audit.iter().map(|row| row.id.clone()).collect()
}

#[tokio::test]
async fn an_expired_entry_is_not_served_by_the_review_surface() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.audit.retention_days = 10;
        }),
    )
    .await
    .expect("policy stored");
    seed_entries(
        &sheet_id,
        vec![
            entry("a-old", Utc::now() - Duration::days(40)),
            entry("a-edge", Utc::now() - Duration::days(9)),
        ],
    );

    assert_eq!(
        live_audit(&state, &sheet_id).await,
        vec!["a-edge".to_string()],
        "an entry outside the retention window is served"
    );
}

#[tokio::test]
async fn an_append_inside_the_window_still_works() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.audit.retention_days = 10;
        }),
    )
    .await
    .expect("policy stored");
    seed_entries(
        &sheet_id,
        vec![entry("a-old", Utc::now() - Duration::days(40))],
    );

    let view = handle_append_audit(
        State(state.clone()),
        Some(Extension(alice())),
        Json(PolicyAuditRequest {
            sheet_id: sheet_id.clone(),
            kind: "edit".to_string(),
            detail: "B2".to_string(),
            at: None,
        }),
    )
    .await
    .expect("recent entry accepted")
    .0;
    assert_eq!(view.audit.len(), 1, "the expired entry must be trimmed");
    assert_eq!(view.audit[0].detail, "B2");
}

#[tokio::test]
async fn appending_beyond_the_cap_is_refused() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    // Load the workbook once: the first get_or_load registers its policy, so
    // seeding before that would be replaced by the persisted (default) policy.
    let _ = live_audit(&state, &sheet_id).await;
    let now = Utc::now();
    seed_entries(
        &sheet_id,
        (0..MAX_AUDIT_ENTRIES)
            .map(|index| entry(&format!("a{index}"), now))
            .collect(),
    );

    let error = handle_append_audit(
        State(state),
        Some(Extension(alice())),
        Json(PolicyAuditRequest {
            sheet_id,
            kind: "edit".to_string(),
            detail: "B2".to_string(),
            at: None,
        }),
    )
    .await
    .expect_err("full trail refused");
    assert_eq!(error.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(code(&error.1), "policy_audit_full");
}

#[tokio::test]
async fn an_audited_export_is_refused_when_the_trail_is_full() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.audit.on_export = true;
        }),
    )
    .await
    .expect("policy stored");
    let now = Utc::now();
    seed_entries(
        &sheet_id,
        (0..MAX_AUDIT_ENTRIES)
            .map(|index| entry(&format!("a{index}"), now))
            .collect(),
    );

    let error = handle_export_sheet(
        State(state),
        Some(Extension(alice())),
        Json(ExportRequest {
            id: sheet_id,
            format: "csv".to_string(),
            orientation: None,
            scale: None,
        }),
    )
    .await
    .expect_err("export refused while the trail is full");
    assert_eq!(error.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(code(&error.1), "policy_audit_full");
}

#[tokio::test]
async fn a_full_trail_of_expired_entries_does_not_block_a_new_append() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.audit.retention_days = 10;
        }),
    )
    .await
    .expect("policy stored");
    let old = Utc::now() - Duration::days(40);
    seed_entries(
        &sheet_id,
        (0..MAX_AUDIT_ENTRIES)
            .map(|index| entry(&format!("a{index}"), old))
            .collect(),
    );

    // Only entries inside the window count against the cap, so an expired
    // backlog can always be replaced by a current entry.
    let view = handle_append_audit(
        State(state),
        Some(Extension(alice())),
        Json(PolicyAuditRequest {
            sheet_id,
            kind: "edit".to_string(),
            detail: "B2".to_string(),
            at: None,
        }),
    )
    .await
    .expect("expired entries are not a full trail")
    .0;
    assert_eq!(view.audit.len(), 1);
}

//! Export, audit and share rules (#3197): the classification gate, the
//! watermark stamped into the download, the audit trail and external sharing.

use std::sync::Arc;

use super::policy_test_support::*;
use axum::extract::{Extension, Query, State};
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::types::{
    ExportPolicy, ExportRequest, ExternalShare, PolicyAuditRequest, PolicyQuery, WatermarkPolicy,
};

use crate::handlers::crud::handle_share_sheet;
use crate::handlers::export_import::handle_export_sheet;
use crate::handlers::policy::{
    handle_append_audit, handle_get_policy, is_external_grant, stamp_text_export,
};
use botsheet_core::types::ShareRequest;
use chrono::Utc;

#[tokio::test]
async fn export_is_denied_by_the_classification_policy() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.classification.export_policy = ExportPolicy::Deny;
        }),
    )
    .await
    .expect("policy stored");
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
    .expect_err("export denied");
    assert_eq!(error.0, StatusCode::FORBIDDEN);
    assert_eq!(code(&error.1), "policy_export_denied");
}

#[tokio::test]
async fn approval_and_watermark_rules_answer_with_their_own_codes() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.classification.export_policy = ExportPolicy::Approve;
        }),
    )
    .await
    .expect("policy stored");
    let error = handle_export_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(ExportRequest {
            id: sheet_id.clone(),
            format: "csv".to_string(),
            orientation: None,
            scale: None,
        }),
    )
    .await
    .expect_err("approval required");
    assert_eq!(error.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(code(&error.1), "policy_export_approval_required");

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
    .expect("watermark stored");
    let (headers, body) = handle_export_sheet(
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
    .expect("export allowed");
    assert_eq!(
        headers
            .get("x-gb-sheet-watermark")
            .and_then(|value| value.to_str().ok()),
        Some("CONFIDENTIAL")
    );
    let text = String::from_utf8_lossy(&body).to_string();
    assert!(text.contains("CONFIDENTIAL"), "watermark missing: {text}");
}

#[tokio::test]
async fn audit_on_export_records_the_export_in_the_review_surface() {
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
    handle_export_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(ExportRequest {
            id: sheet_id.clone(),
            format: "csv".to_string(),
            orientation: None,
            scale: None,
        }),
    )
    .await
    .expect("audited export allowed");

    let view = handle_get_policy(
        State(state),
        Some(Extension(alice())),
        Query(PolicyQuery {
            sheet_id: Some(sheet_id),
        }),
    )
    .await
    .expect("policy read")
    .0;
    assert_eq!(view.audit.len(), 1);
    assert_eq!(view.audit[0].kind, "export");
    assert_eq!(view.audit[0].who, "Alice");
    assert!(view.audit[0].detail.contains("csv"));
}

#[tokio::test]
async fn an_audit_entry_older_than_the_window_is_refused() {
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
    let error = handle_append_audit(
        State(state.clone()),
        Some(Extension(alice())),
        Json(PolicyAuditRequest {
            sheet_id: sheet_id.clone(),
            kind: "edit".to_string(),
            detail: "A1".to_string(),
            at: Some(Utc::now() - chrono::Duration::days(40)),
        }),
    )
    .await
    .expect_err("expired entry");
    assert_eq!(error.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(code(&error.1), "policy_audit_entry_expired");

    let view = handle_append_audit(
        State(state),
        Some(Extension(alice())),
        Json(PolicyAuditRequest {
            sheet_id,
            kind: "edit".to_string(),
            detail: "A1".to_string(),
            at: None,
        }),
    )
    .await
    .expect("recent entry accepted")
    .0;
    assert_eq!(view.audit.len(), 1);
    assert_eq!(view.audit[0].who, "Alice");
}

#[tokio::test]
async fn the_external_share_rule_denies_an_email_only_grantee() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.external_share = ExternalShare::Deny;
        }),
    )
    .await
    .expect("policy stored");

    let error = handle_share_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(ShareRequest {
            sheet_id: sheet_id.clone(),
            email: "stranger@elsewhere.test".to_string(),
            permission: "view".to_string(),
            user_id: None,
        }),
    )
    .await
    .expect_err("external grant denied");
    assert_eq!(error.0, StatusCode::FORBIDDEN);
    assert_eq!(code(&error.1), "policy_external_share_denied");

    // A resolved account is internal, so the same rule allows it.
    handle_share_sheet(
        State(state),
        Some(Extension(alice())),
        Json(ShareRequest {
            sheet_id,
            email: "bob@example.com".to_string(),
            permission: "view".to_string(),
            user_id: Some("u-bob".to_string()),
        }),
    )
    .await
    .expect("internal grant allowed");
}

#[test]
fn the_external_grant_derivation_uses_domains_then_the_account_id() {
    let domains = vec!["example.com".to_string()];
    assert!(!is_external_grant(
        Some("u-bob"),
        "anyone@elsewhere.test",
        &domains
    ));
    assert!(!is_external_grant(None, "bob@example.com", &domains));
    assert!(!is_external_grant(None, "BOB@EXAMPLE.COM", &domains));
    assert!(is_external_grant(None, "bob@elsewhere.test", &domains));
    assert!(is_external_grant(None, "", &domains));
    assert!(is_external_grant(Some("  "), "bob@example.com", &[]));
}

#[test]
fn the_watermark_is_stamped_into_text_exports_only() {
    let csv = stamp_text_export("csv", b"a,b\r\n1,2\r\n".to_vec(), "SECRET");
    assert!(String::from_utf8_lossy(&csv).contains("SECRET"));
    let html = stamp_text_export("html", b"<html><body>x</body></html>".to_vec(), "SECRET");
    let html = String::from_utf8_lossy(&html).to_string();
    assert!(html.contains("<footer class=\"gb-watermark\">SECRET</footer></body>"));
    let md = stamp_text_export("markdown", b"# T\n".to_vec(), "SECRET");
    assert!(String::from_utf8_lossy(&md).contains("**SECRET**"));
    // Binary formats keep their bytes: the header carries the watermark.
    assert_eq!(
        stamp_text_export("xlsx", b"PK\x03\x04".to_vec(), "SECRET"),
        b"PK\x03\x04".to_vec()
    );
}

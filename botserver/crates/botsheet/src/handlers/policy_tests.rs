//! Policy routes and write protection (#3197): persistence, provenance, the
//! admin gate, the retention/watermark rules and the range that refuses writes.

use std::sync::Arc;

use super::policy_test_support::*;
use axum::extract::{Extension, Query, State};
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::types::{
    ExportPolicy, ExternalShare, PolicyQuery, ProtectionPolicy, ProtectionScope, WatermarkPolicy,
};
use serde_json::json;

use crate::handlers::advanced::handle_protect_sheet;
use crate::handlers::cell_ops::handle_update_cell;
use crate::handlers::create::handle_set_cells;
use crate::handlers::crud::handle_share_sheet;
use crate::handlers::policy::handle_get_policy;
use crate::state::DriveOps;
use botsheet_core::types::ProtectSheetRequest;
use botsheet_core::types::ShareRequest;

#[tokio::test]
async fn a_new_workbook_reports_the_permissive_default_from_the_server() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;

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
    assert_eq!(view.enforcement, "server");
    assert!(view.can_edit, "the owner administers the policy");
    assert_eq!(view.policy.audit.retention_days, 365);
    assert!(view.policy.history.is_empty());
}

#[tokio::test]
async fn the_policy_persists_across_a_server_restart() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive.clone());
    let sheet_id = new_workbook(&state).await;
    put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.classification.export_policy = ExportPolicy::Deny;
            next.watermark = WatermarkPolicy {
                required: true,
                text: "CONFIDENTIAL".to_string(),
            };
            next.audit.retention_days = 30;
        }),
    )
    .await
    .expect("policy stored");

    // A new process: empty registry, same Drive. Only the workbook JSON survives.
    botsheet_core::types::forget_enterprise_policy(&sheet_id);
    let restarted = state_with(drive);
    let view = handle_get_policy(
        State(restarted),
        Some(Extension(alice())),
        Query(PolicyQuery {
            sheet_id: Some(sheet_id),
        }),
    )
    .await
    .expect("policy read after restart")
    .0;
    assert_eq!(view.policy.classification.export_policy, ExportPolicy::Deny);
    assert_eq!(view.policy.watermark.text, "CONFIDENTIAL");
    assert_eq!(view.policy.audit.retention_days, 30);
    assert_eq!(view.updated_by.as_deref(), Some("Alice"));
    assert_eq!(view.history.len(), 1, "the change is attributed");
}

#[tokio::test]
async fn a_non_admin_cannot_change_the_policy() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    let Json(reply) = handle_share_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(ShareRequest {
            sheet_id: sheet_id.clone(),
            email: "bob@example.com".to_string(),
            permission: "edit".to_string(),
            user_id: Some("u-bob".to_string()),
        }),
    )
    .await
    .expect("alice shares with bob");
    assert_eq!(reply["success"], true);

    let error = put_policy(
        &state,
        &sheet_id,
        bob(),
        policy(|next| {
            next.classification.export_policy = ExportPolicy::Deny;
        }),
    )
    .await
    .expect_err("bob is not the owner");
    assert_eq!(error.0, StatusCode::FORBIDDEN);
    assert_eq!(code(&error.1), "policy_admin_required");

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
    assert_eq!(
        view.policy.classification.export_policy,
        ExportPolicy::Allow,
        "bob's refused request must not have stored anything"
    );
    assert!(
        view.history.is_empty(),
        "a refused policy change leaves no provenance entry"
    );
}

#[tokio::test]
async fn a_retention_window_outside_the_range_is_refused_with_a_code() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    let error = put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.audit.retention_days = 0;
        }),
    )
    .await
    .expect_err("zero days is invalid");
    assert_eq!(error.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(code(&error.1), "policy_retention_out_of_range");
}

#[tokio::test]
async fn a_required_watermark_without_text_is_refused_with_a_code() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    let error = put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.watermark.required = true;
        }),
    )
    .await
    .expect_err("no text");
    assert_eq!(error.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(code(&error.1), "policy_watermark_text_required");
}

#[tokio::test]
async fn a_protected_range_blocks_single_bulk_and_format_writes() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.protection = ProtectionPolicy {
                scope: ProtectionScope::Range,
                target: "A1:B2".to_string(),
                locked: true,
                ..ProtectionPolicy::default()
            };
        }),
    )
    .await
    .expect("protection stored");

    let error = handle_update_cell(
        State(state.clone()),
        Some(Extension(alice())),
        Json(cell_request(&sheet_id, 0, 0)),
    )
    .await
    .expect_err("inside the protected range");
    assert_eq!(error.0, StatusCode::FORBIDDEN);
    assert_eq!(code(&error.1), "policy_range_protected");

    let error = handle_set_cells(
        State(state.clone()),
        Some(Extension(alice())),
        Json(crate::handlers::create::SetCellsRequest {
            sheet_id: sheet_id.clone(),
            worksheet_index: 0,
            range: "A1:B2".to_string(),
            values: Some(json!([["x", "y"], ["z", "w"]])),
            styles: None,
            formats: None,
            merge: None,
            conditional: None,
        }),
    )
    .await
    .expect_err("bulk write into the protected range");
    assert_eq!(error.0, StatusCode::FORBIDDEN);
    assert_eq!(code(&error.1), "policy_range_protected");

    // Outside the protected rectangle the same user can still write.
    let Json(reply) = handle_update_cell(
        State(state),
        Some(Extension(alice())),
        Json(cell_request(&sheet_id, 30, 8)),
    )
    .await
    .expect("outside is writable");
    assert!(reply.success);
}

#[tokio::test]
async fn a_second_author_cannot_overwrite_a_protected_range() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    let Json(reply) = handle_share_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(ShareRequest {
            sheet_id: sheet_id.clone(),
            email: "bob@example.com".to_string(),
            permission: "edit".to_string(),
            user_id: Some("u-bob".to_string()),
        }),
    )
    .await
    .expect("shared as editor");
    assert_eq!(reply["success"], true);
    put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.protection = ProtectionPolicy {
                scope: ProtectionScope::Sheet,
                locked: true,
                ..ProtectionPolicy::default()
            };
        }),
    )
    .await
    .expect("protection stored");

    let error = handle_update_cell(
        State(state),
        Some(Extension(bob())),
        Json(cell_request(&sheet_id, 1, 1)),
    )
    .await
    .expect_err("bob must not write a protected sheet");
    assert_eq!(error.0, StatusCode::FORBIDDEN);
    assert_eq!(code(&error.1), "policy_range_protected");
}

#[tokio::test]
async fn a_bulk_write_respects_the_worksheet_protection_it_used_to_skip() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    let Json(reply) = handle_protect_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(ProtectSheetRequest {
            sheet_id: sheet_id.clone(),
            worksheet_index: 0,
            protection: botsheet_core::types::SheetProtection {
                protected: true,
                ..Default::default()
            },
            password: None,
        }),
    )
    .await
    .expect("sheet protected");
    assert!(reply.success);

    let error = handle_set_cells(
        State(state),
        Some(Extension(alice())),
        Json(crate::handlers::create::SetCellsRequest {
            sheet_id,
            worksheet_index: 0,
            range: "C3".to_string(),
            values: Some(json!([["blocked"]])),
            styles: None,
            formats: None,
            merge: None,
            conditional: None,
        }),
    )
    .await
    .expect_err("bulk write on a protected sheet");
    assert_eq!(error.0, StatusCode::FORBIDDEN);
    assert_eq!(code(&error.1), "worksheet_protected");
}

#[tokio::test]
async fn a_range_access_rule_refuses_the_hidden_role_and_lets_the_owner_through() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive);
    let sheet_id = new_workbook(&state).await;
    let Json(reply) = handle_share_sheet(
        State(state.clone()),
        Some(Extension(alice())),
        Json(ShareRequest {
            sheet_id: sheet_id.clone(),
            email: "bob@example.com".to_string(),
            permission: "edit".to_string(),
            user_id: Some("u-bob".to_string()),
        }),
    )
    .await
    .expect("shared as editor");
    assert_eq!(reply["success"], true);
    put_policy(
        &state,
        &sheet_id,
        alice(),
        policy(|next| {
            next.range_access = vec![botsheet_core::types::RangeAccessRule {
                range: "A1:B2".to_string(),
                readable: Vec::new(),
                hidden: vec!["editor".to_string()],
            }];
        }),
    )
    .await
    .expect("range access stored");

    // The editor's role is derived from the grant, so the rule applies to bob.
    let error = handle_update_cell(
        State(state.clone()),
        Some(Extension(bob())),
        Json(cell_request(&sheet_id, 1, 1)),
    )
    .await
    .expect_err("the editor is hidden from B2");
    assert_eq!(error.0, StatusCode::FORBIDDEN);
    assert_eq!(code(&error.1), "policy_range_role_denied");

    // The same refusal prices a bulk write before the first cell is touched.
    let error = handle_set_cells(
        State(state.clone()),
        Some(Extension(bob())),
        Json(crate::handlers::create::SetCellsRequest {
            sheet_id: sheet_id.clone(),
            worksheet_index: 0,
            range: "A1:B2".to_string(),
            values: Some(json!([["x", "y"], ["z", "w"]])),
            styles: None,
            formats: None,
            merge: None,
            conditional: None,
        }),
    )
    .await
    .expect_err("the bulk write intersects the hidden range");
    assert_eq!(error.0, StatusCode::FORBIDDEN);
    assert_eq!(code(&error.1), "policy_range_role_denied");

    // Outside the rule the editor still writes…
    let Json(reply) = handle_update_cell(
        State(state.clone()),
        Some(Extension(bob())),
        Json(cell_request(&sheet_id, 30, 8)),
    )
    .await
    .expect("outside the rule is writable");
    assert!(reply.success);

    // …and the owner administers the policy, so the rule does not bind the owner.
    let Json(reply) = handle_update_cell(
        State(state),
        Some(Extension(alice())),
        Json(cell_request(&sheet_id, 1, 1)),
    )
    .await
    .expect("the owner keeps writing the range it protects");
    assert!(reply.success);
}

#[tokio::test]
async fn the_policy_lives_in_the_workbook_json_and_no_table_appears() {
    let drive = Arc::new(MemDrive::default());
    let state = state_with(drive.clone());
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

    let keys = drive.keys();
    let workbook_key = keys
        .iter()
        .find(|key| key.ends_with(&format!("{sheet_id}.json")))
        .expect("the workbook document is the only policy store");
    assert!(
        keys.iter().all(|key| !key.contains("polic")),
        "no policy table or sidecar may appear: {keys:?}"
    );
    let bytes = drive
        .get_object("gbo", workbook_key)
        .await
        .expect("workbook readable");
    let document = String::from_utf8_lossy(&bytes).to_string();
    assert!(document.contains("\"policy\""), "policy key missing");
    assert!(document.contains("\"externalShare\":\"deny\""));
    assert!(document.contains("\"Payroll\""), "workbook data preserved");
}

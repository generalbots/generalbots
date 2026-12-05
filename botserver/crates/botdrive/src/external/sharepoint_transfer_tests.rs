//! Idempotency, conflict and scope tests for the SharePoint row bridge (#3144).
//!
//! The runner's write decision is the shared [`decide_export`] contract with a
//! ledger entry as its "existing" version. These tests pin the three outcomes a
//! re-run can produce, plus the scope vocabulary that keeps a read-only grant
//! from ever reaching a write.

use crate::external::surface::{SurfaceCode, SurfaceError};
use crate::external::transfer_rules::{
    decide_export, ConflictPolicy, ExportDecision, RemoteVersion,
};
use crate::external::types::Provider;

fn existing(version: Option<&str>) -> RemoteVersion {
    RemoteVersion {
        remote_id: "42".to_string(),
        name: "sha256:abc".to_string(),
        version: version.map(String::from),
    }
}

#[test]
fn a_re_run_skips_rows_the_ledger_already_knows() {
    let row = existing(Some("\"v1\""));
    let decision = decide_export(
        ConflictPolicy::Skip,
        Some(&row),
        None,
        "sha256:abc",
    );
    assert_eq!(
        decision,
        ExportDecision::Skip {
            remote_id: "42".to_string(),
            remote_version: Some("\"v1\"".to_string()),
        }
    );
}

#[test]
fn overwrite_updates_the_same_row_when_the_ledger_version_matches() {
    let row = existing(Some("\"v1\""));
    let decision = decide_export(
        ConflictPolicy::Overwrite,
        Some(&row),
        Some("\"v1\""),
        "sha256:abc",
    );
    assert_eq!(
        decision,
        ExportDecision::Update {
            remote_id: "42".to_string(),
            name: "sha256:abc".to_string(),
            remote_version: Some("\"v1\"".to_string()),
        }
    );
}

#[test]
fn a_moved_version_is_reported_as_a_conflict_without_writing() {
    let row = existing(Some("\"v2\""));
    let decision = decide_export(
        ConflictPolicy::Overwrite,
        Some(&row),
        Some("\"v1\""),
        "sha256:abc",
    );
    assert_eq!(
        decision,
        ExportDecision::Conflict {
            remote_id: "42".to_string(),
            expected_version: Some("\"v1\"".to_string()),
            remote_version: Some("\"v2\"".to_string()),
        }
    );
}

#[test]
fn keep_both_creates_a_second_row() {
    let row = existing(Some("\"v1\""));
    let decision = decide_export(
        ConflictPolicy::KeepBoth,
        Some(&row),
        None,
        "sha256:abc",
    );
    assert_eq!(
        decision,
        ExportDecision::Create {
            name: "sha256:abc (General Bots copy)".to_string(),
        }
    );
}

#[test]
fn the_write_scope_is_read_from_the_sharepoint_grant() {
    assert!(Provider::SharePoint
        .granted_scopes_allow_write("Sites.Read.All Sites.ReadWrite.All offline_access"));
    assert!(!Provider::SharePoint.granted_scopes_allow_write("Sites.Read.All offline_access"));
    assert!(!Provider::SharePoint.granted_scopes_allow_write(""));
    assert_eq!(Provider::SharePoint.as_str(), "sharepoint");
    assert!(!Provider::SharePoint.has_change_feed());
}

#[test]
fn a_read_only_connection_answers_missing_write_scope_not_a_retry() {
    let error = SurfaceError::new(SurfaceCode::MissingWriteScope);
    assert_eq!(error.status().as_u16(), 403);
    assert_eq!(error.code().code(), "missing_write_scope");
    assert!(error.code().reconnect());
    let body = error.body();
    assert_eq!(
        body.get("connect_endpoint").and_then(|value| value.as_str()),
        Some("/api/external-drives/connect")
    );
}

#[test]
fn an_invalid_mapping_is_a_typed_422() {
    let error = SurfaceError::new(SurfaceCode::InvalidMapping);
    assert_eq!(error.status().as_u16(), 422);
    let body = error.body();
    assert_eq!(
        body.get("code").and_then(|value| value.as_str()),
        Some("invalid_mapping")
    );
    assert_eq!(
        body.get("reconnect").and_then(|value| value.as_bool()),
        Some(false)
    );
}

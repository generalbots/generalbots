//! Idempotency, conflict and scope tests for the SharePoint row bridge (#3144).
//!
//! The runner's write decision is the shared [`decide_export`] contract with a
//! ledger entry as its "existing" version. These tests pin the three outcomes a
//! re-run can produce, plus the scope vocabulary that keeps a read-only grant
//! from ever reaching a write.
//!
//! The last test re-checks the UI's request contract against the real
//! [`safe_id`] and [`safe_destination_key`] rules (#3445): the Files tab copies
//! those rules so it can refuse a bad selection before the request leaves the
//! browser, and both sides read the same fixture. If the server tightens a
//! rule, this test fails until the UI copy and the fixture are updated.

use super::graph::safe_id;
use crate::external::surface::{SurfaceCode, SurfaceError};
use crate::external::transfer_rules::{
    decide_export, safe_destination_key, ConflictPolicy, ExportDecision, RemoteVersion,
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
    let decision = decide_export(ConflictPolicy::Skip, Some(&row), None, "sha256:abc");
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
    let decision = decide_export(ConflictPolicy::KeepBoth, Some(&row), None, "sha256:abc");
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
        body.get("connect_endpoint")
            .and_then(|value| value.as_str()),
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

/// The fixture the Files tab also asserts (`botui/ui/suite/tests/...`).
const CONTRACT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../botui/ui/suite/tests/webtest-integrations-sharepoint-transfer/contract.json"
));

#[derive(Debug, serde::Deserialize)]
struct Contract {
    safe_id: SafeIdCases,
    destination_key: Vec<KeyCase>,
    request: RequestContract,
}

#[derive(Debug, serde::Deserialize)]
struct SafeIdCases {
    accepted: Vec<String>,
    refused: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
struct KeyCase {
    prefix: String,
    name: String,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
struct RequestContract {
    site_id: String,
    list_id: String,
    destination_prefix: String,
    expected_file_name: String,
    expected_key: String,
    expected_body: serde_json::Value,
}

fn contract() -> Contract {
    serde_json::from_str(CONTRACT).expect("the shared SharePoint transfer fixture parses")
}

#[test]
fn the_ui_id_contract_matches_the_server_rule() {
    let contract = contract();
    for id in &contract.safe_id.accepted {
        assert_eq!(safe_id(id), Some(id.as_str()), "accepted id {id:?}");
    }
    for id in &contract.safe_id.refused {
        assert_eq!(safe_id(id), None, "refused id {id:?}");
    }
}

#[test]
fn the_ui_destination_key_contract_matches_the_server_rule() {
    let contract = contract();
    for case in &contract.destination_key {
        let actual = safe_destination_key(&case.prefix, &case.name);
        match (&case.key, &case.error) {
            (Some(key), None) => {
                assert_eq!(
                    actual.as_ref().map(String::as_str),
                    Ok(key.as_str()),
                    "case {case:?}"
                );
            }
            (None, Some(error)) => {
                assert_eq!(
                    actual.as_ref().map_err(|issue| issue.code()),
                    Err(error.as_str()),
                    "case {case:?}"
                );
            }
            (Some(_), Some(_)) | (None, None) => {
                assert_ne!(
                    case.key.is_some(),
                    case.error.is_some(),
                    "fixture case must name exactly one outcome: {case:?}"
                );
            }
        }
    }
}

#[test]
fn the_files_tab_request_is_the_body_the_route_validates() {
    let contract = contract();
    let request = &contract.request;
    assert_eq!(safe_id(&request.site_id), Some(request.site_id.as_str()));
    assert_eq!(safe_id(&request.list_id), Some(request.list_id.as_str()));
    assert_eq!(
        safe_destination_key(&request.destination_prefix, &request.expected_file_name)
            .as_ref()
            .map(String::as_str),
        Ok(request.expected_key.as_str())
    );
    let body = &request.expected_body;
    let body_key = body
        .get("destination_key")
        .and_then(|value| value.as_str())
        .expect("the expected body carries its destination key");
    assert_eq!(
        safe_destination_key("", body_key)
            .as_ref()
            .map(String::as_str),
        Ok(body_key)
    );
    assert_eq!(
        body.get("site_id").and_then(|value| value.as_str()),
        Some(request.site_id.as_str())
    );
    assert_eq!(
        body.get("list_id").and_then(|value| value.as_str()),
        Some(request.list_id.as_str())
    );
    let conflict = body
        .get("conflict")
        .and_then(|value| value.as_str())
        .expect("the expected body carries its conflict policy");
    assert!(
        ConflictPolicy::parse(conflict).is_some(),
        "conflict is a policy"
    );
}

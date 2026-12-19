//! Rust port of scripts/tests/test_office_key_lifecycle_3721.py.

use crate::codec::{b64, canonical, hex};
use crate::core::{
    all_keys, Journal, LifecycleError, PASS, REQUIRED_CHECKS, REQUIRED_OPS,
};
use crate::drill::{run_drill, DrillResult};
use crate::tests_common::{clean_build, control_record};
use crate::validate::{validate_control, validate_evidence};
use crate::vault::Vault;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::OnceLock;

fn drill() -> Result<&'static DrillResult, String> {
    static CELL: OnceLock<Result<DrillResult, String>> = OnceLock::new();
    let result = CELL.get_or_init(|| {
        let build = clean_build();
        run_drill(Some(&build), None)
    });
    match result {
        Ok(value) => Ok(value),
        Err(error) => Err(error.clone()),
    }
}

fn code_of(result: Result<(), LifecycleError>) -> String {
    match result {
        Ok(()) => "OK".to_string(),
        Err(error) => error.code,
    }
}

fn setup_vault() -> Result<(Vault, crate::core::Key, crate::core::Key), String> {
    let mut vault = Vault::new(Some("2026-12-15T00:00:00Z"))?;
    let kek = vault.generate("kek", Some(90), true).map_err(|e| e.to_string())?;
    let dek = vault.generate("dek", Some(90), true).map_err(|e| e.to_string())?;
    vault
        .wrap_dek(&dek.id(), &kek.id())
        .map_err(|e| e.to_string())?;
    Ok((vault, kek, dek))
}

#[test]
fn test_every_required_check_passes() -> Result<(), String> {
    let result = drill()?;
    let statuses: std::collections::HashMap<String, String> = result
        .checks
        .iter()
        .map(|item| (item.id.clone(), item.status.clone()))
        .collect();
    let expected: HashSet<String> = REQUIRED_CHECKS.iter().map(|id| (*id).to_string()).collect();
    assert_eq!(statuses.keys().cloned().collect::<HashSet<_>>(), expected);
    assert!(statuses.values().all(|status| status.as_str() == PASS));
    assert_eq!(
        result.evidence.get("status").and_then(Value::as_str),
        Some(PASS)
    );
    Ok(())
}

#[test]
fn test_required_operations_are_present() -> Result<(), String> {
    let result = drill()?;
    let operations = result
        .evidence
        .get("operations")
        .and_then(Value::as_array)
        .ok_or("missing operations")?;
    let ops: HashSet<String> = operations
        .iter()
        .filter_map(|entry| entry.get("op").and_then(Value::as_str))
        .map(str::to_string)
        .collect();
    for required in REQUIRED_OPS.iter() {
        assert!(ops.contains(*required), "missing operation {required}");
    }
    let refusals = operations
        .iter()
        .filter(|entry| {
            entry.get("op").and_then(Value::as_str) == Some("retire")
                && entry.get("result").and_then(Value::as_str) == Some("refused")
        })
        .count();
    assert!(refusals >= 2);
    Ok(())
}

#[test]
fn test_journal_chain_verifies() -> Result<(), String> {
    let result = drill()?;
    let journal = result.evidence.get("journal").ok_or("missing journal")?;
    assert_eq!(journal.get("verified").and_then(Value::as_bool), Some(true));
    let operations = result
        .evidence
        .get("operations")
        .and_then(Value::as_array)
        .ok_or("missing operations")?;
    assert_eq!(
        journal.get("entries").and_then(Value::as_i64),
        Some(operations.len() as i64)
    );
    assert!(Journal::new("2026-12-15T00:00:00Z")
        .verify(Some(operations))
        .is_empty());
    Ok(())
}

#[test]
fn test_evidence_covers_all_office_artifact_types() -> Result<(), String> {
    let result = drill()?;
    let artifacts = result
        .evidence
        .get("artifacts")
        .and_then(Value::as_array)
        .ok_or("missing artifacts")?;
    let kinds: HashSet<&str> = artifacts
        .iter()
        .filter_map(|item| item.get("kind").and_then(Value::as_str))
        .collect();
    for kind in ["docx", "xlsx", "pptx"] {
        assert!(kinds.contains(kind));
    }
    for item in artifacts {
        for field in ["plaintext_sha256", "ciphertext_sha256"] {
            let value = item.get(field).and_then(Value::as_str).unwrap_or("");
            assert_eq!(value.len(), 64);
            assert!(value.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()));
        }
        assert!(item
            .get("bytes_ciphertext")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            > 0);
    }
    Ok(())
}

#[test]
fn test_evidence_has_retired_key_tombstones() -> Result<(), String> {
    let result = drill()?;
    let keys = result
        .evidence
        .get("keys")
        .and_then(Value::as_array)
        .ok_or("missing keys")?;
    let retired: Vec<&Value> = keys
        .iter()
        .filter(|row| row.get("state").and_then(Value::as_str) == Some("retired"))
        .collect();
    assert!(retired
        .iter()
        .any(|row| row.get("purpose").and_then(Value::as_str) == Some("kek")));
    assert!(retired
        .iter()
        .any(|row| row.get("purpose").and_then(Value::as_str) == Some("dek")));
    assert!(retired
        .iter()
        .all(|row| row.get("material_destroyed").and_then(Value::as_bool) == Some(true)));
    Ok(())
}

#[test]
fn test_evidence_contains_no_key_material() -> Result<(), String> {
    let result = drill()?;
    let serialized = canonical(&result.evidence);
    for material in &result.secret_material {
        assert!(!serialized.contains(hex(material).as_str()));
        assert!(!serialized.contains(b64(material).as_str()));
    }
    let forbidden: HashSet<String> = ["material", "key_data", "plaintext", "passphrase", "recovery_secret"]
        .iter()
        .map(|item| (*item).to_string())
        .collect();
    let found = all_keys(&result.evidence);
    assert!(forbidden.intersection(&found).next().is_none());
    Ok(())
}

#[test]
fn test_each_run_uses_fresh_key_material() -> Result<(), String> {
    let first = drill()?;
    let build = clean_build();
    let second = run_drill(Some(&build), None)?;
    assert_ne!(second.evidence.get("run_id"), first.evidence.get("run_id"));
    assert_ne!(
        second.evidence.get("journal").and_then(|j| j.get("head")),
        first.evidence.get("journal").and_then(|j| j.get("head"))
    );
    for material in &second.secret_material {
        assert!(!first.secret_material.contains(material));
    }
    Ok(())
}

#[test]
fn test_unknown_purpose_is_rejected() -> Result<(), String> {
    let (mut vault, _, _) = setup_vault()?;
    assert_eq!(
        code_of(vault.generate("signing", Some(90), false).map(|_| ())),
        "invalid_purpose"
    );
    Ok(())
}

#[test]
fn test_unknown_artifact_is_rejected() -> Result<(), String> {
    let (vault, _, _) = setup_vault()?;
    assert_eq!(
        code_of(vault.open_artifact("missing").map(|_| ())),
        "unknown_artifact"
    );
    Ok(())
}

#[test]
fn test_unknown_key_is_rejected() -> Result<(), String> {
    let (mut vault, _, _) = setup_vault()?;
    assert_eq!(
        code_of(
            vault
                .protect_artifact("doc-1", "docx", b"body", "missing-key")
                .map(|_| ())
        ),
        "unknown_key"
    );
    Ok(())
}

#[test]
fn test_expired_key_allows_reads_but_refuses_writes() -> Result<(), String> {
    let (mut vault, _, dek) = setup_vault()?;
    vault
        .protect_artifact("doc-1", "docx", b"body", &dek.id())
        .map_err(|e| e.to_string())?;
    dek.inner.borrow_mut().expires_at = Some("2026-12-14T00:00:00Z".to_string());
    assert_eq!(
        vault.open_artifact("doc-1").map_err(|e| e.to_string())?,
        b"body".to_vec()
    );
    assert_eq!(
        code_of(
            vault
                .protect_artifact("doc-2", "docx", b"body", &dek.id())
                .map(|_| ())
        ),
        "expired_key"
    );
    Ok(())
}

#[test]
fn test_destroyed_material_is_unusable() -> Result<(), String> {
    let (mut vault, _, dek) = setup_vault()?;
    dek.inner.borrow_mut().material = vec![0u8; 16];
    assert_eq!(
        code_of(
            vault
                .protect_artifact("doc-1", "docx", b"body", &dek.id())
                .map(|_| ())
        ),
        "key_material_destroyed"
    );
    Ok(())
}

#[test]
fn test_restore_has_no_unwrapped_keys() -> Result<(), String> {
    let (mut vault, _, dek) = setup_vault()?;
    vault
        .protect_artifact("doc-1", "docx", b"body", &dek.id())
        .map_err(|e| e.to_string())?;
    let restored = Vault::restore(&vault.persisted_state())?;
    assert!(restored.keys.is_empty());
    assert_eq!(
        code_of(restored.open_artifact("doc-1").map(|_| ())),
        "unknown_key"
    );
    Ok(())
}

#[test]
fn test_retire_unknown_key_and_double_retire() -> Result<(), String> {
    let (mut vault, _, _) = setup_vault()?;
    assert_eq!(code_of(vault.retire("missing").map(|_| ())), "unknown_key");
    let spare = vault.generate("dek", Some(90), false).map_err(|e| e.to_string())?;
    vault.retire(&spare.id()).map_err(|e| e.to_string())?;
    assert_eq!(
        code_of(vault.retire(&spare.id()).map(|_| ())),
        "already_retired"
    );
    Ok(())
}

#[test]
fn test_primary_key_cannot_retire() -> Result<(), String> {
    let (mut vault, _, dek) = setup_vault()?;
    assert_eq!(code_of(vault.retire(&dek.id()).map(|_| ())), "primary_key");
    Ok(())
}

#[test]
fn test_referenced_kek_cannot_retire() -> Result<(), String> {
    let (mut vault, kek, _) = setup_vault()?;
    vault.generate("kek", Some(90), true).map_err(|e| e.to_string())?;
    assert_eq!(
        code_of(vault.retire(&kek.id()).map(|_| ())),
        "referenced_by_wrapping"
    );
    Ok(())
}

#[test]
fn test_envelope_can_retire_once() -> Result<(), String> {
    let (mut vault, kek, _) = setup_vault()?;
    let envelope = vault
        .seal_recovery(&kek.id(), b"passphrase", "test")
        .map_err(|e| e.to_string())?;
    vault
        .retire_envelope(&envelope.envelope_id)
        .map_err(|e| e.to_string())?;
    assert_eq!(
        code_of(vault.retire_envelope(&envelope.envelope_id).map(|_| ())),
        "already_retired"
    );
    Ok(())
}

#[test]
fn test_journal_detects_edit_drop_and_reorder() -> Result<(), String> {
    let (mut vault, _, dek) = setup_vault()?;
    vault
        .protect_artifact("doc-1", "docx", b"body", &dek.id())
        .map_err(|e| e.to_string())?;
    let entries = vault.journal.entries.clone();
    let verifier = Journal::new("2026-12-15T00:00:00Z");
    let mut edited = entries.clone();
    edited[1]["detail"]["purpose"] = json!("kek");
    assert!(!verifier.verify(Some(&edited)).is_empty());
    let mut dropped = entries.clone();
    dropped.remove(1);
    assert!(!verifier.verify(Some(&dropped)).is_empty());
    let mut reordered = entries.clone();
    reordered.swap(1, 2);
    assert!(!verifier.verify(Some(&reordered)).is_empty());
    Ok(())
}

#[test]
fn test_complete_record_passes() -> Result<(), String> {
    let result = drill()?;
    let build = clean_build();
    let (status, detail) = validate_evidence(&result.evidence, Some(&build), Some(result));
    assert_eq!(status, PASS, "{detail}");
    Ok(())
}

#[test]
fn test_wrong_schema_is_gap() -> Result<(), String> {
    let result = drill()?;
    let mut data = result.evidence.clone();
    data["schema"] = json!("something-else");
    let build = clean_build();
    let (status, detail) = validate_evidence(&data, Some(&build), None);
    assert_eq!(status, "GAP");
    assert!(detail.contains("schema must be"));
    Ok(())
}

#[test]
fn test_non_pass_status_is_fail() -> Result<(), String> {
    let result = drill()?;
    let mut data = result.evidence.clone();
    data["status"] = json!("fail");
    let build = clean_build();
    let (status, detail) = validate_evidence(&data, Some(&build), None);
    assert_eq!(status, "FAIL");
    assert!(detail.contains("not 'pass'"));
    Ok(())
}

#[test]
fn test_missing_journal_is_gap() -> Result<(), String> {
    let result = drill()?;
    let mut data = result.evidence.clone();
    if let Some(object) = data.as_object_mut() {
        object.remove("journal");
    }
    let build = clean_build();
    let (status, detail) = validate_evidence(&data, Some(&build), None);
    assert_eq!(status, "GAP");
    assert!(detail.contains("journal"));
    Ok(())
}

#[test]
fn test_build_mismatch_is_gap() -> Result<(), String> {
    let result = drill()?;
    let build = json!({"revision": "deadbee", "dirty": false});
    let (status, detail) = validate_evidence(&result.evidence, Some(&build), None);
    assert_eq!(status, "GAP");
    assert!(detail.contains("!= evaluated build"));
    Ok(())
}

#[test]
fn test_dirty_record_is_gap() -> Result<(), String> {
    let result = drill()?;
    let mut data = result.evidence.clone();
    data["build"]["dirty"] = json!(true);
    let build = clean_build();
    let (status, detail) = validate_evidence(&data, Some(&build), None);
    assert_eq!(status, "GAP");
    assert!(detail.contains("dirty"));
    Ok(())
}

#[test]
fn test_missing_check_is_gap() -> Result<(), String> {
    let result = drill()?;
    let mut data = result.evidence.clone();
    if let Some(checks) = data.get_mut("checks").and_then(Value::as_array_mut) {
        checks.remove(0);
    }
    let build = clean_build();
    let (status, detail) = validate_evidence(&data, Some(&build), None);
    assert_eq!(status, "GAP");
    assert!(detail.contains("checks missing"));
    Ok(())
}

#[test]
fn test_failed_check_is_fail() -> Result<(), String> {
    let result = drill()?;
    let mut data = result.evidence.clone();
    data["checks"][0]["status"] = json!("FAIL");
    let build = clean_build();
    let (status, detail) = validate_evidence(&data, Some(&build), None);
    assert_eq!(status, "FAIL");
    assert!(detail.contains("is 'FAIL'"));
    Ok(())
}

#[test]
fn test_stale_run_is_gap() -> Result<(), String> {
    let result = drill()?;
    let build = clean_build();
    let second = run_drill(Some(&build), None)?;
    let (status, detail) = validate_evidence(&result.evidence, Some(&build), Some(&second));
    assert_eq!(status, "GAP");
    assert!(detail.contains("another drill run"));
    Ok(())
}

#[test]
fn test_edited_operation_breaks_the_chain() -> Result<(), String> {
    let result = drill()?;
    let mut data = result.evidence.clone();
    data["operations"][2]["detail"]["artifact_id"] = json!("tampered");
    let build = clean_build();
    let (status, detail) = validate_evidence(&data, Some(&build), None);
    assert_eq!(status, "GAP");
    assert!(detail.contains("digest does not match"));
    Ok(())
}

#[test]
fn test_dropped_operation_is_gap() -> Result<(), String> {
    let result = drill()?;
    let mut data = result.evidence.clone();
    if let Some(operations) = data.get_mut("operations").and_then(Value::as_array_mut) {
        operations.remove(3);
    }
    let build = clean_build();
    let (status, detail) = validate_evidence(&data, Some(&build), None);
    assert_eq!(status, "GAP");
    assert!(detail.contains("journal"));
    Ok(())
}

#[test]
fn test_secret_field_is_gap() -> Result<(), String> {
    let result = drill()?;
    let mut data = result.evidence.clone();
    data["keys"][0]["material"] = json!("synthetic-leak");
    let build = clean_build();
    let (status, detail) = validate_evidence(&data, Some(&build), None);
    assert_eq!(status, "GAP");
    assert!(detail.contains("'material'"));
    Ok(())
}

#[test]
fn test_public_evidence_ref_is_gap() -> Result<(), String> {
    let result = drill()?;
    let mut data = result.evidence.clone();
    data["evidence_ref"] = json!("https://example.invalid/evidence");
    let build = clean_build();
    let (status, detail) = validate_evidence(&data, Some(&build), None);
    assert_eq!(status, "GAP");
    assert!(detail.contains("evidence_ref"));
    Ok(())
}

#[test]
fn test_non_object_is_gap() -> Result<(), String> {
    let build = clean_build();
    let (status, detail) = validate_evidence(&json!(["not", "an", "object"]), Some(&build), None);
    assert_eq!(status, "GAP");
    assert!(detail.contains("JSON object"));
    Ok(())
}

#[test]
fn test_valid_control_passes() -> Result<(), String> {
    let result = drill()?;
    let control = control_record(&result.evidence);
    let build = clean_build();
    let (status, detail) = validate_control(&control, Some(&build), Some(&result.evidence));
    assert_eq!(status, PASS, "{detail}");
    Ok(())
}

#[test]
fn test_missing_digest_is_gap() -> Result<(), String> {
    let result = drill()?;
    let mut control = control_record(&result.evidence);
    if let Some(object) = control.as_object_mut() {
        object.remove("drill_digest");
    }
    let build = clean_build();
    let (status, detail) = validate_control(&control, Some(&build), Some(&result.evidence));
    assert_eq!(status, "GAP");
    assert!(detail.contains("drill_digest"));
    Ok(())
}

#[test]
fn test_digest_mismatch_is_fail() -> Result<(), String> {
    let result = drill()?;
    let mut control = control_record(&result.evidence);
    control["drill_digest"] = json!("b".repeat(64));
    let build = clean_build();
    let (status, detail) = validate_control(&control, Some(&build), Some(&result.evidence));
    assert_eq!(status, "FAIL");
    assert!(detail.contains("does not match"));
    Ok(())
}

#[test]
fn test_digest_without_evidence_is_gap() -> Result<(), String> {
    let result = drill()?;
    let control = control_record(&result.evidence);
    let build = clean_build();
    let (status, detail) = validate_control(&control, Some(&build), None);
    assert_eq!(status, "GAP");
    assert!(detail.contains("without a machine transcript"));
    Ok(())
}

#[test]
fn test_public_ref_is_gap() -> Result<(), String> {
    let result = drill()?;
    let mut control = control_record(&result.evidence);
    control["evidence_ref"] = json!("https://example.invalid/evidence");
    let build = clean_build();
    let (status, detail) = validate_control(&control, Some(&build), Some(&result.evidence));
    assert_eq!(status, "GAP");
    assert!(detail.contains("private:"));
    Ok(())
}

#[test]
fn test_status_not_pass_is_gap() -> Result<(), String> {
    let result = drill()?;
    let mut control = control_record(&result.evidence);
    control["status"] = json!("limited");
    let build = clean_build();
    let (status, detail) = validate_control(&control, Some(&build), Some(&result.evidence));
    assert_eq!(status, "GAP");
    assert!(detail.contains("status must be pass"));
    Ok(())
}

#[test]
fn test_method_must_name_the_verifier() -> Result<(), String> {
    let result = drill()?;
    let mut control = control_record(&result.evidence);
    control["method"] = json!("manual review");
    let build = clean_build();
    let (status, detail) = validate_control(&control, Some(&build), Some(&result.evidence));
    assert_eq!(status, "GAP");
    assert!(detail.contains("office_key_lifecycle_3721"));
    Ok(())
}

#[test]
fn test_build_mismatch_control_is_gap() -> Result<(), String> {
    let result = drill()?;
    let control = control_record(&result.evidence);
    let build = json!({"revision": "deadbee", "dirty": false});
    let (status, detail) = validate_control(&control, Some(&build), Some(&result.evidence));
    assert_eq!(status, "GAP");
    assert!(detail.contains("control build"));
    Ok(())
}

#[test]
fn test_dirty_control_is_gap() -> Result<(), String> {
    let result = drill()?;
    let mut control = control_record(&result.evidence);
    control["build"]["dirty"] = json!(true);
    let build = clean_build();
    let (status, detail) = validate_control(&control, Some(&build), Some(&result.evidence));
    assert_eq!(status, "GAP");
    assert!(detail.contains("dirty"));
    Ok(())
}

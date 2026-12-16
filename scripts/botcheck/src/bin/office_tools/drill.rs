//! Executable generation/rotation/recovery/retirement drill for #3721.

use super::codec::{b64, canonical, flip_b64, hex, iso_from_epoch, now_epoch, parse_iso, unb64, uuid_v4};
use super::core::{
    all_keys, LifecycleError, ARTIFACT_TYPES, DEFAULT_EVIDENCE, FAIL, ISSUE, KEY_BYTES, PASS,
    REQUIRED_OPS, SCHEMA, SECRET_FIELD_NAMES,
};
use super::vault::Vault;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct Check {
    pub id: String,
    pub status: String,
    pub detail: String,
}

impl Check {
    pub fn to_value(&self) -> Value {
        json!({"id": self.id, "status": self.status, "detail": self.detail})
    }
}

pub struct DrillResult {
    pub evidence: Value,
    pub checks: Vec<Check>,
    pub secret_material: Vec<Vec<u8>>,
}

pub fn check(checks: &mut Vec<Check>, check_id: &str, ok: bool, detail: impl Into<String>) {
    checks.push(Check {
        id: check_id.to_string(),
        status: if ok { PASS } else { FAIL }.to_string(),
        detail: detail.into(),
    });
}

pub fn expect_refusal<F>(
    checks: &mut Vec<Check>,
    check_id: &str,
    code: &str,
    action: F,
    detail: &str,
) -> Option<LifecycleError>
where
    F: FnOnce() -> Result<(), LifecycleError>,
{
    match action() {
        Ok(()) => {
            check(checks, check_id, false, format!("{detail} (no refusal was raised)"));
            None
        }
        Err(error) => {
            let ok = error.code == code;
            check(
                checks,
                check_id,
                ok,
                format!("{detail} (refused with {})", error.code),
            );
            Some(error)
        }
    }
}

fn payload_hex(material: &[u8]) -> (String, String) {
    (hex(material), b64(material))
}

fn payload_for(kind: &str) -> &'static [u8] {
    match kind {
        "docx" => b"PK\x03\x04 synthetic protected DOCX payload for issue 3721",
        "xlsx" => b"PK\x03\x04 synthetic protected XLSX payload for issue 3721",
        "pptx" => b"PK\x03\x04 synthetic protected PPTX payload for issue 3721",
        _ => b"",
    }
}

pub fn run_drill(build: Option<&Value>, at: Option<i64>) -> Result<DrillResult, String> {
    let build_value = match build {
        Some(value) => value.clone(),
        None => json!({"revision": "unknown", "dirty": null}),
    };
    let started = at.unwrap_or_else(now_epoch);
    let started_iso = iso_from_epoch(started);
    // Validate the timestamp exactly as the Python constructor does.
    parse_iso(&started_iso)?;
    let mut vault = Vault::new(Some(&started_iso))?;
    let mut checks: Vec<Check> = Vec::new();
    let mut secret_material: Vec<Vec<u8>> = Vec::new();

    let passphrase_v1 = b"3721-drill recovery passphrase v1 (synthetic)";
    let passphrase_v2 = b"3721-drill recovery passphrase v2 (synthetic)";

    let kek1 = vault
        .generate("kek", Some(90), true)
        .map_err(|error| error.to_string())?;
    let dek1 = vault
        .generate("dek", Some(90), true)
        .map_err(|error| error.to_string())?;
    let kek1_material = kek1.material_bytes().map_err(|error| error.to_string())?;
    let dek1_material = dek1.material_bytes().map_err(|error| error.to_string())?;
    secret_material.push(kek1_material.clone());
    secret_material.push(dek1_material.clone());
    check(
        &mut checks,
        "generation.key-material",
        kek1_material.len() == KEY_BYTES
            && dek1_material.len() == KEY_BYTES
            && kek1_material != dek1_material
            && kek1.id() != dek1.id(),
        "KEK and DEK are independent 32-byte CSPRNG values with different ids",
    );

    let payloads: [(&str, &[u8]); 3] = [
        ("docx", payload_for("docx")),
        ("xlsx", payload_for("xlsx")),
        ("pptx", payload_for("pptx")),
    ];
    for (kind, payload) in payloads.iter() {
        vault
            .wrap_dek(&dek1.id(), &kek1.id())
            .map_err(|error| error.to_string())?;
        vault
            .protect_artifact(&format!("{kind}-1"), kind, payload, &dek1.id())
            .map_err(|error| error.to_string())?;
    }
    let mut roundtrip = true;
    for (kind, payload) in payloads.iter() {
        let opened = vault
            .open_artifact(&format!("{kind}-1"))
            .map_err(|error| error.to_string())?;
        if opened.as_slice() != *payload {
            roundtrip = false;
        }
    }
    check(
        &mut checks,
        "generation.artifact-roundtrip",
        roundtrip,
        "DOCX, XLSX and PPTX round-trip through DEK1 wrapped by KEK1",
    );

    let mut envelope_v1 = vault
        .seal_recovery(&kek1.id(), passphrase_v1, "recovery-2026-12")
        .map_err(|error| error.to_string())?;
    let envelope_len = unb64(&envelope_v1.ciphertext).map(|bytes| bytes.len()).unwrap_or(0);
    check(
        &mut checks,
        "generation.recovery-envelope",
        envelope_v1.kek_id == kek1.id() && envelope_v1.state == "active" && envelope_len > 0,
        "recovery envelope escrows KEK1 under a passphrase-derived key",
    );

    let expired = vault
        .generate("dek", Some(-1), false)
        .map_err(|error| error.to_string())?;
    secret_material.push(expired.material_bytes().map_err(|error| error.to_string())?);
    expect_refusal(
        &mut checks,
        "generation.expired-key-refused",
        "expired_key",
        || {
            vault
                .protect_artifact("expired-1", "xlsx", b"must not be written", &expired.id())
                .map(|_| ())
        },
        "an expired DEK refuses a new artifact write",
    );

    expect_refusal(
        &mut checks,
        "retirement.refuses-primary-dek",
        "primary_key",
        || vault.retire(&dek1.id()).map(|_| ()),
        "the primary DEK cannot retire before a successor is promoted",
    );

    let before_wrappers: BTreeMap<String, String> = vault
        .wrappings
        .iter()
        .map(|(id, record)| (id.clone(), record.wrapper_sha256.clone()))
        .collect();
    let before_ciphertexts: BTreeMap<String, String> = vault
        .artifacts
        .iter()
        .map(|(id, record)| (id.clone(), record.ciphertext_sha256.clone()))
        .collect();
    let kek2 = vault
        .generate("kek", Some(90), true)
        .map_err(|error| error.to_string())?;
    secret_material.push(kek2.material_bytes().map_err(|error| error.to_string())?);
    expect_refusal(
        &mut checks,
        "retirement.refuses-referenced-kek",
        "referenced_by_wrapping",
        || vault.retire(&kek1.id()).map(|_| ()),
        "KEK1 cannot retire while a wrapped DEK still points at it",
    );
    let wrapped = vault
        .rewrap_all(&kek2.id())
        .map_err(|error| error.to_string())?;
    let after_wrappers: BTreeMap<String, String> = vault
        .wrappings
        .iter()
        .map(|(id, record)| (id.clone(), record.wrapper_sha256.clone()))
        .collect();
    let after_ciphertexts: BTreeMap<String, String> = vault
        .artifacts
        .iter()
        .map(|(id, record)| (id.clone(), record.ciphertext_sha256.clone()))
        .collect();
    let mut keks_match = true;
    for wrapping in vault.wrappings.values() {
        if wrapping.kek_id != kek2.id() {
            keks_match = false;
        }
    }
    let mut all_open = true;
    for (kind, payload) in payloads.iter() {
        match vault.open_artifact(&format!("{kind}-1")) {
            Ok(opened) if opened.as_slice() == *payload => {}
            _ => all_open = false,
        }
    }
    check(
        &mut checks,
        "rotation.kek",
        wrapped as usize == before_wrappers.len()
            && before_wrappers != after_wrappers
            && keks_match
            && all_open,
        format!("{wrapped} DEK wrapping(s) moved from KEK1 to KEK2; all artifacts still open"),
    );
    check(
        &mut checks,
        "rotation.rewrap-is-not-reencrypt",
        before_ciphertexts == after_ciphertexts && before_wrappers != after_wrappers,
        "rewrap changes only the DEK wrapper; artifact ciphertext is untouched",
    );

    let envelope_v2 = vault
        .seal_recovery(&kek2.id(), passphrase_v2, "recovery-2027-03")
        .map_err(|error| error.to_string())?;
    envelope_v1 = vault
        .retire_envelope(&envelope_v1.envelope_id)
        .map_err(|error| error.to_string())?;
    vault.retire(&kek1.id()).map_err(|error| error.to_string())?;
    expect_refusal(
        &mut checks,
        "retirement.kek-unusable",
        "retired_key",
        || {
            vault
                .seal_recovery(&kek1.id(), passphrase_v1, "must-not-work")
                .map(|_| ())
        },
        "a retired KEK cannot be used for a new recovery envelope",
    );
    let kek1_destroyed = vault
        .retired
        .get(&kek1.id())
        .and_then(|row| row.get("material_destroyed"))
        .and_then(Value::as_bool)
        == Some(true);
    let no_wrapper_references_kek1 = vault
        .wrappings
        .values()
        .all(|wrapping| wrapping.kek_id != kek1.id());
    check(
        &mut checks,
        "retirement.kek-zeroized",
        vault.retired.contains_key(&kek1.id())
            && kek1.material_len() == 0
            && kek1_destroyed
            && no_wrapper_references_kek1,
        "KEK1 is retired, its material is zeroized, and no wrapper references it",
    );

    let dek2 = vault
        .generate("dek", Some(90), true)
        .map_err(|error| error.to_string())?;
    secret_material.push(dek2.material_bytes().map_err(|error| error.to_string())?);
    vault
        .wrap_dek(&dek2.id(), &kek2.id())
        .map_err(|error| error.to_string())?;
    vault
        .protect_artifact(
            "xlsx-2",
            "xlsx",
            payload_for("xlsx"),
            &dek2.id(),
        )
        .map_err(|error| error.to_string())?;
    let before_dek_ciphertexts: BTreeMap<String, String> = vault
        .artifacts
        .iter()
        .filter(|(_, record)| record.dek_id == dek1.id())
        .map(|(id, record)| (id.clone(), record.ciphertext_sha256.clone()))
        .collect();
    let before_new_dek_ciphertext = vault
        .artifacts
        .get("xlsx-2")
        .map(|record| record.ciphertext_sha256.clone())
        .unwrap_or_default();
    expect_refusal(
        &mut checks,
        "retirement.refuses-referenced-dek",
        "referenced_by_artifacts",
        || vault.retire(&dek1.id()).map(|_| ()),
        "DEK1 cannot retire before the artifacts are re-encrypted",
    );
    let reencrypted = vault
        .reencrypt_all(&dek2.id())
        .map_err(|error| error.to_string())?;
    let after_dek_ciphertexts: BTreeMap<String, String> = vault
        .artifacts
        .iter()
        .filter(|(id, _)| before_dek_ciphertexts.contains_key(*id))
        .map(|(id, record)| (id.clone(), record.ciphertext_sha256.clone()))
        .collect();
    let all_dek2 = vault
        .artifacts
        .values()
        .all(|record| record.dek_id == dek2.id());
    let mut all_open = true;
    for (kind, payload) in payloads.iter() {
        match vault.open_artifact(&format!("{kind}-1")) {
            Ok(opened) if opened.as_slice() == *payload => {}
            _ => all_open = false,
        }
    }
    check(
        &mut checks,
        "rotation.dek",
        reencrypted as usize == before_dek_ciphertexts.len() && all_dek2 && all_open,
        format!("{reencrypted} artifact(s) moved from DEK1 to DEK2 and still open"),
    );
    let new_dek_unchanged = vault
        .artifacts
        .get("xlsx-2")
        .map(|record| record.ciphertext_sha256 == before_new_dek_ciphertext)
        .unwrap_or(false);
    check(
        &mut checks,
        "rotation.reencrypt-changes-ciphertext",
        before_dek_ciphertexts != after_dek_ciphertexts && new_dek_unchanged,
        "re-encryption changes every rotated artifact's ciphertext and leaves the DEK2 artifact alone",
    );

    vault.retire(&dek1.id()).map_err(|error| error.to_string())?;
    expect_refusal(
        &mut checks,
        "retirement.retired-dek-unusable",
        "retired_key",
        || vault.unwrap_dek_material(&dek1.id()).map(|_| ()),
        "a retired DEK cannot be unwrapped even though its wrapper was removed",
    );
    let dek1_destroyed = vault
        .retired
        .get(&dek1.id())
        .and_then(|row| row.get("material_destroyed"))
        .and_then(Value::as_bool)
        == Some(true);
    check(
        &mut checks,
        "retirement.dek-zeroized",
        vault.retired.contains_key(&dek1.id())
            && dek1.material_len() == 0
            && dek1_destroyed,
        "DEK1 is retired and zeroized; any surviving reference would fail closed",
    );

    let persisted = vault.persisted_state();
    let mut restored = Vault::restore(&persisted)?;
    restored
        .recover(Some(&envelope_v2), passphrase_v2)
        .map_err(|error| error.to_string())?;
    let mut restored_ids: Vec<String> = restored.artifacts.keys().cloned().collect();
    restored_ids.sort();
    let mut recovered_all = true;
    for artifact_id in &restored_ids {
        let kind = match restored.artifacts.get(artifact_id) {
            Some(record) => record.kind.clone(),
            None => {
                recovered_all = false;
                continue;
            }
        };
        let expected = payload_for(&kind);
        match restored.open_artifact(artifact_id) {
            Ok(opened) if opened.as_slice() == expected => {}
            _ => recovered_all = false,
        }
    }
    check(
        &mut checks,
        "recovery.after-restart",
        recovered_all,
        "a keyless restart recovers KEK2 from the envelope and opens every artifact",
    );
    if recovered_all {
        vault.journal.append(
            "recover",
            "ok",
            json!({
                "envelope_id": envelope_v2.envelope_id,
                "kek_id": kek2.id(),
                "environment": "keyless-restart",
            }),
        );
    }

    let mut blank_wrong = Vault::restore(&persisted)?;
    expect_refusal(
        &mut checks,
        "recovery.wrong-passphrase",
        "recovery_authentication_failed",
        || {
            blank_wrong
                .recover(Some(&envelope_v2), b"wrong recovery passphrase")
                .map(|_| ())
        },
        "a wrong recovery passphrase cannot unwrap the KEK",
    );

    let mut tampered_envelope = envelope_v2.clone();
    tampered_envelope.envelope_id =
        uuid_v4().map_err(|error| format!("entropy unavailable: {error}"))?;
    tampered_envelope.ciphertext = flip_b64(&envelope_v2.ciphertext)?;
    let mut blank_tampered = Vault::restore(&persisted)?;
    expect_refusal(
        &mut checks,
        "recovery.tampered-envelope",
        "recovery_authentication_failed",
        || blank_tampered.recover(Some(&tampered_envelope), passphrase_v2).map(|_| ()),
        "a tampered recovery envelope is rejected",
    );

    let mut blank_missing = Vault::restore(&persisted)?;
    expect_refusal(
        &mut checks,
        "recovery.missing-envelope",
        "missing_recovery_envelope",
        || blank_missing.recover(None, passphrase_v2).map(|_| ()),
        "recovery without an envelope refuses instead of using a default key",
    );

    let mut blank_retired = Vault::restore(&persisted)?;
    expect_refusal(
        &mut checks,
        "recovery.retired-envelope",
        "retired_envelope",
        || blank_retired.recover(Some(&envelope_v1), passphrase_v1).map(|_| ()),
        "the pre-rotation recovery envelope is retired and cannot recover KEK1",
    );

    let stored = match vault.artifacts.get("docx-1") {
        Some(record) => record.clone(),
        None => return Err("docx-1 artifact missing".to_string()),
    };
    let mut tampered_artifact = stored.clone();
    tampered_artifact.artifact_id = "docx-tampered".to_string();
    tampered_artifact.ciphertext = flip_b64(&stored.ciphertext)?;
    vault
        .artifacts
        .insert("docx-tampered".to_string(), tampered_artifact);
    expect_refusal(
        &mut checks,
        "tamper.ciphertext",
        "authentication_failed",
        || vault.open_artifact("docx-tampered").map(|_| ()),
        "a one-bit ciphertext change fails AES-GCM authentication",
    );
    let mut moved = stored.clone();
    moved.artifact_id = "xlsx-1".to_string();
    moved.kind = "xlsx".to_string();
    vault.artifacts.insert("xlsx-moved".to_string(), moved);
    expect_refusal(
        &mut checks,
        "tamper.cross-artifact-aad",
        "authentication_failed",
        || vault.open_artifact("xlsx-moved").map(|_| ()),
        "a ciphertext moved to another artifact id fails its AAD binding",
    );
    vault.artifacts.remove("docx-tampered");
    vault.artifacts.remove("xlsx-moved");

    let journal_problems = vault.journal.verify(None);
    check(
        &mut checks,
        "journal.hash-chain",
        journal_problems.is_empty(),
        if journal_problems.is_empty() {
            "hash chain intact".to_string()
        } else {
            journal_problems.join("; ")
        },
    );
    let mut ops = BTreeSet::new();
    for entry in &vault.journal.entries {
        if let Some(op) = entry.get("op").and_then(Value::as_str) {
            ops.insert(op.to_string());
        }
    }
    let missing: Vec<String> = REQUIRED_OPS
        .iter()
        .filter(|op| !ops.contains(**op))
        .map(|op| (*op).to_string())
        .collect();
    let refusal_ops = vault
        .journal
        .entries
        .iter()
        .filter(|entry| {
            entry.get("op").and_then(Value::as_str) == Some("retire")
                && entry.get("result").and_then(Value::as_str) == Some("refused")
        })
        .count();
    check(
        &mut checks,
        "journal.required-operations",
        missing.is_empty() && refusal_ops >= 2,
        if missing.is_empty() {
            "every required operation is present, including at least two refused retirements".to_string()
        } else {
            format!("missing operations: {}", missing.join(", "))
        },
    );

    let all_passed = checks.iter().all(|item| item.status == PASS);
    let mut evidence = json!({
        "schema": SCHEMA,
        "issue": ISSUE,
        "control": "protected Office artifact key lifecycle",
        "measured": true,
        "run_id": uuid_v4().map_err(|error| format!("entropy unavailable: {error}"))?,
        "build": build_value,
        "generated_at": started_iso,
        "method": "scripts/office_key_lifecycle_3721.py --run --write-evidence",
        "crypto": {
            "artifact": "AES-256-GCM",
            "dek_wrap": "AES-256-GCM",
            "recovery_kdf": "scrypt(n=2^14,r=8,p=1)",
            "key_bits": KEY_BYTES * 8,
        },
        "artifact_types": ARTIFACT_TYPES,
        "artifacts": vault.artifact_metadata().map_err(|error| error.to_string())?,
        "keys": vault.key_metadata(),
        "recovery_envelopes": vault.envelopes.iter().map(|envelope| json!({
            "id": envelope.envelope_id,
            "kek_id": envelope.kek_id,
            "label": envelope.label,
            "state": envelope.state,
            "created_at": envelope.created_at,
        })).collect::<Vec<_>>(),
        "operations": vault.journal.entries.clone(),
        "journal": {
            "entries": vault.journal.entries.len(),
            "head": vault.journal.head(),
            "verified": journal_problems.is_empty(),
        },
        "checks": checks.iter().map(Check::to_value).collect::<Vec<_>>(),
        "status": if all_passed { PASS } else { FAIL },
        "evidence_ref": format!("repo:{DEFAULT_EVIDENCE}"),
    });

    let serialized = canonical(&evidence);
    let mut leaked: Vec<String> = Vec::new();
    for material in &secret_material {
        let (hex_value, b64_value) = payload_hex(material);
        for value in [hex_value, b64_value] {
            if serialized.contains(value.as_str()) {
                leaked.push(value);
            }
        }
    }
    let key_names = all_keys(&evidence);
    let secret_key_present = SECRET_FIELD_NAMES.iter().any(|name| key_names.contains(*name));
    check(
        &mut checks,
        "evidence.no-key-material",
        leaked.is_empty() && !secret_key_present,
        if leaked.is_empty() {
            "the evidence transcript contains no KEK/DEK material".to_string()
        } else {
            format!("key material leaked in {} form(s)", leaked.len())
        },
    );
    let all_passed = checks.iter().all(|item| item.status == PASS);
    if let Some(object) = evidence.as_object_mut() {
        object.insert(
            "checks".to_string(),
            Value::Array(checks.iter().map(Check::to_value).collect()),
        );
        object.insert(
            "status".to_string(),
            Value::String(if all_passed { PASS } else { FAIL }.to_string()),
        );
    }
    Ok(DrillResult { evidence, checks, secret_material })
}

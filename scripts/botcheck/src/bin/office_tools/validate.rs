//! Fail-closed validation of the #3721 machine transcript and control record.

use super::core::{
    all_keys, py_repr, Journal, ARTIFACT_TYPES, CONTROL_SCHEMA, FAIL, GAP, ISSUE, PASS,
    REQUIRED_CHECKS, REQUIRED_OPS, SCHEMA, SECRET_FIELD_NAMES,
};
use super::codec::parse_iso;
use super::drill::DrillResult;
use serde_json::Value;
use std::collections::BTreeSet;

static NULL_VALUE: Value = Value::Null;

fn null_or<'a>(value: Option<&'a Value>) -> &'a Value {
    value.unwrap_or(&NULL_VALUE)
}

fn value_is_int(value: Option<&Value>, expected: i64) -> bool {
    match value {
        Some(Value::Number(number)) => {
            if let Some(integer) = number.as_i64() {
                integer == expected
            } else {
                number.as_f64().map(|float| float == expected as f64).unwrap_or(false)
            }
        }
        _ => false,
    }
}

fn is_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn is_uuid_shape(value: &str) -> bool {
    value.len() == 36
        && value.bytes().all(|byte| byte == b'-' || byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn non_empty_string(value: Option<&Value>) -> bool {
    match value.and_then(Value::as_str) {
        Some(text) => !text.trim().is_empty(),
        None => false,
    }
}

fn get_or_null<'a>(value: &'a Value, key: &str) -> &'a Value {
    match value.get(key) {
        Some(item) => item,
        None => &NULL_VALUE,
    }
}

fn evidence_shape(data: &Value) -> (Vec<String>, Vec<String>) {
    let mut gaps = Vec::new();
    let mut fails = Vec::new();
    let object = match data.as_object() {
        Some(object) => object,
        None => return (vec!["evidence must be a JSON object".to_string()], fails),
    };

    if object.get("schema").and_then(Value::as_str) != Some(SCHEMA) {
        gaps.push(format!("schema must be '{SCHEMA}'"));
    }
    if !value_is_int(object.get("issue"), ISSUE) {
        gaps.push(format!("issue must be {ISSUE}"));
    }
    if object.get("measured") != Some(&Value::Bool(true)) {
        gaps.push("measured must be true".to_string());
    }
    if !non_empty_string(object.get("control")) {
        gaps.push("control must name the protected artifact lifecycle".to_string());
    }
    let run_ok = object
        .get("run_id")
        .and_then(Value::as_str)
        .map(is_uuid_shape)
        .unwrap_or(false);
    if !run_ok {
        gaps.push("run_id must be a UUID".to_string());
    }
    let generated_ok = object
        .get("generated_at")
        .and_then(Value::as_str)
        .map(|value| parse_iso(value).is_ok())
        .unwrap_or(false);
    if !generated_ok {
        gaps.push("generated_at must be an ISO-8601 UTC timestamp".to_string());
    }

    match object.get("build") {
        Some(Value::Object(build)) => {
            let revision = build.get("revision").and_then(Value::as_str);
            if revision.map(|text| text.trim().is_empty() || text == "unknown").unwrap_or(true) {
                gaps.push("build.revision must name the evaluated build".to_string());
            }
            if build.get("dirty") != Some(&Value::Bool(false)) {
                gaps.push("build.dirty must be false".to_string());
            }
        }
        _ => gaps.push("build must be an object".to_string()),
    }
    if object.get("status").and_then(Value::as_str) != Some(PASS) {
        let status = null_or(object.get("status"));
        fails.push(format!("status is {}, not 'pass'", py_repr(status)));
    }

    match object.get("artifacts").and_then(Value::as_array) {
        Some(artifacts) if !artifacts.is_empty() => {
            let mut kinds = BTreeSet::new();
            for item in artifacts {
                if let Some(kind) = item.get("kind").and_then(Value::as_str) {
                    kinds.insert(kind.to_string());
                }
            }
            if !ARTIFACT_TYPES.iter().all(|kind| kinds.contains(*kind)) {
                gaps.push("artifacts must cover DOCX, XLSX and PPTX".to_string());
            }
            for item in artifacts {
                let item_object = match item.as_object() {
                    Some(item_object) => item_object,
                    None => {
                        gaps.push("artifact entries must be objects".to_string());
                        continue;
                    }
                };
                for field in ["id", "kind", "dek_id", "plaintext_sha256", "ciphertext_sha256"] {
                    let ok = item_object
                        .get(field)
                        .and_then(Value::as_str)
                        .map(|text| !text.is_empty())
                        .unwrap_or(false);
                    if !ok {
                        gaps.push(format!("artifact missing {field}"));
                    }
                }
                for field in ["plaintext_sha256", "ciphertext_sha256"] {
                    let digest = item_object
                        .get(field)
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if !is_sha256(digest) {
                        gaps.push(format!("artifact {field} is not a SHA-256 digest"));
                    }
                }
            }
        }
        _ => gaps.push("artifacts must be a non-empty list".to_string()),
    }

    match object.get("keys").and_then(Value::as_array) {
        Some(keys) if !keys.is_empty() => {
            let mut purposes = BTreeSet::new();
            let mut has_retired = false;
            for item in keys {
                if let Some(item_object) = item.as_object() {
                    if let Some(purpose) = item_object.get("purpose").and_then(Value::as_str) {
                        purposes.insert(purpose.to_string());
                    }
                    if item_object.get("state").and_then(Value::as_str) == Some("retired") {
                        has_retired = true;
                    }
                }
            }
            if !purposes.contains("kek") || !purposes.contains("dek") {
                gaps.push("keys must include KEK and DEK metadata".to_string());
            }
            if !has_retired {
                gaps.push("keys must record the retired key tombstones".to_string());
            }
            for item in keys {
                let item_object = match item.as_object() {
                    Some(item_object) => item_object,
                    None => continue,
                };
                if item_object.get("state").and_then(Value::as_str) == Some("retired")
                    && item_object.get("material_destroyed") != Some(&Value::Bool(true))
                {
                    gaps.push("every retired key must record material_destroyed=true".to_string());
                }
            }
        }
        _ => gaps.push("keys must describe generated and retired keys".to_string()),
    }

    let journal = get_or_null(data, "journal");
    match object.get("operations").and_then(Value::as_array) {
        Some(operations) if !operations.is_empty() => {
            let verifier = Journal::new("1970-01-01T00:00:00Z");
            for problem in verifier.verify(Some(operations)) {
                gaps.push(format!("journal: {problem}"));
            }
            let mut ops = BTreeSet::new();
            for entry in operations {
                if let Some(op) = entry.get("op").and_then(Value::as_str) {
                    ops.insert(op.to_string());
                }
            }
            let missing: Vec<&str> = REQUIRED_OPS
                .iter()
                .filter(|op| !ops.contains(**op))
                .copied()
                .collect();
            if !missing.is_empty() {
                gaps.push(format!("operations missing: {}", missing.join(", ")));
            }
            let refused = operations
                .iter()
                .filter(|entry| {
                    entry.get("op").and_then(Value::as_str) == Some("retire")
                        && entry.get("result").and_then(Value::as_str) == Some("refused")
                })
                .count();
            if refused < 2 {
                gaps.push("operations must record at least two refused retirements".to_string());
            }
            match journal.as_object() {
                Some(journal_object) => {
                    let entries_ok = match journal_object.get("entries") {
                        Some(Value::Number(number)) => number
                            .as_i64()
                            .map(|value| value == operations.len() as i64)
                            .unwrap_or_else(|| {
                                number
                                    .as_f64()
                                    .map(|value| value == operations.len() as f64)
                                    .unwrap_or(false)
                            }),
                        _ => false,
                    };
                    if !entries_ok {
                        gaps.push("journal.entries must match the operation count".to_string());
                    }
                    let head = operations
                        .last()
                        .and_then(|entry| entry.get("digest"))
                        .cloned()
                        .unwrap_or(Value::Null);
                    if get_or_null(journal, "head") != &head {
                        gaps.push("journal.head must be the last operation digest".to_string());
                    }
                    if journal_object.get("verified") != Some(&Value::Bool(true)) {
                        gaps.push("journal.verified must be true".to_string());
                    }
                }
                None => gaps.push("journal must be an object".to_string()),
            }
        }
        _ => gaps.push("operations must contain the executed journal".to_string()),
    }

    match object.get("checks").and_then(Value::as_array) {
        Some(checks) if !checks.is_empty() => {
            let mut ids = BTreeSet::new();
            for item in checks {
                if let Some(id) = item.get("id").and_then(Value::as_str) {
                    ids.insert(id.to_string());
                }
            }
            let missing: Vec<&str> = REQUIRED_CHECKS
                .iter()
                .filter(|id| !ids.contains(**id))
                .copied()
                .collect();
            if !missing.is_empty() {
                gaps.push(format!("checks missing: {}", missing.join(", ")));
            }
            for item in checks {
                if !item.is_object() {
                    continue;
                }
                if item.get("status").and_then(Value::as_str) != Some(PASS) {
                    let id = match item.get("id") {
                        Some(Value::String(text)) => text.to_string(),
                        Some(other) => other.to_string(),
                        None => "None".to_string(),
                    };
                    let status = null_or(item.get("status"));
                    fails.push(format!("check {id} is {}", py_repr(status)));
                }
            }
        }
        _ => gaps.push("checks must contain the drill results".to_string()),
    }

    let ref_ok = object
        .get("evidence_ref")
        .and_then(Value::as_str)
        .map(|value| {
            value.starts_with("private:")
                || value.starts_with("restricted:")
                || value.starts_with("repo:")
        })
        .unwrap_or(false);
    if !ref_ok {
        gaps.push("evidence_ref must start with private:, restricted: or repo:".to_string());
    }

    let keys = all_keys(data);
    let mut sorted_keys: Vec<String> = keys.into_iter().collect();
    sorted_keys.sort();
    for key in sorted_keys {
        if SECRET_FIELD_NAMES.contains(&key.as_str()) {
            gaps.push(format!("evidence must not contain a '{key}' field"));
        }
    }
    (gaps, fails)
}

pub fn validate_evidence(
    data: &Value,
    build: Option<&Value>,
    drill: Option<&DrillResult>,
) -> (String, String) {
    let (mut gaps, fails) = evidence_shape(data);
    if let (Some(data_object), Some(build)) = (data.as_object(), build) {
        let empty = Value::Object(serde_json::Map::new());
        let declared = match data_object.get("build") {
            Some(value) if value.is_object() => value,
            _ => &empty,
        };
        let build_revision = build.get("revision").and_then(Value::as_str);
        match build_revision {
            None | Some("") | Some("unknown") => {
                gaps.push("this checkout has no usable git revision".to_string());
            }
            Some(revision) => {
                let declared_revision = declared.get("revision").and_then(Value::as_str);
                if declared_revision != Some(revision) {
                    gaps.push(format!(
                        "record build {} != evaluated build {}",
                        py_repr(null_or(declared.get("revision"))),
                        py_repr(null_or(build.get("revision")))
                    ));
                }
            }
        }
        if let Some(drill) = drill {
            let current = &drill.evidence;
            let checks_len = data_object
                .get("checks")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0);
            if data_object.get("run_id") != current.get("run_id") {
                gaps.push("record is from another drill run; re-run with --write-evidence".to_string());
            }
            let recorded_head = data_object
                .get("journal")
                .and_then(Value::as_object)
                .and_then(|journal| journal.get("head"));
            let current_head = current
                .get("journal")
                .and_then(Value::as_object)
                .and_then(|journal| journal.get("head"));
            if recorded_head != current_head {
                gaps.push("record journal head does not match this drill".to_string());
            }
            let current_checks_len = current
                .get("checks")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0);
            if checks_len != current_checks_len {
                gaps.push("record check count does not match this drill".to_string());
            }
        }
    }
    if !fails.is_empty() {
        return (FAIL.to_string(), fails.join("; "));
    }
    if !gaps.is_empty() {
        return (GAP.to_string(), gaps.join("; "));
    }
    (
        PASS.to_string(),
        "machine transcript is complete and self-consistent".to_string(),
    )
}

pub fn validate_control(
    data: &Value,
    build: Option<&Value>,
    evidence: Option<&Value>,
) -> (String, String) {
    let mut gaps = Vec::new();
    let mut fails = Vec::new();
    let object = match data.as_object() {
        Some(object) => object,
        None => return (GAP.to_string(), "control record must be a JSON object".to_string()),
    };
    if object.get("schema").and_then(Value::as_str) != Some(CONTROL_SCHEMA) {
        gaps.push(format!("schema must be '{CONTROL_SCHEMA}'"));
    }
    if !value_is_int(object.get("issue"), ISSUE) {
        gaps.push(format!("issue must be {ISSUE}"));
    }
    if !non_empty_string(object.get("control")) {
        gaps.push("control must name the control".to_string());
    }
    if !non_empty_string(object.get("owner")) {
        gaps.push("owner must name the accountable reviewer".to_string());
    }
    let method_ok = object
        .get("method")
        .and_then(Value::as_str)
        .map(|method| method.contains("office_key_lifecycle_3721"))
        .unwrap_or(false);
    if !method_ok {
        gaps.push("method must name scripts/office_key_lifecycle_3721.py".to_string());
    }
    let reviewed_ok = object
        .get("reviewed_at")
        .and_then(Value::as_str)
        .map(|value| parse_iso(value).is_ok())
        .unwrap_or(false);
    if !reviewed_ok {
        gaps.push("reviewed_at must be an ISO-8601 UTC timestamp".to_string());
    }
    if object.get("status").and_then(Value::as_str) != Some("pass") {
        gaps.push("status must be pass".to_string());
    }
    let ref_ok = object
        .get("evidence_ref")
        .and_then(Value::as_str)
        .map(|value| value.starts_with("private:") || value.starts_with("restricted:"))
        .unwrap_or(false);
    if !ref_ok {
        gaps.push("control evidence_ref must start with private: or restricted:".to_string());
    }
    match object.get("build") {
        Some(Value::Object(control_build)) => {
            let revision = control_build.get("revision").and_then(Value::as_str);
            if revision.map(|text| text.is_empty() || text == "unknown").unwrap_or(true) {
                gaps.push("build.revision must name the evaluated build".to_string());
            } else if let Some(revision) = revision {
                if let Some(evaluated) = build.and_then(|value| value.get("revision")).and_then(Value::as_str) {
                    if !["", "unknown"].contains(&evaluated) && revision != evaluated {
                        gaps.push(format!(
                            "control build {} != evaluated build {}",
                            py_repr(null_or(control_build.get("revision"))),
                            py_repr(null_or(build.and_then(|value| value.get("revision"))))
                        ));
                    }
                }
            }
            if control_build.get("dirty") != Some(&Value::Bool(false)) {
                gaps.push("control build.dirty must be false".to_string());
            }
        }
        _ => gaps.push("build must be an object".to_string()),
    }

    let drill_digest = object.get("drill_digest").and_then(Value::as_str);
    let expected: Option<Value> = evidence
        .and_then(|value| value.get("journal"))
        .and_then(Value::as_object)
        .and_then(|journal| journal.get("head"))
        .filter(|head| !head.is_null())
        .cloned();
    match drill_digest {
        Some(digest) if is_sha256(digest) => match expected {
            Some(expected_value) => {
                if Value::String(digest.to_string()) != expected_value {
                    fails.push("drill_digest does not match the machine transcript".to_string());
                }
            }
            None => gaps.push("drill_digest cannot be checked without a machine transcript".to_string()),
        },
        _ => gaps.push("drill_digest must bind the machine transcript's journal head".to_string()),
    }
    if !fails.is_empty() {
        return (FAIL.to_string(), fails.join("; "));
    }
    if !gaps.is_empty() {
        return (GAP.to_string(), gaps.join("; "));
    }
    (
        PASS.to_string(),
        "reviewed control record binds this drill on this build".to_string(),
    )
}

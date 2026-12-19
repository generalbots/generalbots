//! Record model, structural parsing and cross-asset validation helpers for #4166.

use super::checks::{check_keys_are_exact, check_semantics, parse_check, Check};
use super::constants::{
    is_hex40, is_hex64, is_release_tag, version_from_tag, ASSET_KEYS, CHECKS, EXPECTED_KEYS,
    RECORD_KEYS, RUN_KEYS, SCHEMA,
};
use super::packaging::Packaging;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Complete,
    Partial,
    Failed,
    Invalid,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Complete => "complete",
            Outcome::Partial => "partial",
            Outcome::Failed => "failed",
            Outcome::Invalid => "invalid",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Selection {
    pub channel: String,
    pub release_tag: String,
    pub source_commit: String,
    pub build_run_id: String,
    pub asset_name: String,
    pub asset_sha256: String,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub outcome: Outcome,
    pub errors: Vec<String>,
    pub lines: Vec<String>,
    pub verified_claims: Vec<String>,
    pub asset_lines: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct RunInfo {
    pub(crate) workflow: String,
    pub(crate) run_id: String,
    pub(crate) conclusion: String,
    pub(crate) job: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ExpectedAsset {
    pub(crate) platform: String,
    pub(crate) architecture: String,
    pub(crate) required: bool,
}

#[derive(Clone, Debug)]
pub struct AssetInfo {
    pub(crate) name: String,
    pub(crate) produced: bool,
    pub(crate) sha256: Option<String>,
    pub(crate) checks: BTreeMap<String, Check>,
}

pub fn load_json(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: invalid JSON: {error}", path.display()))
}

pub(crate) fn check_unknown_keys(
    map: &serde_json::Map<String, Value>,
    allowed: &[&str],
    where_: &str,
    errors: &mut Vec<String>,
) {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            errors.push(format!("{where_}: unknown field `{key}`"));
        }
    }
}

pub(crate) fn req_str(
    map: &serde_json::Map<String, Value>,
    key: &str,
    where_: &str,
    errors: &mut Vec<String>,
) -> Option<String> {
    match map.get(key) {
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.clone()),
        Some(Value::String(_)) => {
            errors.push(format!("{where_}.{key}: must be non-empty"));
            None
        }
        Some(_) => {
            errors.push(format!("{where_}.{key}: must be a non-empty string"));
            None
        }
        None => {
            errors.push(format!("{where_}.{key}: missing required field"));
            None
        }
    }
}

fn optional_reason(
    map: &serde_json::Map<String, Value>,
    key: &str,
    where_: &str,
    errors: &mut Vec<String>,
) -> Option<String> {
    match map.get(key) {
        None | Some(Value::Null) => None,
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.clone()),
        Some(Value::String(_)) => {
            errors.push(format!("{where_}.{key}: must be non-empty when present"));
            None
        }
        Some(_) => {
            errors.push(format!("{where_}.{key}: must be a string when present"));
            None
        }
    }
}

pub(crate) fn validate_run(
    value: Option<&Value>,
    where_: &str,
    errors: &mut Vec<String>,
) -> Option<RunInfo> {
    let map = match value.and_then(Value::as_object) {
        Some(map) => map,
        None => {
            errors.push(format!("{where_}: must be an object"));
            return None;
        }
    };
    check_unknown_keys(map, &RUN_KEYS, where_, errors);
    let workflow = req_str(map, "workflow", where_, errors).unwrap_or_default();
    let run_id = req_str(map, "run_id", where_, errors).unwrap_or_default();
    let run_attempt = req_str(map, "run_attempt", where_, errors).unwrap_or_default();
    if !run_id.is_empty() && !run_id.bytes().all(|byte| byte.is_ascii_digit()) {
        errors.push(format!("{where_}.run_id: `{run_id}` must contain digits only"));
    }
    if !run_attempt.is_empty() && !run_attempt.bytes().all(|byte| byte.is_ascii_digit()) {
        errors.push(format!(
            "{where_}.run_attempt: `{run_attempt}` must contain digits only"
        ));
    }
    let conclusion = req_str(map, "conclusion", where_, errors).unwrap_or_default();
    if !conclusion.is_empty() && !super::constants::is_conclusion(&conclusion) {
        errors.push(format!(
            "{where_}.conclusion: `{conclusion}` is not a documented run conclusion"
        ));
    }
    let job = optional_reason(map, "job", where_, errors);
    Some(RunInfo {
        workflow,
        run_id,
        conclusion,
        job,
    })
}

pub fn run_display(run: Option<&RunInfo>) -> String {
    match run {
        Some(info) => {
            let job = info
                .job
                .as_deref()
                .map(|value| format!("#{value}"))
                .unwrap_or_default();
            format!(
                "{}@{}{}:{}",
                info.workflow, info.run_id, job, info.conclusion
            )
        }
        None => "null".to_string(),
    }
}

pub fn validate_expected_assets(
    value: Option<&Value>,
    channel: &str,
    version: &str,
    packaging: &Packaging,
    errors: &mut Vec<String>,
) -> BTreeMap<String, ExpectedAsset> {
    let mut expected = BTreeMap::new();
    let items = match value.and_then(Value::as_array) {
        Some(items) if !items.is_empty() => items,
        Some(_) => {
            errors.push("expected_assets: at least one expected asset is required".to_string());
            return expected;
        }
        None => {
            errors.push("expected_assets: must be a non-empty array".to_string());
            return expected;
        }
    };
    for (index, item) in items.iter().enumerate() {
        let where_ = format!("expected_assets[{index}]");
        let map = match item.as_object() {
            Some(map) => map,
            None => {
                errors.push(format!("{where_}: must be an object"));
                continue;
            }
        };
        check_unknown_keys(map, &EXPECTED_KEYS, &where_, errors);
        let name = req_str(map, "name", &where_, errors).unwrap_or_default();
        let platform = req_str(map, "platform", &where_, errors).unwrap_or_default();
        let architecture = req_str(map, "architecture", &where_, errors).unwrap_or_default();
        let required = match map.get("required") {
            Some(Value::Bool(value)) => *value,
            _ => {
                errors.push(format!("{where_}.required: must be a boolean"));
                false
            }
        };
        let _ = optional_reason(map, "reason", &where_, errors);
        if !name.is_empty() {
            if !channel.is_empty() && channel != "other" {
                let declared = if channel == "mobile" {
                    packaging.mobile_declares(&name, version)
                } else {
                    packaging.product_declares(&name, version)
                        || packaging.mobile_declares(&name, version)
                };
                if !declared {
                    errors.push(format!(
                        "{where_}.name: `{name}` is not declared by packaging for channel `{channel}`"
                    ));
                }
            }
            if expected.contains_key(&name) {
                errors.push(format!("{where_}.name: duplicate expected asset `{name}`"));
            } else {
                expected.insert(
                    name.clone(),
                    ExpectedAsset {
                        platform,
                        architecture,
                        required,
                    },
                );
            }
        }
    }
    expected
}

pub fn validate_assets(
    value: Option<&Value>,
    channel: &str,
    version: &str,
    packaging: &Packaging,
    expected: &BTreeMap<String, ExpectedAsset>,
    errors: &mut Vec<String>,
) -> (BTreeMap<String, AssetInfo>, bool, bool) {
    let mut assets: BTreeMap<String, AssetInfo> = BTreeMap::new();
    let mut failed = false;
    let mut partial = false;
    let items = match value.and_then(Value::as_array) {
        Some(items) if !items.is_empty() => items,
        Some(_) => {
            errors.push("assets: at least one asset entry is required".to_string());
            return (assets, failed, partial);
        }
        None => {
            errors.push("assets: must be a non-empty array".to_string());
            return (assets, failed, partial);
        }
    };
    for (index, item) in items.iter().enumerate() {
        let where_ = format!("assets[{index}]");
        let map = match item.as_object() {
            Some(map) => map,
            None => {
                errors.push(format!("{where_}: must be an object"));
                continue;
            }
        };
        check_unknown_keys(map, &ASSET_KEYS, &where_, errors);
        let name = req_str(map, "name", &where_, errors).unwrap_or_default();
        let platform = req_str(map, "platform", &where_, errors).unwrap_or_default();
        let architecture = req_str(map, "architecture", &where_, errors).unwrap_or_default();
        let produced = match map.get("produced") {
            Some(Value::Bool(value)) => *value,
            _ => {
                errors.push(format!("{where_}.produced: must be a boolean"));
                false
            }
        };
        let sha256 = match map.get("sha256") {
            Some(Value::Null) => None,
            Some(Value::String(text)) if is_hex64(text) => Some(text.clone()),
            Some(Value::String(text)) => {
                errors.push(format!(
                    "{where_}.sha256: `{text}` must be 64 lowercase hex characters"
                ));
                None
            }
            Some(_) => {
                errors.push(format!("{where_}.sha256: must be 64 hex characters or null"));
                None
            }
            None => {
                errors.push(format!("{where_}.sha256: missing required field"));
                None
            }
        };
        if produced && sha256.is_none() {
            errors.push(format!(
                "{where_}.sha256: produced asset `{name}` requires a 64-character digest"
            ));
        }
        if !produced && sha256.is_some() {
            errors.push(format!(
                "{where_}.sha256: unproduced asset `{name}` must use null"
            ));
        }
        let expected_entry = if name.is_empty() {
            None
        } else {
            match expected.get(&name) {
                Some(entry) => {
                    if entry.platform != platform || entry.architecture != architecture {
                        errors.push(format!(
                            "asset `{name}`: platform/architecture `{platform}/{architecture}` does not match expected `{}/{}`",
                            entry.platform, entry.architecture
                        ));
                    }
                    Some(entry)
                }
                None => {
                    errors.push(format!(
                        "asset `{name}`: is not declared in expected_assets"
                    ));
                    None
                }
            }
        };
        let checks_map = match map.get("checks").and_then(Value::as_object) {
            Some(checks) => checks,
            None => {
                errors.push(format!("{where_}.checks: must be an object"));
                continue;
            }
        };
        check_unknown_keys(checks_map, &CHECKS, &format!("{where_}.checks"), errors);
        if !check_keys_are_exact(checks_map) {
            errors.push(format!(
                "{where_}.checks: all six independent checks are required"
            ));
        }
        let mut checks: BTreeMap<String, Check> = BTreeMap::new();
        for check_name in CHECKS {
            if let Some(check_value) = checks_map.get(check_name) {
                let check_where = format!("{where_}.checks.{check_name}");
                if let Some(check) = parse_check(check_value, &check_where, errors) {
                    checks.insert(check_name.to_string(), check);
                }
            }
        }
        let required = expected_entry.map(|entry| entry.required).unwrap_or(true);
        let (asset_failed, asset_partial) = check_semantics(
            &name,
            channel,
            version,
            produced,
            required,
            packaging,
            &checks,
            errors,
        );
        failed = failed || asset_failed;
        partial = partial || asset_partial;
        if !name.is_empty() && !assets.contains_key(&name) {
            assets.insert(
                name.clone(),
                AssetInfo {
                    name,
                    produced,
                    sha256,
                    checks,
                },
            );
        } else if !name.is_empty() {
            errors.push(format!("asset `{name}`: duplicate asset entry"));
        }
    }
    for (name, expected_entry) in expected {
        if !assets.contains_key(name) {
            if expected_entry.required {
                errors.push(format!(
                    "expected required asset `{name}` is missing from assets"
                ));
            } else {
                errors.push(format!(
                    "expected optional asset `{name}` must be recorded as produced=false with out_of_scope reason"
                ));
            }
            partial = true;
        }
    }
    (assets, failed, partial)
}


//! Per-asset, per-check state rules for #4166 release evidence.

use super::constants::{safe_reference, CHECKS};
use super::packaging::Packaging;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Check {
    pub(crate) state: String,
    pub(crate) reason: String,
    pub(crate) reference: Option<String>,
}

impl Check {
    pub fn state(&self) -> &str {
        self.state.as_str()
    }
}

pub fn parse_check(
    value: &Value,
    where_: &str,
    errors: &mut Vec<String>,
) -> Option<Check> {
    let map = match value.as_object() {
        Some(map) => map,
        None => {
            errors.push(format!("{where_}: must be an object"));
            return None;
        }
    };
    for key in map.keys() {
        if !super::constants::CHECK_KEYS.contains(&key.as_str()) {
            errors.push(format!("{where_}: unknown field `{key}`"));
        }
    }
    let state = match map.get("state").and_then(Value::as_str) {
        Some(value) if super::constants::is_state(value) => value.to_string(),
        Some(value) => {
            errors.push(format!("{where_}.state: `{value}` is not a documented evidence state"));
            return None;
        }
        None => {
            errors.push(format!("{where_}.state: missing required field"));
            return None;
        }
    };
    let reason = match map.get("reason").and_then(Value::as_str) {
        Some(value) if !value.trim().is_empty() => value.to_string(),
        Some(_) => {
            errors.push(format!("{where_}.reason: must be non-empty"));
            String::new()
        }
        None => {
            errors.push(format!("{where_}.reason: missing required field"));
            String::new()
        }
    };
    let reference = match map.get("reference") {
        Some(Value::Null) => None,
        Some(Value::String(text)) if safe_reference(text) => Some(text.clone()),
        Some(Value::String(text)) => {
            errors.push(format!(
                "{where_}.reference: `{text}` must be sanitized metadata without whitespace, control characters or `@`"
            ));
            None
        }
        Some(_) => {
            errors.push(format!("{where_}.reference: must be a sanitized string or null"));
            None
        }
        None => {
            errors.push(format!("{where_}.reference: missing required field"));
            None
        }
    };
    if state == "verified" && reference.is_none() {
        errors.push(format!(
            "{where_}: verified state requires a non-null evidence reference"
        ));
    }
    Some(Check {
        state,
        reason,
        reference,
    })
}

fn reference_is_checksum(reference: &str, channel: &str) -> bool {
    if channel == "mobile" {
        reference == "SHA256SUMS-mobile" || reference.starts_with("SHA256SUMS-mobile")
    } else {
        reference == "SHA256SUMS"
            || reference == "MANIFEST.json"
            || (reference.starts_with("SHA256SUMS-") && !reference.starts_with("SHA256SUMS-mobile"))
    }
}

fn verified_reference_error(
    asset_name: &str,
    channel: &str,
    version: &str,
    packaging: &Packaging,
    check_name: &str,
    check: &Check,
) -> Option<String> {
    let reference = match &check.reference {
        Some(value) => value.as_str(),
        None => return None,
    };
    match check_name {
        "checksum" => {
            if !reference_is_checksum(reference, channel) {
                Some(format!(
                    "asset `{asset_name}` checksum: verified checksum must reference SHA256SUMS or MANIFEST.json, not `{reference}`"
                ))
            } else {
                None
            }
        }
        "tested_build" => {
            if channel == "mobile" {
                Some(format!(
                    "asset `{asset_name}` tested_build: mobile pre-release has no product TESTED.json record"
                ))
            } else if !packaging.is_tested_asset(asset_name, version) {
                Some(format!(
                    "asset `{asset_name}` tested_build: verified is not allowed; TESTED.json covers only the first-run Linux installer and its stable alias"
                ))
            } else if reference != "TESTED.json" {
                Some(format!(
                    "asset `{asset_name}` tested_build: verified must reference TESTED.json, not `{reference}`"
                ))
            } else {
                None
            }
        }
        "artifact_signature" => {
            if channel == "mobile" {
                Some(format!(
                    "asset `{asset_name}` artifact_signature: mobile pre-release has no product cosign bundle"
                ))
            } else if !reference.ends_with(".bundle") || !reference.contains(asset_name) {
                Some(format!(
                    "asset `{asset_name}` artifact_signature: verified must reference this asset's .bundle for this digest, not sibling evidence `{reference}`"
                ))
            } else {
                None
            }
        }
        "provenance" => {
            if channel == "mobile" {
                Some(format!(
                    "asset `{asset_name}` provenance: mobile pre-release has no product SLSA provenance"
                ))
            } else if reference.ends_with("provenance.json") && !reference.ends_with("provenance.slsa.json") {
                Some(format!(
                    "asset `{asset_name}` provenance: build-stage provenance.json has no per-asset statement; verified provenance requires verification-stage provenance.slsa.json"
                ))
            } else if !reference.ends_with("provenance.slsa.json") {
                Some(format!(
                    "asset `{asset_name}` provenance: verified must reference verification-stage provenance.slsa.json, not `{reference}`"
                ))
            } else {
                None
            }
        }
        "sbom" => {
            if channel == "mobile" {
                Some(format!(
                    "asset `{asset_name}` sbom: mobile pre-release has no product SBOM verification"
                ))
            } else if reference.ends_with("sbom.cyclonedx.json") {
                Some(format!(
                    "asset `{asset_name}` sbom: build-stage sbom.cyclonedx.json has no per-file cosign bundle; verify its checksum through SHA256SUMS and use verification-stage sbom-source.cdx.json"
                ))
            } else if !reference.ends_with("sbom-source.cdx.json") {
                Some(format!(
                    "asset `{asset_name}` sbom: verified must reference verification-stage sbom-source.cdx.json, not `{reference}`"
                ))
            } else {
                None
            }
        }
        "native_platform_signing" => {
            let lower = check.reason.to_ascii_lowercase();
            if lower.contains("no ") && lower.contains("signature is applied") {
                Some(format!(
                    "asset `{asset_name}` native_platform_signing: reason denies an OS signature but state claims verified"
                ))
            } else {
                None
            }
        }
        _ => None,
    }
}

pub fn check_semantics(
    asset_name: &str,
    channel: &str,
    version: &str,
    produced: bool,
    required: bool,
    packaging: &Packaging,
    checks: &BTreeMap<String, Check>,
    errors: &mut Vec<String>,
) -> (bool, bool) {
    let mut failed = false;
    let mut partial = false;
    if !produced {
        for (name, check) in checks {
            if check.state == "verified" {
                errors.push(format!(
                    "asset `{asset_name}` {name}: unproduced asset cannot claim verified evidence"
                ));
            }
            if check.state == "failed" {
                failed = true;
            }
        }
        let checksum = checks.get("checksum").map(Check::state).unwrap_or("missing");
        if required {
            if checksum == "out_of_scope" {
                errors.push(format!(
                    "required expected output `{asset_name}` cannot be out_of_scope; record unavailable, pending or failed from the actual job result"
                ));
            }
            if checksum == "unavailable" || checksum == "pending" || checksum == "failed" {
                partial = true;
            }
        } else {
            if checksum != "out_of_scope" {
                errors.push(format!(
                    "optional absent output `{asset_name}` must be recorded as out_of_scope with a product policy reason; expected output missing uses unavailable, pending or failed"
                ));
            }
            for (name, check) in checks {
                if check.state != "out_of_scope" && check.state != "failed" {
                    errors.push(format!(
                        "optional absent output `{asset_name}` {name}: state `{}` must be out_of_scope when absent by product policy",
                        check.state
                    ));
                }
            }
        }
        return (failed, partial);
    }
    for (name, check) in checks {
        if check.state == "failed" {
            failed = true;
        }
        if check.state == "verified" {
            if let Some(message) =
                verified_reference_error(asset_name, channel, version, packaging, name, check)
            {
                errors.push(message);
            }
        }
    }
    let state = |name: &str| checks.get(name).map(Check::state).unwrap_or("missing");
    if state("checksum") != "verified" {
        partial = true;
    }
    if channel == "mobile" {
        for name in ["tested_build", "artifact_signature", "provenance", "sbom"] {
            match state(name) {
                "pending" => partial = true,
                "unavailable" | "out_of_scope" | "verified" | "failed" => {}
                _ => partial = true,
            }
        }
        match state("native_platform_signing") {
            "pending" => partial = true,
            "failed" => failed = true,
            _ => {}
        }
        return (failed, partial);
    }
    if packaging.is_tested_asset(asset_name, version) {
        if state("tested_build") != "verified" {
            partial = true;
            if state("tested_build") == "out_of_scope" {
                errors.push(format!(
                    "asset `{asset_name}` tested_build: TESTED.json covers this first-run installer and its stable alias, so out_of_scope is not allowed"
                ));
            }
        }
    } else if state("tested_build") == "verified" {
        // The specific reference error was recorded above.
        partial = true;
    } else if state("tested_build") == "pending" {
        partial = true;
    }
    for name in ["artifact_signature", "provenance", "sbom"] {
        if state(name) != "verified" {
            partial = true;
        }
    }
    match state("native_platform_signing") {
        "pending" => partial = true,
        "failed" => failed = true,
        _ => {}
    }
    (failed, partial)
}

pub fn check_keys_are_exact(checks: &Map<String, Value>) -> bool {
    CHECKS.iter().all(|name| checks.contains_key(*name))
}

//! Packaging, schema and operator-guide declaration checks for #4166.

use super::constants::{
    CHANNELS, CHECKS, EXAMPLE_PATH, FIXTURE_OUTPUT_PATH, FIXTURES_DIR, MOBILE_WORKFLOW,
    OPERATOR_GUIDE, PROVENANCE_WORKFLOW, RECORD_KEYS, RELEASE_WORKFLOW, SCHEMA, SCHEMA_PATH,
    SECURITY_AUDITING, SECURITY_POLICY, STATES,
};
use serde_json::Value;
use std::fs;
use std::path::Path;

#[derive(Clone, Debug)]
pub struct Packaging {
    product_patterns: Vec<String>,
    mobile_patterns: Vec<String>,
    tested_template: String,
    tested_alias: String,
}

impl Packaging {
    pub fn is_tested_asset(&self, name: &str, version: &str) -> bool {
        let versioned = self.tested_template.replace("${VERSION}", version);
        name == versioned.as_str() || name == self.tested_alias.as_str()
    }

    pub fn product_declares(&self, name: &str, version: &str) -> bool {
        self.product_patterns.iter().any(|pattern| {
            let expanded = pattern.replace("${VERSION}", version);
            super::constants::wildcard_match(&expanded, name)
        })
    }

    pub fn mobile_declares(&self, name: &str, version: &str) -> bool {
        self.mobile_patterns.iter().any(|pattern| {
            let expanded = pattern.replace("${VERSION}", version);
            super::constants::wildcard_match(&expanded, name)
        })
    }
}

fn read_text(root: &Path, relative: &str) -> Result<String, String> {
    let path = root.join(relative);
    fs::read_to_string(&path).map_err(|error| format!("{relative}: {error}"))
}

fn require_tokens(text: &str) -> Vec<String> {
    let mut patterns: Vec<String> = Vec::new();
    let mut in_required_list = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line == "required = [" {
            in_required_list = true;
            continue;
        }
        if in_required_list {
            if line == "]" {
                in_required_list = false;
                continue;
            }
            if let Some(inner) = line.strip_prefix('"') {
                if let Some(name) = inner.split('"').next() {
                    let name = name.trim();
                    if !name.is_empty() {
                        patterns.push(name.to_string());
                    }
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("require ") {
            let token = rest.trim().trim_matches('"').trim();
            if !token.is_empty() && !token.starts_with('$') && !token.contains(' ') {
                patterns.push(token.to_string());
            }
        }
    }
    patterns
}

fn mobile_patterns(text: &str) -> Vec<String> {
    let mut patterns: Vec<String> = Vec::new();
    let marker = "dist/generalbots-${VERSION}-";
    for line in text.lines() {
        let mut rest = line;
        while let Some(position) = rest.find(marker) {
            let start = position + "dist/".len();
            let tail = &rest[start..];
            let end = tail
                .find(|ch: char| ch == '"' || ch == '`' || ch.is_whitespace() || ch == ')')
                .unwrap_or(tail.len());
            let token = tail[..end].trim_end_matches(',').trim();
            if !token.is_empty() && !patterns.iter().any(|existing| existing.as_str() == token) {
                patterns.push(token.to_string());
            }
            rest = &tail[end..];
        }
    }
    patterns.sort();
    patterns
}

fn load_packaging(root: &Path) -> Result<(Packaging, String, String, String), String> {
    let release = read_text(root, RELEASE_WORKFLOW)?;
    let provenance = read_text(root, PROVENANCE_WORKFLOW)?;
    let mobile = read_text(root, MOBILE_WORKFLOW)?;
    let mut product_patterns = require_tokens(&release);
    for extra in ["MANIFEST.json", "SHA256SUMS", "TESTED.json"] {
        if !product_patterns.iter().any(|item| item.as_str() == extra) {
            product_patterns.push(extra.to_string());
        }
    }
    product_patterns.sort();
    product_patterns.dedup();
    let packaging = Packaging {
        product_patterns,
        mobile_patterns: mobile_patterns(&mobile),
        tested_template: "generalbots-${VERSION}-linux-x86_64.tar.gz".to_string(),
        tested_alias: "generalbots-linux-x86_64.tar.gz".to_string(),
    };
    Ok((packaging, release, provenance, mobile))
}

fn require_contains(text: &str, token: &str, label: &str, errors: &mut Vec<String>) {
    if !text.contains(token) {
        errors.push(format!("{label}: missing declaration `{token}`"));
    }
}

fn reject_contains(text: &str, token: &str, label: &str, errors: &mut Vec<String>) {
    if text.contains(token) {
        errors.push(format!(
            "{label}: must not declare `{token}` (stages stay separate)"
        ));
    }
}

fn string_set(value: Option<&Value>) -> Vec<String> {
    let mut items: Vec<String> = value
        .and_then(Value::as_array)
        .map(|array| {
            array
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    items.sort();
    items
}

fn validate_schema(root: &Path, errors: &mut Vec<String>) {
    let text = match read_text(root, SCHEMA_PATH) {
        Ok(text) => text,
        Err(error) => {
            errors.push(error);
            return;
        }
    };
    let schema: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            errors.push(format!("{SCHEMA_PATH}: invalid JSON: {error}"));
            return;
        }
    };
    let const_value = schema
        .get("properties")
        .and_then(|props| props.get("schema"))
        .and_then(|schema_prop| schema_prop.get("const"))
        .and_then(Value::as_str);
    if const_value != Some(SCHEMA) {
        errors.push(format!("{SCHEMA_PATH}: schema const must be `{SCHEMA}`"));
    }
    let required_keys = string_set(schema.get("required"));
    let mut expected_keys: Vec<String> = RECORD_KEYS.iter().map(|key| key.to_string()).collect();
    expected_keys.sort();
    if required_keys != expected_keys {
        errors.push(format!(
            "{SCHEMA_PATH}: required fields `{}` do not match the documented record keys",
            required_keys.join(",")
        ));
    }
    let channel_values = string_set(
        schema
            .get("properties")
            .and_then(|props| props.get("channel"))
            .and_then(|channel| channel.get("enum")),
    );
    let mut expected_channels: Vec<String> = CHANNELS.iter().map(|item| item.to_string()).collect();
    expected_channels.sort();
    if channel_values != expected_channels {
        errors.push(format!("{SCHEMA_PATH}: channel enum does not match documented channels"));
    }
    let check_states = string_set(
        schema
            .get("$defs")
            .and_then(|defs| defs.get("check"))
            .and_then(|check| check.get("properties"))
            .and_then(|props| props.get("state"))
            .and_then(|state| state.get("enum")),
    );
    let mut expected_states: Vec<String> = STATES.iter().map(|item| item.to_string()).collect();
    expected_states.sort();
    if check_states != expected_states {
        errors.push(format!("{SCHEMA_PATH}: state enum does not match documented states"));
    }
    let check_fields = string_set(
        schema
            .get("$defs")
            .and_then(|defs| defs.get("asset"))
            .and_then(|asset| asset.get("properties"))
            .and_then(|props| props.get("checks"))
            .and_then(|checks| checks.get("required")),
    );
    let mut expected_checks: Vec<String> = CHECKS.iter().map(|item| item.to_string()).collect();
    expected_checks.sort();
    if check_fields != expected_checks {
        errors.push(format!("{SCHEMA_PATH}: checks fields do not match documented evidence classes"));
    }
}

fn validate_docs(root: &Path, errors: &mut Vec<String>) {
    let guide = match read_text(root, OPERATOR_GUIDE) {
        Ok(text) => text,
        Err(error) => {
            errors.push(error);
            return;
        }
    };
    for token in [
        "MANIFEST.json",
        "TESTED.json",
        "SHA256SUMS",
        "sbom.cyclonedx.json",
        "provenance.json",
        "sbom-source.cdx.json",
        "provenance.slsa.json",
        "SHA256SUMS-mobile",
        "Complete",
        "Checksums only",
        "Partial",
        "Failed",
        "Rollback",
        "Mobile absent by policy",
        "Expected mobile missing",
        "release_evidence --fixtures-dir",
        FIXTURE_OUTPUT_PATH,
    ] {
        require_contains(&guide, token, OPERATOR_GUIDE, errors);
    }
    for token in [
        "release-evidence.example.json",
        "release-evidence.checksums-only.json",
        "release-evidence.partial-pending-sibling.json",
        "release-evidence.unsigned-native.json",
        "release-evidence.mobile-absent-by-policy.json",
        "release-evidence.mobile-expected-missing.json",
        "release-evidence.failed-signature.json",
        "release-evidence.rollback-earlier.json",
    ] {
        require_contains(&guide, token, OPERATOR_GUIDE, errors);
    }
    if !root.join(FIXTURE_OUTPUT_PATH).is_file() {
        errors.push(format!("{FIXTURE_OUTPUT_PATH}: sanitized fixture output is missing"));
    } else if let Ok(output) = read_text(root, FIXTURE_OUTPUT_PATH) {
        require_contains(&output, "outcome=", FIXTURE_OUTPUT_PATH, errors);
        require_contains(&output, "verified_claims=", FIXTURE_OUTPUT_PATH, errors);
    }
    let policy = match read_text(root, SECURITY_POLICY) {
        Ok(text) => text,
        Err(error) => {
            errors.push(error);
            return;
        }
    };
    require_contains(&policy, "signed-releases-provenance.md", SECURITY_POLICY, errors);
    require_contains(&policy, "per-asset evidence", SECURITY_POLICY, errors);
    require_contains(&policy, "2027-05-09", SECURITY_POLICY, errors);
    let auditing = match read_text(root, SECURITY_AUDITING) {
        Ok(text) => text,
        Err(error) => {
            errors.push(error);
            return;
        }
    };
    require_contains(&auditing, "signed-releases-provenance.md", SECURITY_AUDITING, errors);
    require_contains(&auditing, "release_evidence", SECURITY_AUDITING, errors);
    if !root.join(EXAMPLE_PATH).is_file() {
        errors.push(format!("{EXAMPLE_PATH}: committed example is missing"));
    }
    let fixtures = root.join(FIXTURES_DIR);
    match fs::read_dir(&fixtures) {
        Ok(entries) => {
            let mut count = 0usize;
            for entry in entries {
                let Ok(entry) = entry else {
                    continue;
                };
                let name = entry.file_name().to_string_lossy().to_string();
                if name.ends_with(".json") {
                    count += 1;
                    if !guide.contains(&name) {
                        errors.push(format!(
                            "{OPERATOR_GUIDE}: fixture `{name}` is not documented"
                        ));
                    }
                }
            }
            if count < 6 {
                errors.push(format!(
                    "{FIXTURES_DIR}: expected at least six committed JSON fixtures, found {count}"
                ));
            }
        }
        Err(error) => errors.push(format!("{FIXTURES_DIR}: {error}")),
    }
}

pub fn load_and_validate(root: &Path) -> (Result<Packaging, String>, Vec<String>) {
    let (packaging, release, provenance, mobile) = match load_packaging(root) {
        Ok(tuple) => tuple,
        Err(error) => return (Err(error.clone()), vec![error]),
    };
    let mut errors: Vec<String> = Vec::new();
    for token in [
        "MANIFEST.json",
        "TESTED.json",
        "SHA256SUMS",
        "sbom.cyclonedx.json",
        "provenance.json",
        "verify_release_artifact",
        "name=\"generalbots-${version}-linux-x86_64.tar.gz\"",
        "aliases: {\"generalbots-linux-x86_64.tar.gz\": $name}",
        "MOBILE_SERVER_URL != ''",
    ] {
        require_contains(&release, token, RELEASE_WORKFLOW, &mut errors);
    }
    for token in [
        "sbom-source.cdx.json",
        "provenance.slsa.json",
        "cosign sign-blob",
        "cosign verify-blob",
        "release_supply_chain verify",
        "verify_release_artifact",
        "SHA256SUMS",
        "MANIFEST.json",
    ] {
        require_contains(&provenance, token, PROVENANCE_WORKFLOW, &mut errors);
    }
    for token in [
        "SHA256SUMS-mobile",
        "--no-sign",
        "Gradle debug keystore",
        "dist/generalbots-${VERSION}-android.apk",
        "dist/generalbots-${VERSION}-android.aab",
        "dist/generalbots-${VERSION}-ios.ipa",
    ] {
        require_contains(&mobile, token, MOBILE_WORKFLOW, &mut errors);
    }
    reject_contains(&mobile, "cosign sign-blob", MOBILE_WORKFLOW, &mut errors);
    reject_contains(&mobile, "provenance.slsa.json", MOBILE_WORKFLOW, &mut errors);
    reject_contains(&mobile, "sbom-source.cdx.json", MOBILE_WORKFLOW, &mut errors);
    if packaging.mobile_patterns.is_empty() {
        errors.push(format!(
            "{MOBILE_WORKFLOW}: no mobile asset names were derived from packaging declarations"
        ));
    }
    if packaging.product_patterns.len() < 10 {
        errors.push(format!(
            "{RELEASE_WORKFLOW}: too few product asset names were derived from packaging declarations"
        ));
    }
    validate_schema(root, &mut errors);
    validate_docs(root, &mut errors);
    (Ok(packaging), errors)
}

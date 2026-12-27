//! A02 (#4666) — fixture-level observation checks for the package baseline.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::baseline::{
    baseline_edges, computed_content_types, computed_edges, json_pairs, repo_root, sha256_hex,
    xml_root_name, zip_parts,
};

pub(super) fn validate_fixture(root: &Path, entry: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    let name = match entry.get("name").and_then(Value::as_str) {
        Some(name) if !name.is_empty() => name,
        _ => {
            errors.push("fixture entry is missing name".to_string());
            return errors;
        }
    };
    let format = entry.get("format").and_then(Value::as_str).unwrap_or("");
    let required: &[&str] = if format == "project-xml" {
        &[
            "format",
            "path",
            "bytes",
            "sha256",
            "root",
            "xml_probes",
            "text_probes",
        ]
    } else {
        &[
            "format",
            "path",
            "bytes",
            "sha256",
            "part_paths",
            "content_types",
            "relationship_edges",
            "xml_probes",
            "text_probes",
        ]
    };
    for required in required {
        if entry.get(*required).is_none() {
            errors.push(format!("{name}: missing baseline observation {required}"));
        }
    }
    let Some(recorded_path) = entry.get("path").and_then(Value::as_str) else {
        return errors;
    };
    if recorded_path.trim().is_empty() {
        errors.push(format!("{name}: baseline path is missing or empty"));
        return errors;
    }
    if Path::new(recorded_path).is_absolute() {
        errors.push(format!(
            "{name}: baseline path must be repository-relative: {recorded_path}"
        ));
        return errors;
    }
    if format != "project-xml" {
        let expected_path = root.join(name);
        let recorded_full = repo_root().join(recorded_path);
        match (fs::canonicalize(&recorded_full), fs::canonicalize(&expected_path)) {
            (Ok(recorded), Ok(expected)) if recorded == expected => {}
            (Ok(_), Ok(_)) => errors.push(format!(
                "{name}: baseline path {recorded_path} does not identify the bundled fixture"
            )),
            (Err(error), _) => errors.push(format!(
                "{name}: baseline path {recorded_path} is unreadable: {error}"
            )),
            (_, Err(error)) => errors.push(format!(
                "{name}: bundled fixture path is unreadable: {error}"
            )),
        }
    }
    let path = fixture_path(root, entry, name, format);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            errors.push(format!("{name}: missing or unreadable fixture: {error}"));
            return errors;
        }
    };
    if let Some(expected_bytes) = entry.get("bytes").and_then(Value::as_u64) {
        if expected_bytes as usize != bytes.len() {
            errors.push(format!(
                "{name}: length mismatch expected {} actual {}",
                expected_bytes,
                bytes.len()
            ));
        }
    } else {
        errors.push(format!("{name}: missing bytes observation"));
    }
    if let Some(expected_sha) = entry.get("sha256").and_then(Value::as_str) {
        let actual = sha256_hex(&bytes);
        if expected_sha != actual {
            errors.push(format!(
                "{name}: sha256 mismatch expected {expected_sha} actual {actual}"
            ));
        }
    } else {
        errors.push(format!("{name}: missing sha256 observation"));
    }
    if format == "project-xml" {
        validate_project_xml(entry, name, &bytes, &mut errors);
        return errors;
    }
    let parts = match zip_parts(&bytes) {
        Ok(parts) => parts,
        Err(error) => {
            errors.push(format!("{name}: {error}"));
            return errors;
        }
    };
    if let Some(expected_count) = entry.get("part_count").and_then(Value::as_u64) {
        if expected_count as usize != parts.len() {
            errors.push(format!(
                "{name}: part_count mismatch expected {expected_count} actual {}",
                parts.len()
            ));
        }
    }
    if let Some(expected_paths) = entry.get("part_paths").and_then(Value::as_array) {
        let actual: Vec<String> = parts.iter().map(|(part, _)| part.clone()).collect();
        let expected: Vec<String> = expected_paths
            .iter()
            .filter_map(|part| part.as_str().map(str::to_string))
            .collect();
        if actual != expected {
            errors.push(format!(
                "{name}: part inventory mismatch expected {} parts actual {} parts",
                expected.len(),
                actual.len()
            ));
        }
    } else {
        errors.push(format!("{name}: missing part_paths observation"));
    }
    match (
        entry.get("content_types").and_then(|ct| {
            Some((
                json_pairs(ct, "defaults", "extension", "content_type")?,
                json_pairs(ct, "overrides", "part_name", "content_type")?,
            ))
        }),
        computed_content_types(&parts),
    ) {
        (Some((expected_defaults, expected_overrides)), Some((defaults, overrides))) => {
            if expected_defaults != defaults {
                errors.push(format!("{name}: content type defaults mismatch"));
            }
            if expected_overrides != overrides {
                errors.push(format!("{name}: content type overrides mismatch"));
            }
        }
        (None, _) => errors.push(format!("{name}: missing content_types observation")),
        (_, None) => errors.push(format!("{name}: fixture has no [Content_Types].xml")),
    }
    match (baseline_edges(entry), computed_edges(&parts)) {
        (Some(expected), Ok(actual)) => {
            if expected != actual {
                errors.push(format!(
                    "{name}: relationship edges mismatch expected {} actual {}",
                    expected.len(),
                    actual.len()
                ));
            }
        }
        (None, _) => errors.push(format!("{name}: missing relationship_edges observation")),
        (_, Err(error)) => errors.push(format!("{name}: relationship parse: {error}")),
    }
    validate_probes(entry, name, &parts, &mut errors);
    errors
}

fn fixture_path(root: &Path, entry: &Value, name: &str, format: &str) -> PathBuf {
    if format == "project-xml" {
        if let Some(relative) = entry.get("path").and_then(Value::as_str) {
            return repo_root().join(relative);
        }
    }
    root.join(name)
}

fn validate_project_xml(entry: &Value, name: &str, bytes: &[u8], errors: &mut Vec<String>) {
    match entry.get("root").and_then(Value::as_str) {
        Some(expected) => match xml_root_name(bytes) {
            Some(actual) if actual == expected => {}
            Some(actual) => errors.push(format!(
                "{name}: XML root mismatch expected {expected} actual {actual}"
            )),
            None => errors.push(format!("{name}: XML root could not be read")),
        },
        None => errors.push(format!("{name}: missing root observation")),
    }
    let parts = vec![("project.xml".to_string(), bytes.to_vec())];
    validate_probes(entry, name, &parts, errors);
}

fn validate_probes(
    entry: &Value,
    name: &str,
    parts: &[(String, Vec<u8>)],
    errors: &mut Vec<String>,
) {
    if let Some(probes) = entry.get("xml_probes").and_then(Value::as_array) {
        if probes.is_empty() {
            errors.push(format!("{name}: xml_probes observation is empty"));
        }
        for probe in probes {
            let part = probe.get("part").and_then(Value::as_str).unwrap_or("");
            let needle = probe.get("needle").and_then(Value::as_str).unwrap_or("");
            let expected = probe.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
            if needle.is_empty() {
                errors.push(format!("{name}: xml_probe part {part} has an empty needle"));
                continue;
            }
            let Some((_, content)) = parts.iter().find(|(name, _)| name == part) else {
                errors.push(format!("{name}: xml_probe part {part} is missing"));
                continue;
            };
            let text = String::from_utf8_lossy(content);
            let actual = text.matches(needle).count();
            if actual != expected {
                errors.push(format!(
                    "{name}: xml_probe {part} {needle:?} expected {expected} actual {actual}"
                ));
            }
        }
    } else {
        errors.push(format!("{name}: missing xml_probes observation"));
    }
    if let Some(probes) = entry.get("text_probes").and_then(Value::as_array) {
        if probes.is_empty() {
            errors.push(format!("{name}: text_probes observation is empty"));
        }
        for probe in probes {
            let part = probe.get("part").and_then(Value::as_str).unwrap_or("");
            let needle = probe.get("contains").and_then(Value::as_str).unwrap_or("");
            if needle.is_empty() {
                errors.push(format!("{name}: text_probe part {part} has an empty needle"));
                continue;
            }
            let Some((_, content)) = parts.iter().find(|(name, _)| name == part) else {
                errors.push(format!("{name}: text_probe part {part} is missing"));
                continue;
            };
            let text = String::from_utf8_lossy(content);
            if !text.contains(needle) {
                errors.push(format!("{name}: text_probe {needle:?} missing from {part}"));
            }
        }
    } else {
        errors.push(format!("{name}: missing text_probes observation"));
    }
}

pub(super) fn validate_baseline(root: &Path, baseline: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    if baseline.get("schema_version").and_then(Value::as_i64) != Some(1) {
        errors.push("baseline schema_version must be 1".to_string());
    }
    let Some(fixtures) = baseline.get("fixtures").and_then(Value::as_array) else {
        errors.push("baseline fixtures array is missing".to_string());
        return errors;
    };
    if fixtures.is_empty() {
        errors.push("baseline fixtures array is empty".to_string());
    }
    let mut formats = std::collections::BTreeSet::new();
    let mut names = std::collections::BTreeSet::new();
    for entry in fixtures {
        if let Some(format) = entry.get("format").and_then(Value::as_str) {
            formats.insert(format.to_string());
        }
        if let Some(name) = entry.get("name").and_then(Value::as_str) {
            names.insert(name.to_string());
        }
        errors.extend(validate_fixture(root, entry));
    }
    for required in ["docx", "xlsx", "pptx", "project-xml"] {
        if !formats.contains(required) {
            errors.push(format!("baseline is missing bundled format {required}"));
        }
    }
    let Some(dispositions) = baseline.get("save_dispositions").and_then(Value::as_array) else {
        errors.push("baseline save_dispositions array is missing".to_string());
        return errors;
    };
    let repo = repo_root();
    for entry in fixtures {
        let name = entry.get("name").and_then(Value::as_str).unwrap_or("");
        if !dispositions
            .iter()
            .any(|row| row.get("fixture").and_then(Value::as_str) == Some(name))
        {
            errors.push(format!("{name}: missing save disposition"));
        }
    }
    for row in dispositions {
        let fixture = row.get("fixture").and_then(Value::as_str).unwrap_or("");
        if !names.contains(fixture) {
            errors.push(format!("save disposition names unknown fixture {fixture}"));
        }
        if row
            .get("disposition")
            .and_then(Value::as_str)
            .unwrap_or("")
            .is_empty()
        {
            errors.push(format!("{fixture}: empty save disposition"));
        }
        let Some(evidence) = row.get("evidence").and_then(Value::as_array) else {
            errors.push(format!("{fixture}: missing save disposition evidence"));
            continue;
        };
        if evidence.is_empty() {
            errors.push(format!("{fixture}: save disposition evidence is empty"));
        }
        for item in evidence {
            let Some(text) = item.as_str() else {
                errors.push(format!("{fixture}: non-string evidence item"));
                continue;
            };
            let Some((rel_path, symbol)) = text.split_once("::") else {
                continue;
            };
            let evidence_path = repo.join(rel_path);
            match fs::read_to_string(&evidence_path) {
                Ok(source) => {
                    if !source.contains(symbol) {
                        errors.push(format!(
                            "{fixture}: evidence {rel_path} does not name {symbol}"
                        ));
                    }
                }
                Err(error) => errors.push(format!(
                    "{fixture}: evidence file {rel_path} is unreadable: {error}"
                )),
            }
        }
    }
    errors
}

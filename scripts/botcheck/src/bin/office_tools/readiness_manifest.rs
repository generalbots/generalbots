//! Manifest loading and fail-closed validation for the #3727 readiness report.

use super::core::py_repr;
use super::readiness_yaml::parse_simple_yaml;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path};

static NULL_VALUE: Value = Value::Null;

pub const PASS: &str = "PASS";
pub const FAIL: &str = "FAIL";
pub const GAP: &str = "GAP";
pub const PRESENT: &str = "PRESENT";
pub const UNRUN: &str = "UNRUN";

pub const ALLOWED_DECISIONS: [&str; 4] = ["supported", "limited", "unsupported", "untested"];
pub const ARTIFACT_SCHEMAS: [&str; 4] = [
    "decision-v1",
    "control-evidence-v1",
    "visual-comparison-v1",
    "capacity-envelope-v1",
];

pub const REQUIRED_CLAIMS: [(&str, &str, &[i64], &str); 24] = [
    ("correctness-docs-paste", "correctness", &[3724, 3710], "offline"),
    ("correctness-slides-generated", "correctness", &[3712], "offline"),
    ("correctness-project-mpp", "correctness", &[3698, 3699], "offline"),
    ("correctness-project-xml", "correctness", &[3726], "runtime"),
    ("correctness-sheet-arithmetic", "correctness", &[3714], "offline"),
    ("correctness-office-checks", "correctness", &[3700], "offline"),
    ("workload-xlsx-50mb", "workload", &[3701], "staging"),
    ("workload-sheet-scroll", "workload", &[3702, 3703], "staging"),
    ("workload-large-formulas", "workload", &[3704], "staging"),
    ("workload-five-editors", "workload", &[3705], "staging"),
    ("workload-docx-400", "workload", &[3709, 3725, 3710], "staging"),
    ("workload-pptx-100", "workload", &[3711, 3713], "staging"),
    ("workload-10k-sessions", "workload", &[3715, 3716, 3717], "staging"),
    ("chat-composer-3706", "chat", &[3706], "offline"),
    ("chat-options-3707", "chat", &[3707], "offline"),
    ("chat-media-3708", "chat", &[3708], "offline"),
    ("chat-rendered-3677", "chat", &[3677], "browser"),
    ("control-artifact-classification-3718", "control", &[3718], "staging"),
    ("control-presence-metadata-3719", "control", &[3719], "staging"),
    ("control-selection-consent-3720", "control", &[3720], "staging"),
    ("control-recovery-keys-3721", "control", &[3721], "staging"),
    ("control-active-content-3722", "control", &[3722], "staging"),
    ("control-local-retention-3723", "control", &[3723], "staging"),
    ("evidence-decision-records", "evidence", &[3727], "staging"),
];

pub fn rank(evidence_class: &str) -> Option<i64> {
    match evidence_class {
        "static" => Some(0),
        "offline" => Some(1),
        "browser" => Some(2),
        "staging" | "runtime" => Some(3),
        _ => None,
    }
}

pub fn load_manifest(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let loaded = parse_simple_yaml(&text)?;
    if !loaded.is_object() {
        return Err(format!("{}: top level must be a mapping", path.display()));
    }
    Ok(loaded)
}

fn path_problem(value: Option<&Value>, label: &str) -> Option<String> {
    let text = match value.and_then(Value::as_str) {
        Some(text) if !text.is_empty() => text,
        _ => return Some(format!("{label} must be a non-empty relative path")),
    };
    let path = Path::new(text);
    if path.is_absolute() || path.components().any(|part| matches!(part, Component::ParentDir)) {
        return Some(format!("{label} must stay inside the repository: {text}"));
    }
    None
}

fn is_list_of_strings(value: Option<&Value>) -> bool {
    match value.and_then(Value::as_array) {
        Some(items) => items.iter().all(Value::is_string),
        None => false,
    }
}

fn list_of_strings(value: Option<&Value>) -> Vec<String> {
    match value.and_then(Value::as_array) {
        Some(items) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        None => Vec::new(),
    }
}

pub fn validate_manifest(manifest: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let object = match manifest.as_object() {
        Some(object) => object,
        None => {
            problems.push("manifest must be a mapping".to_string());
            return problems;
        }
    };
    let version_ok = object
        .get("version")
        .map(|value| value.as_i64() == Some(1))
        .unwrap_or(false);
    if !version_ok {
        problems.push("version must be 1".to_string());
    }
    let issue_ok = object
        .get("issue")
        .map(|value| value.as_i64() == Some(3727))
        .unwrap_or(false);
    if !issue_ok {
        problems.push("issue must be 3727".to_string());
    }
    let baseline_ok = object
        .get("baseline_revision")
        .and_then(Value::as_str)
        .map(|text| !text.is_empty())
        .unwrap_or(false);
    if !baseline_ok {
        problems.push("baseline_revision must name the review baseline".to_string());
    }

    let claims = object.get("claims");
    let evidence = object.get("evidence");
    let claims_array = match claims.and_then(Value::as_array) {
        Some(items) if !items.is_empty() => items,
        _ => {
            problems.push("claims must be a non-empty list".to_string());
            return problems;
        }
    };
    let evidence_array = match evidence.and_then(Value::as_array) {
        Some(items) if !items.is_empty() => items,
        _ => {
            problems.push("evidence must be a non-empty list".to_string());
            return problems;
        }
    };

    let mut evidence_ids: HashSet<String> = HashSet::new();
    for (index, spec) in evidence_array.iter().enumerate() {
        let mut label = format!("evidence[{index}]");
        let spec_object = match spec.as_object() {
            Some(spec_object) => spec_object,
            None => {
                problems.push(format!("{label} must be a mapping"));
                continue;
            }
        };
        let identifier = match spec_object.get("id").and_then(Value::as_str) {
            Some(identifier) if !identifier.is_empty() => identifier.to_string(),
            _ => {
                problems.push(format!("{label} needs a non-empty id"));
                continue;
            }
        };
        label = format!("evidence '{identifier}'");
        if !evidence_ids.insert(identifier.clone()) {
            problems.push(format!("duplicate evidence id: {identifier}"));
        }
        let kind = spec_object.get("kind").and_then(Value::as_str);
        let evidence_class = spec_object.get("class").and_then(Value::as_str);
        if !matches!(kind, Some("command" | "file" | "rust_test" | "artifact" | "external")) {
            let display = spec_object.get("kind").unwrap_or(&NULL_VALUE);
            problems.push(format!("{label}: unknown kind {}", py_repr(display)));
        }
        if !evidence_class.map(|value| rank(value).is_some()).unwrap_or(false) {
            let display = spec_object.get("class").unwrap_or(&NULL_VALUE);
            problems.push(format!("{label}: unknown class {}", py_repr(display)));
        }

        match kind {
            Some("command") => {
                let command_valid = match spec_object.get("command").and_then(Value::as_array) {
                    Some(items) => !items.is_empty() && items.iter().all(Value::is_string),
                    None => false,
                };
                if !command_valid {
                    problems.push(format!("{label}: command must be a non-empty list of strings"));
                } else {
                    let command = list_of_strings(spec_object.get("command"));
                    let first = command
                        .first()
                        .map(|value| {
                            Path::new(value)
                                .file_name()
                                .and_then(|name| name.to_str())
                                .unwrap_or(value)
                                .to_string()
                        })
                        .unwrap_or_default();
                    let botcheck_manifest = command.windows(2).any(|pair| {
                        pair[0].as_str() == "--manifest-path"
                            && pair[1].as_str() == "scripts/botcheck/Cargo.toml"
                    });
                    let cargo_run_valid = first == "cargo"
                        && command.get(1).map(String::as_str) == Some("run")
                        && botcheck_manifest;
                    let cargo_test_valid = first == "cargo"
                        && command.get(1).map(String::as_str) == Some("test")
                        && botcheck_manifest;
                    let cargo_valid = cargo_run_valid || cargo_test_valid;
                    if first != "node" && first != "python3" && !cargo_valid {
                        problems.push(format!(
                            "{label}: only node/python3 commands or offline botcheck cargo run/test are allowed here"
                        ));
                    }
                    let joined = command.join(" ").to_ascii_lowercase();
                    let banned_commands: &[&str] = if cargo_valid {
                        &["playwright", "chromium", "firefox", "selenium"]
                    } else {
                        &["cargo", "playwright", "chromium", "firefox", "selenium"]
                    };
                    for banned in banned_commands {
                        if joined.contains(banned) {
                            problems.push(format!(
                                "{label}: '{banned}' is out of scope for this report"
                            ));
                        }
                    }
                }
                if !matches!(evidence_class, Some("offline" | "static")) {
                    problems.push(format!("{label}: runnable commands must be offline/static"));
                }
                let timeout_ok = match spec_object.get("timeout_s") {
                    Some(value) => value.as_i64().map(|number| number > 0).unwrap_or(false),
                    None => true,
                };
                if !timeout_ok {
                    problems.push(format!("{label}: timeout_s must be a positive integer"));
                }
                for key in ["require_output", "forbid_output", "gap_output"] {
                    if spec_object.contains_key(key) && !is_list_of_strings(spec_object.get(key)) {
                        problems.push(format!("{label}: {key} must be a list of strings"));
                    }
                }
            }
            Some("file") => {
                if let Some(problem) = path_problem(spec_object.get("path"), &format!("{label}.path")) {
                    problems.push(problem);
                }
                if evidence_class != Some("static") {
                    problems.push(format!("{label}: file evidence must be static"));
                }
                if !is_list_of_strings(spec_object.get("markers")) {
                    problems.push(format!("{label}: markers must be a list of strings"));
                }
            }
            Some("rust_test") => {
                if let Some(problem) = path_problem(spec_object.get("path"), &format!("{label}.path")) {
                    problems.push(problem);
                }
                if evidence_class != Some("runtime") {
                    problems.push(format!("{label}: rust_test evidence must be runtime"));
                }
                let markers_ok = match spec_object.get("markers").and_then(Value::as_array) {
                    Some(items) if !items.is_empty() => {
                        let mut seen = BTreeSet::new();
                        let mut valid = true;
                        for item in items {
                            match item.as_str() {
                                Some(marker)
                                    if !marker.trim().is_empty() && marker.trim() == marker =>
                                {
                                    if !seen.insert(marker.to_string()) {
                                        valid = false;
                                    }
                                }
                                _ => valid = false,
                            }
                        }
                        valid
                    }
                    _ => false,
                };
                if !markers_ok {
                    problems.push(format!(
                        "{label}: markers must be a non-empty list of unique non-empty strings"
                    ));
                }
                let crate_ok = spec_object
                    .get("crate")
                    .and_then(Value::as_str)
                    .map(|text| !text.is_empty() && text.trim() == text)
                    .unwrap_or(false);
                if !crate_ok {
                    problems.push(format!("{label}: crate must be a non-empty string"));
                }
                let target_ok = spec_object
                    .get("target")
                    .and_then(Value::as_str)
                    .map(|text| !text.is_empty() && text.trim() == text)
                    .unwrap_or(false);
                if !target_ok {
                    problems.push(format!("{label}: target must be a non-empty string"));
                }
                let features_ok = match spec_object.get("features").and_then(Value::as_array) {
                    Some(items) => {
                        let mut seen = BTreeSet::new();
                        let mut valid = true;
                        for item in items {
                            match item.as_str() {
                                Some(feature)
                                    if !feature.trim().is_empty()
                                        && feature.trim() == feature =>
                                {
                                    if !seen.insert(feature.to_string()) {
                                        valid = false;
                                    }
                                }
                                _ => valid = false,
                            }
                        }
                        valid
                    }
                    None => false,
                };
                if !features_ok {
                    problems.push(format!(
                        "{label}: features must be a list of unique non-empty strings"
                    ));
                }
                if let Some(problem) =
                    path_problem(spec_object.get("ci_receipt"), &format!("{label}.ci_receipt"))
                {
                    problems.push(problem);
                }
            }
            Some("artifact") => {
                if let Some(problem) = path_problem(spec_object.get("path"), &format!("{label}.path")) {
                    problems.push(problem);
                }
                if !matches!(
                    evidence_class,
                    Some("browser" | "staging" | "static" | "runtime")
                ) {
                    problems.push(format!(
                        "{label}: artifact class must be browser/staging/static/runtime"
                    ));
                }
                let schema = spec_object.get("schema").and_then(Value::as_str);
                if !schema.map(|value| ARTIFACT_SCHEMAS.contains(&value)).unwrap_or(false) {
                    let display = spec_object.get("schema").unwrap_or(&NULL_VALUE);
                    problems.push(format!("{label}: unknown artifact schema {}", py_repr(display)));
                }
                if !is_list_of_strings(spec_object.get("required_fields")) {
                    problems.push(format!("{label}: required_fields must be a list of strings"));
                }
                if !is_list_of_strings(spec_object.get("require_true")) {
                    problems.push(format!("{label}: require_true must be a list of strings"));
                }
                let equals_ok = match spec_object.get("equals") {
                    None => true,
                    Some(Value::Array(rules)) => rules.iter().all(|rule| {
                        rule.is_object()
                            && rule.get("field").map(Value::is_string).unwrap_or(false)
                            && rule.get("value").is_some()
                    }),
                    _ => false,
                };
                if !equals_ok {
                    problems.push(format!(
                        "{label}: equals must be a list of field/value mappings"
                    ));
                }
                let thresholds_ok = match spec_object.get("thresholds") {
                    None => true,
                    Some(Value::Array(rules)) => rules.iter().all(|rule| {
                        rule.is_object()
                            && rule.get("field").map(Value::is_string).unwrap_or(false)
                            && (rule.get("min").is_some() || rule.get("max").is_some())
                    }),
                    _ => false,
                };
                if !thresholds_ok {
                    problems.push(format!(
                        "{label}: thresholds must be a list of field/min/max mappings"
                    ));
                }
                if !spec_object.get("build_match").map(Value::is_boolean).unwrap_or(false) {
                    problems.push(format!("{label}: build_match must be a boolean"));
                }
                if identifier == "ev-artifact-decision-10k-sessions" {
                    let required = [
                        "scale.accounts",
                        "scale.sessions",
                        "scale.active_editors",
                        "workload.edits_per_second",
                        "workload.hottest_document_bytes",
                    ];
                    let present: BTreeSet<String> =
                        list_of_strings(spec_object.get("required_fields")).into_iter().collect();
                    let mut missing: Vec<&str> = required
                        .iter()
                        .filter(|field| !present.contains(**field))
                        .copied()
                        .collect();
                    missing.sort();
                    for field in missing {
                        problems.push(format!("{label}: #3715 requires {field}"));
                    }
                }
            }
            Some("external") => {
                let ref_ok = spec_object
                    .get("ref")
                    .and_then(Value::as_str)
                    .map(|text| text.starts_with("private:") || text.starts_with("restricted:"))
                    .unwrap_or(false);
                if !ref_ok {
                    problems.push(format!(
                        "{label}: external ref must start with private: or restricted:"
                    ));
                }
                if !matches!(evidence_class, Some("browser" | "staging" | "runtime")) {
                    problems.push(format!(
                        "{label}: external evidence must be browser/staging/runtime"
                    ));
                }
            }
            _ => {}
        }
    }

    let required_map: HashMap<&str, (&str, &[i64], &str)> = REQUIRED_CLAIMS
        .iter()
        .map(|(id, section, owners, class)| (*id, (*section, *owners, *class)))
        .collect();
    let mut seen_claims: HashSet<String> = HashSet::new();
    let mut used_evidence: HashSet<String> = HashSet::new();
    for (index, claim) in claims_array.iter().enumerate() {
        let mut label = format!("claim[{index}]");
        let claim_object = match claim.as_object() {
            Some(claim_object) => claim_object,
            None => {
                problems.push(format!("{label} must be a mapping"));
                continue;
            }
        };
        let identifier = match claim_object.get("id").and_then(Value::as_str) {
            Some(identifier) if !identifier.is_empty() => identifier.to_string(),
            _ => {
                problems.push(format!("{label} needs a non-empty id"));
                continue;
            }
        };
        label = format!("claim '{identifier}'");
        if seen_claims.contains(&identifier) {
            problems.push(format!("duplicate claim id: {identifier}"));
            continue;
        }
        seen_claims.insert(identifier.clone());
        let Some((expected_section, expected_owners, expected_class)) =
            required_map.get(identifier.as_str())
        else {
            problems.push(format!("{label}: not a #3727 checklist row"));
            continue;
        };
        if claim_object.get("section").and_then(Value::as_str) != Some(*expected_section) {
            problems.push(format!("{label}: section must be '{expected_section}'"));
        }
        match claim_object.get("owners").and_then(Value::as_array) {
            Some(owners) => {
                let matches = owners.len() == expected_owners.len()
                    && owners
                        .iter()
                        .zip(expected_owners.iter())
                        .all(|(owner, expected)| owner.as_i64() == Some(*expected));
                if !matches {
                    problems.push(format!("{label}: owners must be {expected_owners:?}"));
                }
            }
            None => problems.push(format!("{label}: owners must be {expected_owners:?}")),
        }
        if claim_object.get("required_class").and_then(Value::as_str) != Some(*expected_class) {
            problems.push(format!("{label}: required_class must be '{expected_class}'"));
        }
        if !claim_object
            .get("title")
            .and_then(Value::as_str)
            .map(|text| !text.is_empty())
            .unwrap_or(false)
        {
            problems.push(format!("{label}: title must be non-empty"));
        }
        if !claim_object
            .get("acceptance")
            .and_then(Value::as_str)
            .map(|text| !text.is_empty())
            .unwrap_or(false)
        {
            problems.push(format!("{label}: acceptance must be non-empty"));
        }
        match claim_object.get("requires").and_then(Value::as_array) {
            Some(requires) if !requires.is_empty() => {
                let unique: HashSet<String> = requires
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect();
                if unique.len() != requires.len() {
                    problems.push(format!("{label}: duplicate required evidence"));
                }
                for reference in requires {
                    match reference.as_str() {
                        Some(text) if evidence_ids.contains(text) => {
                            used_evidence.insert(text.to_string());
                        }
                        _ => problems.push(format!(
                            "{label}: unknown evidence reference {}",
                            py_repr(reference)
                        )),
                    }
                }
            }
            _ => problems.push(format!("{label}: requires must be a non-empty list")),
        }
        match claim_object.get("support") {
            None => {}
            Some(Value::Array(support)) => {
                for reference in support {
                    match reference.as_str() {
                        Some(text) if evidence_ids.contains(text) => {
                            used_evidence.insert(text.to_string());
                        }
                        _ => problems.push(format!(
                            "{label}: unknown support reference {}",
                            py_repr(reference)
                        )),
                    }
                }
            }
            _ => problems.push(format!("{label}: support must be a list")),
        }
    }
    let required_ids: HashSet<&str> = required_map.keys().copied().collect();
    let mut missing: Vec<String> = required_ids
        .iter()
        .filter(|id| !seen_claims.contains(**id))
        .map(|id| (*id).to_string())
        .collect();
    missing.sort();
    if !missing.is_empty() {
        problems.push(format!("manifest is missing checklist rows: {}", missing.join(", ")));
    }
    let mut extra: Vec<String> = seen_claims
        .iter()
        .filter(|id| !required_ids.contains(id.as_str()))
        .cloned()
        .collect();
    extra.sort();
    if !extra.is_empty() {
        problems.push(format!("manifest has unknown checklist rows: {}", extra.join(", ")));
    }
    let mut unused: Vec<String> = evidence_ids
        .iter()
        .filter(|id| !used_evidence.contains(*id))
        .cloned()
        .collect();
    unused.sort();
    if !unused.is_empty() {
        problems.push(format!("evidence is never referenced: {}", unused.join(", ")));
    }
    problems
}

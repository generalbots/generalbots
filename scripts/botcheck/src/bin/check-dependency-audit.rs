//! Offline dependency-audit coverage inventory checker (#4164).
//!
//! Reconciles tracked manifests/lockfiles/requirements profiles against
//! `security/audit/dependency-inventory.json`, verifies owners/update policies,
//! checks the packaged BotModels profiles and wheelhouse planner, and compares
//! the actual scanner arguments in the GitHub/Forgejo security and
//! advisory-draft workflows. Emits only a sanitized coverage summary.
//!
//! Usage:
//!     check-dependency-audit [--root DIR] [--inventory FILE] [--report FILE]
//!                            [--wheelhouse-manifest FILE]... [--self-test]

#[path = "../audit_inputs.rs"]
mod audit_inputs;

use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{self, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};

const SCHEMA_INVENTORY: &str = "https://generalbots.org/security/schema/dependency-inventory-1.0.json";
const SCHEMA_REPORT: &str = "https://generalbots.org/security/schema/dependency-audit-coverage-1.0.json";
const ECOSYSTEMS: [&str; 3] = ["cargo", "npm", "pip"];
const KINDS: [&str; 5] = ["workspace", "lockfile", "manifest", "requirements", "source"];
const PURPOSES: [&str; 6] = ["runtime", "optional", "build", "template", "test", "vendored"];
const AUDIT_GATES: [&str; 4] = ["cargo-deny", "osv-rust", "osv-npm", "pip-audit"];
const UPDATE_POLICIES: [&str; 2] = ["dependabot", "excluded"];
const WORKFLOW_INPUTS: [(&str, &str); 4] = [
    ("github security", ".github/workflows/security.yml"),
    ("forgejo security", ".forgejo/workflows/security.yml"),
    ("github advisory-draft", ".github/workflows/advisory-draft.yml"),
    ("forgejo advisory-draft", ".forgejo/workflows/advisory-draft.yml"),
];

#[derive(Clone, Debug, Default)]
struct Entry {
    path: String,
    ecosystem: String,
    kind: String,
    purpose: String,
    product: String,
    owner: String,
    audit_policy: Vec<String>,
    update_policy: String,
    dependabot_directory: Option<String>,
    rationale: Option<String>,
    review_reference: Option<String>,
    consumers: Vec<String>,
    resolved_by: Option<String>,
    profile: Option<String>,
    optional_of: Option<String>,
    fixture_only: bool,
    expected_external_dependencies: Option<Vec<String>>,
    integrity_manifest: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct Profile {
    id: String,
    requirements: Vec<String>,
    optional: bool,
    platforms: Vec<String>,
    extends: Option<String>,
}

fn string_array(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(|item| item.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn option_string(value: Option<&Value>) -> Option<String> {
    value.and_then(|item| item.as_str()).map(str::to_string)
}

fn sorted(values: &[String]) -> Vec<String> {
    let mut out = values.to_vec();
    out.sort();
    out
}

fn normalize_package(name: &str) -> String {
    let trimmed = name.trim();
    let distribution = trimmed
        .split(|ch: char| {
            ch == '='
                || ch == '<'
                || ch == '>'
                || ch == '!'
                || ch == '~'
                || ch == '['
                || ch == ';'
                || ch == ' '
                || ch == '\t'
        })
        .next()
        .unwrap_or(trimmed);
    distribution.trim().to_ascii_lowercase().replace('_', "-")
}

fn invalid_owner(owner: &str) -> bool {
    let value = owner.trim().to_ascii_lowercase();
    value.is_empty()
        || matches!(
            value.as_str(),
            "tbd" | "todo" | "unknown" | "none" | "unassigned" | "missing"
        )
        || value.starts_with("tbd ")
        || value.starts_with("todo ")
}

fn parse_entries(document: &Value, errors: &mut Vec<String>) -> Vec<Entry> {
    let mut entries = Vec::new();
    let Some(inputs) = document.get("inputs").and_then(Value::as_array) else {
        errors.push("inventory: missing inputs array".to_string());
        return entries;
    };
    for (position, item) in inputs.iter().enumerate() {
        let label = format!("inventory input #{}", position + 1);
        let mut entry = Entry::default();
        entry.path = option_string(item.get("path")).unwrap_or_default();
        if entry.path.is_empty() {
            errors.push(format!("{label}: missing path"));
        }
        entry.ecosystem = option_string(item.get("ecosystem")).unwrap_or_default();
        if entry.ecosystem.is_empty() {
            errors.push(format!("{label}: missing ecosystem"));
        } else if !ECOSYSTEMS.contains(&entry.ecosystem.as_str()) {
            errors.push(format!("{label}: unknown ecosystem '{}'", entry.ecosystem));
        }
        entry.kind = option_string(item.get("kind")).unwrap_or_default();
        if entry.kind.is_empty() {
            errors.push(format!("{label}: missing kind"));
        } else if !KINDS.contains(&entry.kind.as_str()) {
            errors.push(format!("{label}: unknown kind '{}'", entry.kind));
        }
        entry.purpose = option_string(item.get("purpose")).unwrap_or_default();
        if entry.purpose.is_empty() {
            errors.push(format!("{label}: missing purpose"));
        } else if !PURPOSES.contains(&entry.purpose.as_str()) {
            errors.push(format!("{label}: unknown purpose '{}'", entry.purpose));
        }
        entry.product = option_string(item.get("product")).unwrap_or_default();
        if entry.product.is_empty() {
            errors.push(format!("{label}: missing product"));
        }
        entry.owner = option_string(item.get("owner")).unwrap_or_default();
        if item.get("audit_policy").is_none() {
            errors.push(format!("{label}: missing audit_policy"));
        }
        entry.audit_policy = string_array(item.get("audit_policy"));
        for gate in &entry.audit_policy {
            if !AUDIT_GATES.contains(&gate.as_str()) {
                errors.push(format!("{label}: unknown audit gate '{gate}'"));
            }
        }
        entry.update_policy = option_string(item.get("update_policy")).unwrap_or_default();
        if entry.update_policy.is_empty() {
            errors.push(format!("{label}: missing update_policy"));
        } else if !UPDATE_POLICIES.contains(&entry.update_policy.as_str()) {
            errors.push(format!("{label}: unknown update_policy '{}'", entry.update_policy));
        }
        entry.dependabot_directory = option_string(item.get("dependabot_directory"));
        entry.rationale = option_string(item.get("rationale"));
        entry.review_reference = option_string(item.get("review_reference"));
        if item.get("consumers").is_none() {
            errors.push(format!("{label}: missing consumers"));
        }
        entry.consumers = string_array(item.get("consumers"));
        entry.resolved_by = option_string(item.get("resolved_by"));
        entry.profile = option_string(item.get("profile"));
        entry.optional_of = option_string(item.get("optional_of"));
        entry.fixture_only = item
            .get("fixture_only")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if let Some(expected) = item.get("expected_external_dependencies") {
            entry.expected_external_dependencies = Some(string_array(Some(expected)));
        }
        entry.integrity_manifest = option_string(item.get("integrity_manifest"));
        entries.push(entry);
    }
    entries
}

fn parse_profiles(
    document: &Value,
    entries: &[Entry],
    root: &Path,
    errors: &mut Vec<String>,
) -> Vec<Profile> {
    let mut profiles = Vec::new();
    let Some(items) = document.get("profiles").and_then(Value::as_array) else {
        errors.push("inventory: missing profiles array".to_string());
        return profiles;
    };
    let mut ids = BTreeSet::new();
    for (position, item) in items.iter().enumerate() {
        let id = option_string(item.get("id")).unwrap_or_default();
        if id.is_empty() {
            errors.push(format!("profile #{}: missing id", position + 1));
        } else if !ids.insert(id.clone()) {
            errors.push(format!("profile '{id}': duplicate id"));
        }
        let requirements = string_array(item.get("requirements"));
        if requirements.is_empty() {
            errors.push(format!("profile '{id}': missing requirements"));
        }
        let optional = item
            .get("optional")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if item.get("optional").is_none() {
            errors.push(format!("profile '{id}': missing optional boolean"));
        }
        if id == "base" && optional {
            errors.push("profile 'base' must not be optional".to_string());
        }
        if !id.is_empty() && id != "base" && !optional {
            errors.push(format!(
                "profile '{id}': optional packaged extra must remain optional"
            ));
        }
        let platforms = string_array(item.get("platforms"));
        if platforms.is_empty() {
            errors.push(format!("profile '{id}': missing platforms"));
        }
        let extends = option_string(item.get("extends"));
        profiles.push(Profile {
            id,
            requirements,
            optional,
            platforms,
            extends,
        });
    }
    for profile in &profiles {
        if let Some(parent) = &profile.extends {
            if !ids.contains(parent) {
                errors.push(format!(
                    "profile '{}': extends unknown profile '{parent}'",
                    profile.id
                ));
            }
        }
        for requirement in &profile.requirements {
            let path = root.join(requirement);
            if !path.is_file() {
                errors.push(format!(
                    "profile '{}': missing requirement file '{requirement}'",
                    profile.id
                ));
            }
            match entries.iter().find(|entry| entry.path == *requirement) {
                None => errors.push(format!(
                    "profile '{}': requirement '{requirement}' is not in the dependency inventory",
                    profile.id
                )),
                Some(entry) => {
                    if entry.fixture_only {
                        errors.push(format!(
                            "profile '{}': requirement '{requirement}' cannot be fixture-only",
                            profile.id
                        ));
                    }
                    if !entry.audit_policy.iter().any(|gate| gate == "pip-audit") {
                        errors.push(format!(
                            "profile '{}': requirement '{requirement}' is not covered by pip-audit",
                            profile.id
                        ));
                    }
                    if let Some(entry_profile) = &entry.profile {
                        if entry_profile != &profile.id {
                            errors.push(format!(
                                "profile '{}': requirement '{requirement}' is inventoried under profile '{entry_profile}'",
                                profile.id
                            ));
                        }
                    }
                }
            }
        }
    }
    profiles
}

fn check_wheelhouse(
    root: &Path,
    document: &Value,
    profiles: &[Profile],
    errors: &mut Vec<String>,
) -> (Vec<String>, BTreeMap<String, Vec<String>>, BTreeSet<String>) {
    let mut expected_files: Vec<String> = Vec::new();
    let mut platforms_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut declared_packages: BTreeSet<String> = BTreeSet::new();
    let Some(wheelhouse) = document.get("wheelhouse") else {
        errors.push("inventory: missing wheelhouse object".to_string());
        return (expected_files, platforms_map, declared_packages);
    };
    let planner = option_string(wheelhouse.get("planner")).unwrap_or_default();
    if planner.is_empty() {
        errors.push("inventory wheelhouse: missing planner".to_string());
    }
    let mut actual_files: BTreeSet<String> = BTreeSet::new();
    if !planner.is_empty() {
        let planner_path = root.join(&planner);
        match fs::read_to_string(&planner_path) {
            Ok(text) => {
                let block_re = Regex::new(r"(?s)REQUIREMENTS\s*=\s*\((.*?)\)").expect("regex");
                match block_re.captures(&text) {
                    Some(captures) => {
                        let body = captures.get(1).map(|m| m.as_str()).unwrap_or("");
                        let file_re = Regex::new(r#"["']([^"']+\.txt)["']"#).expect("regex");
                        for capture in file_re.captures_iter(body) {
                            if let Some(name) = capture.get(1) {
                                actual_files.insert(name.as_str().to_string());
                            }
                        }
                    }
                    None => errors.push(format!(
                        "wheelhouse planner '{planner}' has no REQUIREMENTS tuple"
                    )),
                }
            }
            Err(error) => errors.push(format!(
                "wheelhouse planner '{planner}' cannot be read: {error}"
            )),
        }
    }
    let profile_ids = string_array(wheelhouse.get("profile"));
    if profile_ids.is_empty() {
        errors.push("inventory wheelhouse: missing profile list".to_string());
    }
    for profile_id in &profile_ids {
        match profiles.iter().find(|profile| profile.id == *profile_id) {
            None => errors.push(format!(
                "wheelhouse profile references unknown profile '{profile_id}'"
            )),
            Some(profile) => {
                for requirement in &profile.requirements {
                    if let Some(name) = Path::new(requirement)
                        .file_name()
                        .and_then(|value| value.to_str())
                    {
                        if !expected_files.iter().any(|item| item == name) {
                            expected_files.push(name.to_string());
                        }
                    }
                    if let Ok(text) = fs::read_to_string(root.join(requirement)) {
                        for name in requirement_names(&text) {
                            declared_packages.insert(name);
                        }
                    } else {
                        errors.push(format!(
                            "wheelhouse profile '{profile_id}': cannot read '{requirement}'"
                        ));
                    }
                }
            }
        }
    }
    let excluded_profiles = string_array(wheelhouse.get("optional_profiles_excluded"));
    for profile_id in &excluded_profiles {
        match profiles.iter().find(|profile| profile.id == *profile_id) {
            None => errors.push(format!(
                "wheelhouse optional_profiles_excluded references unknown profile '{profile_id}'"
            )),
            Some(profile) => {
                if profile_ids.iter().any(|item| item == profile_id) {
                    errors.push(format!(
                        "wheelhouse profile must not include excluded optional profile '{profile_id}'"
                    ));
                }
                for requirement in &profile.requirements {
                    if let Some(name) = Path::new(requirement)
                        .file_name()
                        .and_then(|value| value.to_str())
                    {
                        if actual_files.contains(name) {
                            errors.push(format!(
                                "wheelhouse planner REQUIREMENTS includes excluded optional profile '{profile_id}' file '{name}'"
                            ));
                        }
                    }
                }
            }
        }
    }
    if let Some(platforms) = wheelhouse.get("platforms").and_then(Value::as_object) {
        for (target, value) in platforms {
            let tags = string_array(Some(value));
            if tags.is_empty() {
                errors.push(format!(
                    "inventory wheelhouse platforms '{target}' has no wheel tags"
                ));
            }
            platforms_map.insert(target.clone(), tags);
        }
    } else {
        errors.push("inventory wheelhouse: missing platforms object".to_string());
    }
    if platforms_map.is_empty() {
        errors.push("inventory wheelhouse: no platform resolutions declared".to_string());
    }
    let actual_sorted = actual_files.into_iter().collect::<Vec<_>>();
    let expected_sorted = sorted(&expected_files);
    if actual_sorted != expected_sorted {
        errors.push(format!(
            "wheelhouse planner REQUIREMENTS {:?} differ from reviewed profile {:?}",
            actual_sorted, expected_sorted
        ));
    }
    (expected_files, platforms_map, declared_packages)
}

fn requirement_names(text: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.split(" #").next().unwrap_or(line).trim();
        if line.is_empty() || line.starts_with('-') {
            continue;
        }
        let name = normalize_package(line);
        if !name.is_empty() {
            names.insert(name);
        }
    }
    names
}

fn cargo_external_dependencies(text: &str) -> Result<BTreeSet<String>, String> {
    let value: toml::Value = toml::from_str(text).map_err(|error| error.to_string())?;
    let mut out = BTreeSet::new();
    for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(table) = value.get(section).and_then(toml::Value::as_table) {
            for (name, spec) in table {
                let is_path = spec
                    .as_table()
                    .map(|entry| entry.contains_key("path"))
                    .unwrap_or(false);
                if !is_path {
                    out.insert(normalize_package(name));
                }
            }
        }
    }
    if let Some(targets) = value.get("target").and_then(toml::Value::as_table) {
        for target in targets.values() {
            for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
                if let Some(table) = target.get(section).and_then(toml::Value::as_table) {
                    for (name, spec) in table {
                        let is_path = spec
                            .as_table()
                            .map(|entry| entry.contains_key("path"))
                            .unwrap_or(false);
                        if !is_path {
                            out.insert(normalize_package(name));
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

fn package_json_dependencies(text: &str) -> Result<BTreeSet<String>, String> {
    let value: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let mut out = BTreeSet::new();
    for section in [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
    ] {
        if let Some(object) = value.get(section).and_then(Value::as_object) {
            for name in object.keys() {
                out.insert(normalize_package(name));
            }
        }
    }
    Ok(out)
}

fn check_expected_dependencies(root: &Path, entry: &Entry, errors: &mut Vec<String>) {
    let Some(expected_list) = &entry.expected_external_dependencies else {
        return;
    };
    let path = root.join(&entry.path);
    let Some(filename) = path.file_name().and_then(|value| value.to_str()) else {
        return;
    };
    let actual = if filename == "Cargo.toml" {
        fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| cargo_external_dependencies(&text))
    } else if filename == "package.json" {
        fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| package_json_dependencies(&text))
    } else if filename.starts_with("requirements") && filename.ends_with(".txt") {
        fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .map(|text| requirement_names(&text))
    } else {
        return;
    };
    let actual = match actual {
        Ok(value) => value,
        Err(error) => {
            errors.push(format!(
                "dependency input '{}': cannot parse external dependency profile: {error}",
                entry.path
            ));
            return;
        }
    };
    let expected: BTreeSet<String> = expected_list
        .iter()
        .map(|name| normalize_package(name))
        .collect();
    let added: Vec<&String> = actual.difference(&expected).collect();
    let removed: Vec<&String> = expected.difference(&actual).collect();
    if !added.is_empty() || !removed.is_empty() {
        errors.push(format!(
            "dependency input '{}' changed its reviewed external dependency profile (added: [{}]; removed: [{}]); review and update security/audit/dependency-inventory.json",
            entry.path,
            added.iter().map(|item| item.as_str()).collect::<Vec<_>>().join(", "),
            removed.iter().map(|item| item.as_str()).collect::<Vec<_>>().join(", ")
        ));
    }
}

fn unquote(value: &str) -> String {
    value
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim()
        .to_string()
}

fn parse_dependabot(text: &str) -> (BTreeSet<(String, String)>, Vec<String>) {
    let mut entries = BTreeSet::new();
    let mut errors = Vec::new();
    let mut current_ecosystem: Option<String> = None;
    let mut current_directory: Option<String> = None;
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let content = trimmed.strip_prefix("- ").unwrap_or(trimmed);
        if let Some(rest) = content.strip_prefix("package-ecosystem:") {
            if let Some(ecosystem) = current_ecosystem.take() {
                entries.insert((
                    ecosystem,
                    current_directory.take().unwrap_or_else(|| "/".to_string()),
                ));
            }
            current_directory = None;
            current_ecosystem = Some(unquote(rest));
        } else if let Some(rest) = content.strip_prefix("directory:") {
            if current_ecosystem.is_some() {
                current_directory = Some(unquote(rest));
            }
        } else if let Some(rest) = content.strip_prefix("dependency-name:") {
            let name = unquote(rest);
            if name.is_empty() || name == "*" {
                errors.push(format!(
                    ".github/dependabot.yml: blanket dependency ignore '{name}' is not allowed"
                ));
            }
        }
    }
    if let Some(ecosystem) = current_ecosystem.take() {
        entries.insert((
            ecosystem,
            current_directory.take().unwrap_or_else(|| "/".to_string()),
        ));
    }
    (entries, errors)
}

fn check_dependabot(root: &Path, entries: &[Entry], errors: &mut Vec<String>) {
    let path = root.join(".github").join("dependabot.yml");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            errors.push(format!(".github/dependabot.yml cannot be read: {error}"));
            return;
        }
    };
    let (configured, ignore_errors) = parse_dependabot(&text);
    errors.extend(ignore_errors);
    let mut claimed: BTreeSet<(String, String)> = BTreeSet::new();
    for entry in entries {
        if entry.update_policy != "dependabot" {
            continue;
        }
        let Some(directory) = &entry.dependabot_directory else {
            errors.push(format!(
                "inventory input '{}': dependabot update_policy requires dependabot_directory",
                entry.path
            ));
            continue;
        };
        let ecosystem = entry.ecosystem.clone();
        if !configured.contains(&(ecosystem.clone(), directory.clone())) {
            errors.push(format!(
                "inventory input '{}': update ownership ({ecosystem}, {directory}) has no entry in .github/dependabot.yml",
                entry.path
            ));
        }
        claimed.insert((ecosystem, directory.clone()));
    }
    for (ecosystem, directory) in configured {
        if ecosystem == "github-actions" {
            continue;
        }
        if !claimed.contains(&(ecosystem.clone(), directory.clone())) {
            errors.push(format!(
                ".github/dependabot.yml entry ({ecosystem}, {directory}) is not claimed by any inventoried input"
            ));
        }
    }
}

fn discover_inputs(root: &Path) -> BTreeSet<String> {
    fn walk(base: &Path, current: &Path, out: &mut BTreeSet<String>) {
        let Ok(entries) = fs::read_dir(current) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|value| value.path()))
            .collect();
        paths.sort();
        for path in paths {
            let name = path
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            let Ok(relative) = path.strip_prefix(base) else {
                continue;
            };
            let relative_text = relative
                .components()
                .map(|component| component.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/");
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if metadata.file_type().is_dir() {
                if matches!(
                    name,
                    ".git"
                        | "target"
                        | "node_modules"
                        | ".cache"
                        | ".local"
                        | ".vibe"
                        | "work"
                        | "test-results"
                        | "opt"
                        | "dist"
                ) {
                    continue;
                }
                if relative_text == "botbook/book" || relative_text.starts_with("botbook/book/") {
                    continue;
                }
                walk(base, &path, out);
            } else if metadata.file_type().is_file() {
                let is_input = name == "Cargo.toml"
                    || name == "Cargo.lock"
                    || name == "package.json"
                    || name == "package-lock.json"
                    || (name.starts_with("requirements") && name.ends_with(".txt"));
                if is_input {
                    out.insert(relative_text);
                }
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(root, root, &mut out);
    out
}

fn workspace_members(root: &Path, errors: &mut Vec<String>) -> BTreeSet<String> {
    let manifest = root.join("Cargo.toml");
    let mut members = BTreeSet::new();
    let text = match fs::read_to_string(&manifest) {
        Ok(text) => text,
        Err(error) => {
            errors.push(format!("Cargo.toml cannot be read: {error}"));
            return members;
        }
    };
    let value: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            errors.push(format!("Cargo.toml cannot be parsed: {error}"));
            return members;
        }
    };
    if let Some(items) = value
        .get("workspace")
        .and_then(|workspace| workspace.get("members"))
        .and_then(toml::Value::as_array)
    {
        for item in items {
            if let Some(path) = item.as_str() {
                let normalized = path.trim_end_matches('/');
                members.insert(format!("{normalized}/Cargo.toml"));
            }
        }
    }
    members
}

fn check_inputs(root: &Path, entries: &[Entry], errors: &mut Vec<String>) -> Vec<String> {
    let mut missing_owners = Vec::new();
    let mut seen_paths = BTreeSet::new();
    for entry in entries {
        let label = if entry.path.is_empty() {
            "<unknown>".to_string()
        } else {
            entry.path.clone()
        };
        if !entry.path.is_empty() && !seen_paths.insert(entry.path.clone()) {
            errors.push(format!("inventory input '{label}': duplicate path"));
        }
        if !entry.path.is_empty() && !root.join(&entry.path).is_file() {
            errors.push(format!(
                "inventory input '{label}': listed path does not exist"
            ));
        }
        if entry.consumers.is_empty() {
            errors.push(format!(
                "inventory input '{label}': must record at least one consumer"
            ));
        }
        if invalid_owner(&entry.owner) {
            missing_owners.push(format!("{label}: missing owner decision"));
            errors.push(format!(
                "inventory input '{label}': missing owner decision (name an accountable owner)"
            ));
        }
        let has_reason = entry
            .rationale
            .as_deref()
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false);
        let has_review = entry
            .review_reference
            .as_deref()
            .map(|value| !value.trim().is_empty())
            .unwrap_or(false);
        if entry.update_policy == "excluded" && (!has_reason || !has_review) {
            errors.push(format!(
                "inventory input '{label}': excluded update policy requires rationale and review_reference"
            ));
        }
        if entry.audit_policy.is_empty() && (!has_reason || !has_review) {
            errors.push(format!(
                "inventory input '{label}': audit exclusion requires rationale and review_reference"
            ));
        }
        if entry.fixture_only && (!has_reason || !has_review) {
            errors.push(format!(
                "inventory input '{label}': fixture-only manifest requires rationale and review_reference"
            ));
        }
        if entry.update_policy == "dependabot"
            && entry
                .dependabot_directory
                .as_deref()
                .map(|value| value.trim().is_empty())
                .unwrap_or(true)
        {
            errors.push(format!(
                "inventory input '{label}': dependabot update policy requires dependabot_directory"
            ));
        }
        if entry.audit_policy.iter().any(|gate| gate == "osv-rust")
            && !entry.path.ends_with("Cargo.lock")
            && entry.resolved_by.is_none()
        {
            errors.push(format!(
                "inventory input '{label}': osv-rust manifest must name the lockfile in resolved_by"
            ));
        }
        if let Some(integrity) = &entry.integrity_manifest {
            if !root.join(integrity).is_file() {
                errors.push(format!(
                    "inventory input '{label}': integrity manifest '{integrity}' does not exist"
                ));
            }
        }
    }
    missing_owners.sort();
    missing_owners.dedup();

    let inventory_paths: BTreeSet<String> = entries
        .iter()
        .filter(|entry| !entry.path.is_empty())
        .map(|entry| entry.path.clone())
        .collect();
    let has_workspace_entry = entries
        .iter()
        .any(|entry| entry.path == "Cargo.toml" && entry.kind == "workspace");
    let members = workspace_members(root, errors);
    let discovered = discover_inputs(root);
    for candidate in discovered {
        if inventory_paths.contains(&candidate) {
            continue;
        }
        if has_workspace_entry && members.contains(&candidate) {
            continue;
        }
        errors.push(format!(
            "dependency input '{candidate}' has no disposition in security/audit/dependency-inventory.json; review ecosystem, purpose, product, owner and audit/update policy"
        ));
    }
    for member in members {
        if !root.join(&member).is_file() {
            errors.push(format!(
                "workspace member manifest '{member}' declared by Cargo.toml does not exist"
            ));
        }
    }
    for entry in entries {
        check_expected_dependencies(root, entry, errors);
    }
    missing_owners
}

fn check_release_notebooks(root: &Path, errors: &mut Vec<String>) {
    let path = root.join(".github").join("workflows").join("release.yml");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            errors.push(format!(".github/workflows/release.yml cannot be read: {error}"));
            return;
        }
    };
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let marker = "- name: Assemble the pythonbox";
    let parts: Vec<&str> = normalized.split(marker).skip(1).collect();
    if parts.len() < 2 {
        errors.push(
            ".github/workflows/release.yml: expected Linux and Windows Assemble the pythonbox steps"
                .to_string(),
        );
        return;
    }
    let blocks: Vec<&str> = parts
        .iter()
        .map(|part| part.split("\n      - name:").next().unwrap_or(*part))
        .collect();
    let linux_block = blocks
        .iter()
        .find(|block| block.contains("ROOT=\"dist/botmodels-pythonbox\""))
        .copied()
        .unwrap_or(blocks[0]);
    let windows_block = blocks
        .iter()
        .find(|block| block.contains("$root = 'dist\\botmodels-pythonbox'"))
        .copied()
        .or_else(|| blocks.get(1).copied())
        .unwrap_or(blocks[0]);
    for (platform, block) in [("linux", linux_block), ("windows", windows_block)] {
        let normalized_block = block.replace('\\', "/");
        if !normalized_block.contains("botmodels/requirements-jupyter.txt") {
            errors.push(format!(
                ".github/workflows/release.yml: {platform} pythonbox assembly does not copy reviewed botmodels/requirements-jupyter.txt"
            ));
        }
        let inline_linux = block.lines().any(|line| {
            line.contains("requirements-jupyter.txt")
                && (line.contains("cat >") || line.contains("> \"$ROOT/requirements-jupyter.txt\""))
        });
        let inline_windows = block
            .lines()
            .any(|line| line.contains("Set-Content") && line.contains("requirements-jupyter.txt"));
        if inline_linux || inline_windows {
            errors.push(format!(
                ".github/workflows/release.yml: {platform} pythonbox assembly still generates an inline requirements-jupyter.txt; use the single reviewed source"
            ));
        }
    }
    let jupyter = root.join("botmodels").join("requirements-jupyter.txt");
    match fs::read_to_string(&jupyter) {
        Ok(content) => {
            let names = requirement_names(&content);
            for expected in ["ipykernel", "jupyterlab", "notebook"] {
                if !names.contains(expected) {
                    errors.push(format!(
                        "botmodels/requirements-jupyter.txt: missing optional package '{expected}'"
                    ));
                }
            }
        }
        Err(error) => errors.push(format!(
            "botmodels/requirements-jupyter.txt cannot be read: {error}"
        )),
    }
}

fn check_wheelhouse_manifest(
    path: &Path,
    expected_files: &[String],
    platforms_map: &BTreeMap<String, Vec<String>>,
    declared_packages: &BTreeSet<String>,
    errors: &mut Vec<String>,
) {
    let label = format!("wheelhouse manifest {}", path.display());
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            errors.push(format!("{label}: cannot be read: {error}"));
            return;
        }
    };
    let document: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            errors.push(format!("{label}: invalid JSON: {error}"));
            return;
        }
    };
    let target = document
        .get("target")
        .and_then(Value::as_str)
        .unwrap_or("");
    let Some(expected_platforms) = platforms_map.get(target) else {
        errors.push(format!(
            "{label}: target '{target}' is not declared in the reviewed wheelhouse platforms"
        ));
        return;
    };
    let platforms = string_array(document.get("platforms"));
    if sorted(&platforms) != sorted(expected_platforms) {
        errors.push(format!(
            "{label}: resolved platforms {:?} differ from reviewed target '{target}' {:?}",
            sorted(&platforms),
            sorted(expected_platforms)
        ));
    }
    let requirements = string_array(document.get("requirements"));
    let expected_sorted = sorted(expected_files);
    if sorted(&requirements) != expected_sorted {
        errors.push(format!(
            "{label}: resolved requirements {:?} differ from declared wheelhouse profile {:?}",
            sorted(&requirements),
            expected_sorted
        ));
    }
    let Some(wheels) = document.get("wheels").and_then(Value::as_array) else {
        errors.push(format!("{label}: missing wheels inventory"));
        return;
    };
    let mut resolved_packages = BTreeSet::new();
    for wheel in wheels {
        let filename = wheel
            .get("filename")
            .and_then(Value::as_str)
            .or_else(|| wheel.as_str())
            .unwrap_or("");
        if filename.is_empty() {
            errors.push(format!("{label}: wheel entry without filename"));
            continue;
        }
        let lower = filename.to_ascii_lowercase();
        if lower.starts_with("nvidia_") || lower.starts_with("nvidia-") || lower.contains("cuda") {
            errors.push(format!(
                "{label}: CPU-tier invariant violated by CUDA wheel '{filename}'"
            ));
        }
        let distribution = lower
            .split('-')
            .next()
            .unwrap_or("")
            .replace('_', "-");
        resolved_packages.insert(distribution);
    }
    for package in declared_packages {
        if !resolved_packages.contains(package) {
            errors.push(format!(
                "{label}: resolved wheels do not include declared profile package '{package}'"
            ));
        }
    }
}

fn check_workflows(root: &Path, entries: &[Entry], errors: &mut Vec<String>) -> Vec<String> {
    let mut osv_rust = Vec::new();
    let mut osv_npm = Vec::new();
    let mut pip = Vec::new();
    for entry in entries {
        if entry.fixture_only {
            continue;
        }
        for gate in &entry.audit_policy {
            if gate == "osv-rust" && entry.path.ends_with("Cargo.lock") {
                osv_rust.push(entry.path.clone());
            } else if gate == "osv-npm" && entry.path.ends_with("package-lock.json") {
                osv_npm.push(entry.path.clone());
            } else if gate == "pip-audit" && entry.ecosystem == "pip" {
                pip.push(entry.path.clone());
            }
        }
    }
    osv_rust.sort();
    osv_rust.dedup();
    osv_npm.sort();
    osv_npm.dedup();
    pip.sort();
    pip.dedup();
    let mut expected_osv = Vec::new();
    if !osv_rust.is_empty() {
        expected_osv.push(osv_rust);
    }
    if !osv_npm.is_empty() {
        expected_osv.push(osv_npm);
    }
    let mut checked = Vec::new();
    for (label, relative) in WORKFLOW_INPUTS {
        let path = root.join(relative);
        match fs::read_to_string(&path) {
            Ok(text) => {
                checked.push(label.to_string());
                errors.extend(audit_inputs::audit_coverage_errors(
                    label,
                    &text,
                    &expected_osv,
                    &pip,
                ));
            }
            Err(error) => errors.push(format!(
                "{label}: cannot read workflow manifest {relative}: {error}"
            )),
        }
    }
    checked
}

fn run_checks(
    root: &Path,
    inventory_path: &Path,
    wheelhouse_manifests: &[PathBuf],
) -> Result<(Value, Vec<Entry>, Vec<Profile>, Vec<String>, Vec<String>, String), String> {
    let text = fs::read_to_string(inventory_path)
        .map_err(|error| format!("cannot read {}: {error}", inventory_path.display()))?;
    let document: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{}: invalid JSON: {error}", inventory_path.display()))?;
    let mut errors = Vec::new();
    if document.get("schema").and_then(Value::as_str) != Some(SCHEMA_INVENTORY) {
        errors.push(format!(
            "inventory: schema must be {SCHEMA_INVENTORY}"
        ));
    }
    if document.get("issue").and_then(Value::as_u64) != Some(4164) {
        errors.push("inventory: issue must be 4164".to_string());
    }
    let reviewed_revision = option_string(document.get("reviewed_revision")).unwrap_or_default();
    if reviewed_revision.trim().is_empty() {
        errors.push("inventory: missing reviewed_revision".to_string());
    }
    if option_string(document.get("reviewed_at"))
        .map(|value| value.trim().is_empty())
        .unwrap_or(true)
    {
        errors.push("inventory: missing reviewed_at".to_string());
    }
    let entries = parse_entries(&document, &mut errors);
    let profiles = parse_profiles(&document, &entries, root, &mut errors);
    let (expected_wheelhouse_files, platforms_map, declared_packages) =
        check_wheelhouse(root, &document, &profiles, &mut errors);
    let _missing_owners = check_inputs(root, &entries, &mut errors);
    check_dependabot(root, &entries, &mut errors);
    let checked_labels = check_workflows(root, &entries, &mut errors);
    check_release_notebooks(root, &mut errors);
    for manifest in wheelhouse_manifests {
        check_wheelhouse_manifest(
            manifest,
            &expected_wheelhouse_files,
            &platforms_map,
            &declared_packages,
            &mut errors,
        );
    }
    Ok((document, entries, profiles, errors, checked_labels, reviewed_revision))
}

fn build_report(
    document: &Value,
    entries: &[Entry],
    profiles: &[Profile],
    errors: &[String],
    checked_labels: &[String],
) -> Value {
    let mut by_ecosystem: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_purpose: BTreeMap<String, u64> = BTreeMap::new();
    let mut fixture_by_ecosystem: BTreeMap<String, u64> = BTreeMap::new();
    let mut fixture_by_purpose: BTreeMap<String, u64> = BTreeMap::new();
    let mut missing_owners = Vec::new();
    let mut reviewed_total = 0u64;
    let mut fixture_total = 0u64;
    for entry in entries {
        let label = if entry.path.is_empty() {
            "<unknown>".to_string()
        } else {
            entry.path.clone()
        };
        if invalid_owner(&entry.owner) {
            missing_owners.push(format!("{label}: missing owner decision"));
        }
        if entry.fixture_only {
            fixture_total += 1;
            *fixture_by_ecosystem.entry(entry.ecosystem.clone()).or_insert(0) += 1;
            *fixture_by_purpose.entry(entry.purpose.clone()).or_insert(0) += 1;
        } else {
            reviewed_total += 1;
            *by_ecosystem.entry(entry.ecosystem.clone()).or_insert(0) += 1;
            *by_purpose.entry(entry.purpose.clone()).or_insert(0) += 1;
        }
    }
    missing_owners.sort();
    missing_owners.dedup();
    let reviewed_revision = option_string(document.get("reviewed_revision")).unwrap_or_default();
    let profiles_json: Vec<Value> = profiles
        .iter()
        .map(|profile| {
            json!({
                "id": profile.id,
                "requirements": profile.requirements,
                "optional": profile.optional,
                "platforms": profile.platforms
            })
        })
        .collect();
    let dispositions: Vec<Value> = entries
        .iter()
        .map(|entry| {
            json!({
                "path": entry.path,
                "ecosystem": entry.ecosystem,
                "purpose": entry.purpose,
                "product": entry.product,
                "owner": entry.owner,
                "fixture_only": entry.fixture_only,
                "audit_policy": entry.audit_policy,
                "update_policy": entry.update_policy
            })
        })
        .collect();
    let status = if errors.is_empty() { "pass" } else { "fail" };
    json!({
        "schema": SCHEMA_REPORT,
        "issue": 4164,
        "status": status,
        "reviewed_revision": reviewed_revision,
        "counts": {
            "total_inputs": entries.len(),
            "reviewed_inputs": reviewed_total,
            "fixture_only_inputs": fixture_total,
            "by_ecosystem": by_ecosystem,
            "by_purpose": by_purpose,
            "fixture_by_ecosystem": fixture_by_ecosystem,
            "fixture_by_purpose": fixture_by_purpose,
            "missing_owner_decisions": missing_owners.len()
        },
        "missing_owner_decisions": missing_owners,
        "workflows_checked": checked_labels,
        "profiles": profiles_json,
        "dispositions": dispositions,
        "problems": errors
    })
}

struct TempCleanup {
    path: PathBuf,
}
impl Drop for TempCleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn create_temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let base = env::temp_dir();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    for attempt in 0..100u32 {
        let path = base.join(format!(
            "{prefix}-{}-{}-{}",
            process::id(),
            nanos,
            attempt
        ));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
    }
    Err("cannot create temporary directory".to_string())
}

fn write_fixture(root: &Path, relative: &str, content: &str) -> Result<(), String> {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    fs::write(&path, content).map_err(|error| format!("{}: {error}", path.display()))
}

fn fixture_document() -> Value {
    json!({
        "schema": SCHEMA_INVENTORY,
        "issue": 4164,
        "reviewed_revision": "self-test-revision",
        "reviewed_at": "2026-12-16",
        "profiles": [
            {"id": "base", "requirements": ["botmodels/requirements.txt"], "optional": false, "default": true, "platforms": ["linux", "windows"]},
            {"id": "barcode", "requirements": ["botmodels/requirements-barcode.txt"], "optional": true, "extends": "base", "platforms": ["linux", "windows"]},
            {"id": "jupyter", "requirements": ["botmodels/requirements-jupyter.txt"], "optional": true, "extends": "base", "platforms": ["linux", "windows"]}
        ],
        "wheelhouse": {
            "planner": "botmodels/scripts/wheelhouse.py",
            "profile": ["base", "barcode"],
            "platforms": {"linux": ["manylinux_2_28_x86_64"], "windows": ["win_amd64"]},
            "optional_profiles_excluded": ["jupyter"]
        },
        "inputs": [
            {
                "path": "Cargo.toml", "ecosystem": "cargo", "kind": "workspace", "purpose": "runtime",
                "product": "platform", "owner": "@test-owner", "audit_policy": ["cargo-deny", "osv-rust"],
                "update_policy": "dependabot", "dependabot_directory": "/",
                "review_reference": "https://example.invalid/4164", "consumers": [".github/workflows/security.yml"],
                "resolved_by": "Cargo.lock"
            },
            {
                "path": "Cargo.lock", "ecosystem": "cargo", "kind": "lockfile", "purpose": "runtime",
                "product": "platform", "owner": "@test-owner", "audit_policy": ["cargo-deny", "osv-rust"],
                "update_policy": "dependabot", "dependabot_directory": "/",
                "review_reference": "https://example.invalid/4164", "consumers": [".github/workflows/security.yml"]
            },
            {
                "path": "botmodels/requirements.txt", "ecosystem": "pip", "kind": "requirements", "purpose": "runtime",
                "product": "botmodels", "owner": "@test-owner", "audit_policy": ["pip-audit"],
                "update_policy": "dependabot", "dependabot_directory": "/botmodels",
                "review_reference": "https://example.invalid/4164", "consumers": [".github/workflows/security.yml"],
                "profile": "base"
            },
            {
                "path": "botmodels/requirements-barcode.txt", "ecosystem": "pip", "kind": "requirements", "purpose": "optional",
                "product": "botmodels", "owner": "@test-owner", "audit_policy": ["pip-audit"],
                "update_policy": "dependabot", "dependabot_directory": "/botmodels",
                "review_reference": "https://example.invalid/4164", "consumers": [".github/workflows/security.yml"],
                "profile": "barcode", "optional_of": "base", "expected_external_dependencies": ["pyzbar"]
            },
            {
                "path": "botmodels/requirements-jupyter.txt", "ecosystem": "pip", "kind": "requirements", "purpose": "optional",
                "product": "botmodels", "owner": "@test-owner", "audit_policy": ["pip-audit"],
                "update_policy": "dependabot", "dependabot_directory": "/botmodels",
                "review_reference": "https://example.invalid/4164", "consumers": [".github/workflows/security.yml"],
                "profile": "jupyter", "optional_of": "base",
                "expected_external_dependencies": ["ipykernel", "jupyterlab", "notebook"]
            },
            {
                "path": "botbook/site/package.json", "ecosystem": "npm", "kind": "manifest", "purpose": "build",
                "product": "botbook", "owner": "@test-owner", "audit_policy": ["osv-npm"],
                "update_policy": "dependabot", "dependabot_directory": "/botbook/site",
                "review_reference": "https://example.invalid/4164", "consumers": [".github/workflows/security.yml"]
            },
            {
                "path": "botbook/site/package-lock.json", "ecosystem": "npm", "kind": "lockfile", "purpose": "build",
                "product": "botbook", "owner": "@test-owner", "audit_policy": ["osv-npm"],
                "update_policy": "dependabot", "dependabot_directory": "/botbook/site",
                "review_reference": "https://example.invalid/4164", "consumers": [".github/workflows/security.yml"]
            },
            {
                "path": "desktop/windows/incus-wsl/Cargo.toml", "ecosystem": "cargo", "kind": "manifest", "purpose": "build",
                "product": "desktop-windows-helper", "owner": "@test-owner", "audit_policy": [],
                "update_policy": "excluded", "rationale": "helper has no external dependencies",
                "review_reference": "https://example.invalid/4164", "consumers": ["none"],
                "expected_external_dependencies": []
            },
            {
                "path": "fixtures/example/package.json", "ecosystem": "npm", "kind": "manifest", "purpose": "template",
                "product": "templates", "owner": "@test-owner", "audit_policy": [],
                "update_policy": "excluded", "rationale": "approved fixture-only metadata",
                "review_reference": "https://example.invalid/4164", "consumers": ["fixture only"],
                "fixture_only": true, "expected_external_dependencies": []
            }
        ]
    })
}

fn fixture_workflows() -> String {
    r#"jobs:
  audit:
    steps:
      - name: scan
        run: |
          set -euo pipefail
          osv-scanner scan source --lockfile Cargo.lock --format json --output-file /tmp/r.json || true
          osv-scanner scan source \
            --lockfile botbook/site/package-lock.json \
            --format json --output-file /tmp/n.json || true
          /tmp/audit-venv/bin/pip-audit \
            --requirement botmodels/requirements.txt \
            --requirement botmodels/requirements-barcode.txt \
            --requirement botmodels/requirements-jupyter.txt \
            --progress-spinner off || true
"#
    .to_string()
}

fn fixture_release() -> String {
    r#"jobs:
  linux:
    steps:
      - name: Assemble the pythonbox
        run: |
          ROOT="dist/botmodels-pythonbox"
          cp botmodels/requirements.txt botmodels/requirements-barcode.txt \
            botmodels/requirements-jupyter.txt "$ROOT/"
      - name: Smoke test the box
        run: echo linux
  windows:
    steps:
      - name: Assemble the pythonbox
        shell: pwsh
        run: |
          $root = 'dist\botmodels-pythonbox'
          Copy-Item botmodels\requirements.txt, botmodels\requirements-barcode.txt, botmodels\requirements-jupyter.txt $root
      - name: Smoke test the box
        run: echo windows
"#
    .to_string()
}

fn write_fixture_repo(root: &Path, document: &Value) -> Result<(), String> {
    let inventory = serde_json::to_string_pretty(document).map_err(|error| error.to_string())?;
    write_fixture(root, "security/audit/dependency-inventory.json", &inventory)?;
    write_fixture(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"app\"]\nresolver = \"2\"\n",
    )?;
    write_fixture(root, "Cargo.lock", "version = 4\n")?;
    write_fixture(
        root,
        "app/Cargo.toml",
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )?;
    write_fixture(root, "botmodels/requirements.txt", "fastapi==0.133.0\nrequests>=2.33.0\n")?;
    write_fixture(root, "botmodels/requirements-barcode.txt", "pyzbar==0.1.9\n")?;
    write_fixture(
        root,
        "botmodels/requirements-jupyter.txt",
        "jupyterlab>=4.2\nnotebook>=7.2\nipykernel>=6.29\n",
    )?;
    write_fixture(
        root,
        "botmodels/scripts/wheelhouse.py",
        "REQUIREMENTS = (\n    ROOT / \"requirements.txt\",\n    ROOT / \"requirements-barcode.txt\",\n)\n",
    )?;
    write_fixture(
        root,
        "botbook/site/package.json",
        "{\"name\":\"site\",\"version\":\"0.1.0\"}\n",
    )?;
    write_fixture(
        root,
        "botbook/site/package-lock.json",
        "{\"name\":\"site\",\"lockfileVersion\":3,\"packages\":{}}\n",
    )?;
    write_fixture(
        root,
        "desktop/windows/incus-wsl/Cargo.toml",
        "[package]\nname = \"incus\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )?;
    write_fixture(root, "fixtures/example/package.json", "{\"name\":\"fixture\"}\n")?;
    let workflows = fixture_workflows();
    write_fixture(root, ".github/workflows/security.yml", &workflows)?;
    write_fixture(root, ".forgejo/workflows/security.yml", &workflows)?;
    write_fixture(root, ".github/workflows/advisory-draft.yml", &workflows)?;
    write_fixture(root, ".forgejo/workflows/advisory-draft.yml", &workflows)?;
    write_fixture(root, ".github/workflows/release.yml", &fixture_release())?;
    write_fixture(
        root,
        ".github/dependabot.yml",
        "version: 2\nupdates:\n  - package-ecosystem: cargo\n    directory: \"/\"\n  - package-ecosystem: pip\n    directory: \"/botmodels\"\n  - package-ecosystem: npm\n    directory: \"/botbook/site\"\n",
    )?;
    Ok(())
}

fn self_test() -> Result<bool, String> {
    let tmp = create_temp_dir("gb-dependency-audit-selftest")?;
    let _cleanup = TempCleanup { path: tmp.clone() };
    let document = fixture_document();
    write_fixture_repo(&tmp, &document)?;
    let inventory = tmp.join("security/audit/dependency-inventory.json");
    let baseline = run_checks(&tmp, &inventory, &[])?;
    if !baseline.3.is_empty() {
        println!("self-test: clean fixture unexpectedly failed:");
        for error in &baseline.3 {
            println!("  {error}");
        }
        return Ok(false);
    }
    let report = build_report(&baseline.0, &baseline.1, &baseline.2, &baseline.3, &baseline.4);
    let counts = &report["counts"];
    if counts["fixture_only_inputs"].as_u64() != Some(1)
        || counts["by_ecosystem"]["cargo"].as_u64() != Some(3)
        || counts["by_ecosystem"]["pip"].as_u64() != Some(3)
        || counts["by_ecosystem"]["npm"].as_u64() != Some(2)
        || counts["by_purpose"]["optional"].as_u64() != Some(2)
    {
        println!("self-test: report counts/per-fixture separation failed: {counts}");
        return Ok(false);
    }

    // A new nested lockfile needs a disposition.
    write_fixture(&tmp, "extra/lock/Cargo.lock", "version = 4\n")?;
    let nested = run_checks(&tmp, &inventory, &[])?;
    if !nested
        .3
        .iter()
        .any(|error| error.contains("extra/lock/Cargo.lock") && error.contains("no disposition"))
    {
        println!("self-test: new nested lockfile was not flagged");
        return Ok(false);
    }
    let _ = fs::remove_dir_all(tmp.join("extra"));

    // A standalone project gaining its first external dependency needs review.
    let helper = tmp.join("desktop/windows/incus-wsl/Cargo.toml");
    let helper_text = fs::read_to_string(&helper).map_err(|error| error.to_string())?;
    fs::write(
        &helper,
        format!("{helper_text}\n[dependencies]\nserde = \"1\"\n"),
    )
    .map_err(|error| error.to_string())?;
    let standalone = run_checks(&tmp, &inventory, &[])?;
    if !standalone
        .3
        .iter()
        .any(|error| error.contains("desktop/windows/incus-wsl/Cargo.toml")
            && error.contains("external dependency profile"))
    {
        println!("self-test: standalone project gaining first external dependency was not flagged");
        return Ok(false);
    }
    fs::write(&helper, helper_text).map_err(|error| error.to_string())?;

    // Missing path on one host named; a comment cannot satisfy it.
    let fj = tmp.join(".forgejo/workflows/security.yml");
    let fj_text = fs::read_to_string(&fj).map_err(|error| error.to_string())?;
    let comment_only = fj_text.replace(
        "--lockfile botbook/site/package-lock.json",
        "# --lockfile botbook/site/package-lock.json",
    );
    fs::write(&fj, comment_only).map_err(|error| error.to_string())?;
    let host_drift = run_checks(&tmp, &inventory, &[])?;
    if !host_drift.3.iter().any(|error| {
        error.contains("forgejo security") && error.contains("botbook/site/package-lock.json")
    }) {
        println!("self-test: missing path on one host / comment path was not named");
        return Ok(false);
    }

    // Reordering and wrapping preserve equality on the draft workflow.
    let reordered = fj_text
        .replace(
            "--requirement botmodels/requirements.txt \\\n            --requirement botmodels/requirements-barcode.txt \\\n            --requirement botmodels/requirements-jupyter.txt \\",
            "--requirement botmodels/requirements-jupyter.txt --requirement botmodels/requirements.txt \\\n            --requirement botmodels/requirements-barcode.txt \\",
        );
    fs::write(&fj, &reordered).map_err(|error| error.to_string())?;
    let reordered_errors = run_checks(&tmp, &inventory, &[])?;
    if !reordered_errors.3.is_empty() {
        println!("self-test: reordering/wrapping changed equality");
        return Ok(false);
    }

    // Missing path in a draft workflow is named.
    let draft = tmp.join(".github/workflows/advisory-draft.yml");
    let draft_text = fs::read_to_string(&draft).map_err(|error| error.to_string())?;
    fs::write(
        &draft,
        draft_text.replace("--lockfile botbook/site/package-lock.json", ""),
    )
    .map_err(|error| error.to_string())?;
    let draft_missing = run_checks(&tmp, &inventory, &[])?;
    if !draft_missing.3.iter().any(|error| {
        error.contains("github advisory-draft") && error.contains("botbook/site/package-lock.json")
    }) {
        println!("self-test: missing path in draft workflow was not named");
        return Ok(false);
    }
    fs::write(&fj, &fj_text).map_err(|error| error.to_string())?;
    fs::write(&draft, &draft_text).map_err(|error| error.to_string())?;

    // Missing owner decision fails closed and appears in the report.
    let mut bad_owner = fixture_document();
    if let Some(inputs) = bad_owner.get_mut("inputs").and_then(Value::as_array_mut) {
        if let Some(first) = inputs.first_mut() {
            first["owner"] = json!("");
        }
    }
    let bad_owner_path = tmp.join("bad-owner.json");
    fs::write(
        &bad_owner_path,
        serde_json::to_string_pretty(&bad_owner).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    let bad_owner_result = run_checks(&tmp, &bad_owner_path, &[])?;
    let bad_report = build_report(
        &bad_owner_result.0,
        &bad_owner_result.1,
        &bad_owner_result.2,
        &bad_owner_result.3,
        &bad_owner_result.4,
    );
    if !bad_owner_result
        .3
        .iter()
        .any(|error| error.contains("missing owner decision"))
        || bad_report["missing_owner_decisions"]
            .as_array()
            .map(|items| items.is_empty())
            .unwrap_or(true)
    {
        println!("self-test: missing owner decision did not fail closed/report");
        return Ok(false);
    }

    println!("self-test: clean inventory, fixture separation, nested lockfile, standalone dependency review, host/draft input drift, comment path, reorder/wrap, owner decision cases PASS");
    Ok(true)
}

fn usage() -> &'static str {
    "usage: check-dependency-audit [-h] [--root ROOT] [--inventory INVENTORY] [--report REPORT] [--wheelhouse-manifest FILE]... [--self-test]"
}

fn usage_error(message: &str) -> ExitCode {
    eprintln!("{}", usage());
    eprintln!("check-dependency-audit: error: {message}");
    ExitCode::from(2)
}

fn print_help() {
    println!("{}", usage());
    println!();
    println!("Offline dependency-audit coverage inventory checker (#4164).");
    println!();
    println!("options:");
    println!("  -h, --help                 show this help message and exit");
    println!("  --root ROOT                repository checkout root");
    println!("  --inventory INVENTORY      dependency inventory JSON");
    println!("  --report REPORT            write the sanitized coverage summary JSON");
    println!("  --wheelhouse-manifest FILE compare a resolved wheelhouse manifest (repeatable)");
    println!("  --self-test                synthetic fail-closed cases");
}

fn run(args: &[String]) -> ExitCode {
    let default_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut root = default_root;
    let mut inventory: Option<PathBuf> = None;
    let mut report: Option<PathBuf> = None;
    let mut wheelhouse_manifests: Vec<PathBuf> = Vec::new();
    let mut self_test_flag = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--self-test" {
            self_test_flag = true;
        } else if arg == "-h" || arg == "--help" {
            print_help();
            return ExitCode::SUCCESS;
        } else if arg == "--root"
            || arg == "--inventory"
            || arg == "--report"
            || arg == "--wheelhouse-manifest"
        {
            index += 1;
            let Some(value) = args.get(index) else {
                return usage_error(&format!("argument {arg}: expected one argument"));
            };
            match arg.as_str() {
                "--root" => root = PathBuf::from(value),
                "--inventory" => inventory = Some(PathBuf::from(value)),
                "--report" => report = Some(PathBuf::from(value)),
                _ => wheelhouse_manifests.push(PathBuf::from(value)),
            }
        } else if let Some(value) = arg.strip_prefix("--root=") {
            root = PathBuf::from(value);
        } else if let Some(value) = arg.strip_prefix("--inventory=") {
            inventory = Some(PathBuf::from(value));
        } else if let Some(value) = arg.strip_prefix("--report=") {
            report = Some(PathBuf::from(value));
        } else if let Some(value) = arg.strip_prefix("--wheelhouse-manifest=") {
            wheelhouse_manifests.push(PathBuf::from(value));
        } else {
            return usage_error(&format!("unrecognized arguments: {arg}"));
        }
        index += 1;
    }

    if self_test_flag {
        return match self_test() {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(error) => {
                eprintln!("self-test error: {error}");
                ExitCode::FAILURE
            }
        };
    }

    let inventory_path = inventory
        .unwrap_or_else(|| root.join("security").join("audit").join("dependency-inventory.json"));
    let result = match run_checks(&root, &inventory_path, &wheelhouse_manifests) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("check-dependency-audit: {error}");
            return ExitCode::FAILURE;
        }
    };
    let (document, entries, profiles, errors, checked_labels, _reviewed_revision) = result;
    let report_value = build_report(&document, &entries, &profiles, &errors, &checked_labels);
    if let Some(path) = report {
        let serialized = match serde_json::to_string_pretty(&report_value) {
            Ok(text) => format!("{text}\n"),
            Err(error) => {
                eprintln!("check-dependency-audit: cannot serialize report: {error}");
                return ExitCode::FAILURE;
            }
        };
        if let Err(error) = fs::write(&path, serialized) {
            eprintln!(
                "check-dependency-audit: cannot write report {}: {error}",
                path.display()
            );
            return ExitCode::FAILURE;
        }
    }
    if !errors.is_empty() {
        for error in &errors {
            println!("error: {error}");
        }
        println!("\n{} dependency-audit coverage violation(s)", errors.len());
        return ExitCode::FAILURE;
    }
    let counts = &report_value["counts"];
    println!(
        "dependency audit coverage: {} reviewed inputs (+{} fixture-only), reviewed revision {}",
        counts["reviewed_inputs"],
        counts["fixture_only_inputs"],
        report_value["reviewed_revision"].as_str().unwrap_or("")
    );
    println!(
        "  by ecosystem: {}",
        counts["by_ecosystem"]
    );
    println!(
        "  by purpose: {}",
        counts["by_purpose"]
    );
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    run(&env::args().skip(1).collect::<Vec<String>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_name_normalization_and_requirement_parsing() {
        assert_eq!(normalize_package("Email_Validator>=2.2.0"), "email-validator");
        let names = requirement_names(
            "# comment\nfastapi==0.133.0\nemail-validator>=2.2.0\nuvicorn[standard]==0.30.6\n",
        );
        assert!(names.contains("fastapi"));
        assert!(names.contains("email-validator"));
        assert!(names.contains("uvicorn"));
    }

    #[test]
    fn release_inline_manifests_are_rejected() {
        let tmp = create_temp_dir("gb-dependency-audit-release").unwrap();
        let _cleanup = TempCleanup { path: tmp.clone() };
        write_fixture(
            &tmp,
            "botmodels/requirements-jupyter.txt",
            "jupyterlab>=4.2\nnotebook>=7.2\nipykernel>=6.29\n",
        )
        .unwrap();
        write_fixture(
            &tmp,
            ".github/workflows/release.yml",
            &fixture_release().replace(
                "Copy-Item botmodels\\requirements.txt, botmodels\\requirements-barcode.txt, botmodels\\requirements-jupyter.txt $root",
                "@('jupyterlab>=4.2') | Set-Content (Join-Path $root 'requirements-jupyter.txt')",
            ),
        )
        .unwrap();
        let mut errors = Vec::new();
        check_release_notebooks(&tmp, &mut errors);
        assert!(errors.iter().any(|error| error.contains("requirements-jupyter.txt")));
    }

    #[test]
    fn wheelhouse_manifest_compares_profile_and_platforms() {
        let tmp = create_temp_dir("gb-dependency-audit-wheelhouse").unwrap();
        let _cleanup = TempCleanup { path: tmp.clone() };
        let manifest = tmp.join("wheelhouse-manifest.json");
        fs::write(
            &manifest,
            r#"{"target":"linux","platforms":["win_amd64"],"requirements":["requirements.txt"],"wheels":[{"filename":"fastapi-0.133.0-py3-none-any.whl"}]}"#,
        )
        .unwrap();
        let mut platforms = BTreeMap::new();
        platforms.insert(
            "linux".to_string(),
            vec!["manylinux_2_28_x86_64".to_string()],
        );
        let declared: BTreeSet<String> = ["fastapi", "pyzbar"]
            .iter()
            .map(|name| (*name).to_string())
            .collect();
        let mut errors = Vec::new();
        check_wheelhouse_manifest(
            &manifest,
            &["requirements.txt".to_string(), "requirements-barcode.txt".to_string()],
            &platforms,
            &declared,
            &mut errors,
        );
        assert!(errors.iter().any(|error| error.contains("platforms")));
        assert!(errors.iter().any(|error| error.contains("requirements")));
        assert!(errors.iter().any(|error| error.contains("pyzbar")));
    }
}

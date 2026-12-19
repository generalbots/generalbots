//! Reviewed, bounded offline CPU test runner for BotModels (#4168).
//!
//! Runs the 13 tracked `botmodels/tests/test_*.py` files with pytest (which
//! collects both unittest classes and plain pytest functions), parses only the
//! JUnit XML summary, and prints sanitized per-file/total counts and reasons.
//! No test path is discovered and executed: the reviewed selection lives in
//! `botmodels/tests/offline-profile.json`.
//!
//! Usage:
//!   check-botmodels-tests --self-test
//!   check-botmodels-tests --python /tmp/botmodels-test-venv/bin/python --profile cpu --group all --json
//!   check-botmodels-tests --list
//!   check-botmodels-tests --verify-ci

use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const VERSION: &str = "1";
const PROFILE_PATH: &str = "botmodels/tests/offline-profile.json";
const GITHUB_WORKFLOW: &str = ".github/workflows/ci.yml";
const FORGEJO_WORKFLOW: &str = ".forgejo/workflows/botmodels.yml";
const EXPECTED_FILES: usize = 13;
const EXPECTED_DEFINITIONS: usize = 103;
const MAX_XML_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
struct OptionalSpec {
    name: String,
    allowed_skip_reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileSpec {
    path: String,
    style: String,
    classification: String,
    expected_definitions: usize,
    imports: Vec<String>,
    required_cases: Vec<String>,
    optional_cases: Vec<OptionalSpec>,
}

#[derive(Clone, Debug)]
struct Profile {
    schema: u64,
    issue: u64,
    profile: String,
    python: String,
    requirements: String,
    working_directory: String,
    timeout_seconds: u64,
    max_rss_mib: u64,
    offline_env: BTreeMap<String, String>,
    groups: BTreeMap<String, Vec<String>>,
    files: Vec<FileSpec>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum CaseStatus {
    Passed,
    Skipped,
    Failed,
    Errored,
}

#[derive(Clone, Debug)]
struct ParsedCase {
    classname: String,
    name: String,
    status: CaseStatus,
    reason: Option<String>,
}

#[derive(Clone, Debug)]
enum Outcome {
    Completed {
        exit_code: Option<i32>,
        cases: Vec<ParsedCase>,
        parse_error: Option<String>,
    },
    TimedOut(u64),
    MemoryExceeded { limit_mib: u64, observed_mib: u64 },
    SpawnFailed(String),
}

#[derive(Clone, Debug)]
struct FileReport {
    path: String,
    style: String,
    classification: String,
    selected: usize,
    collected: usize,
    passed: usize,
    failed: usize,
    errored: usize,
    skipped: usize,
    deselected: usize,
    reasons: Vec<String>,
    errors: Vec<String>,
    ok: bool,
}

impl FileReport {
    fn new(spec: &FileSpec) -> Self {
        Self {
            path: spec.path.clone(),
            style: spec.style.clone(),
            classification: spec.classification.clone(),
            selected: 0,
            collected: 0,
            passed: 0,
            failed: 0,
            errored: 0,
            skipped: 0,
            deselected: 0,
            reasons: Vec::new(),
            errors: Vec::new(),
            ok: false,
        }
    }
}

fn usage() -> String {
    format!(
        "{name} {VERSION} — BotModels offline CPU test selection (#4168)\n\
         \n\
         Options:\n\
           --python PATH     Python interpreter from the reviewed CPU profile (default: BOTMODELS_TEST_PYTHON or python3)\n\
           --profile NAME    Test profile (only cpu is supported)\n\
           --group NAME      Reviewed group (default: all; see --list)\n\
           --root PATH       Repository root (default: botcheck checkout)\n\
           --json            Publish sanitized JSON counts/reasons only\n\
           --list            List the reviewed files and groups\n\
           --self-test       Prove failure, skip, inventory and reporting behavior offline\n\
           --verify-ci       Verify both CI manifests wire this independent job\n\
           -h, --help        Show this help\n",
        name = "check-botmodels-tests"
    )
}

fn default_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn field_str<'a>(value: &'a Value, key: &str, context: &str) -> Result<&'a str, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{context}: missing string field `{key}`"))
}

fn field_u64(value: &Value, key: &str, context: &str) -> Result<u64, String> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("{context}: missing integer field `{key}`"))
}

fn string_array(value: &Value, key: &str, context: &str) -> Result<Vec<String>, String> {
    let items = value
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{context}: missing array field `{key}`"))?;
    let mut out = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let text = item
            .as_str()
            .ok_or_else(|| format!("{context}: `{key}[{index}]` is not a string"))?;
        out.push(text.to_string());
    }
    Ok(out)
}

fn load_profile(root: &Path) -> Result<Profile, String> {
    let path = root.join(PROFILE_PATH);
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{} is not valid JSON: {error}", path.display()))?;
    let context = PROFILE_PATH;
    let schema = field_u64(&value, "schema", context)?;
    let issue = field_u64(&value, "issue", context)?;
    let profile = field_str(&value, "profile", context)?.to_string();
    let python = field_str(&value, "python", context)?.to_string();
    let requirements = field_str(&value, "requirements", context)?.to_string();
    let working_directory = field_str(&value, "working_directory", context)?.to_string();
    let timeout_seconds = field_u64(&value, "timeout_seconds", context)?;
    let max_rss_mib = field_u64(&value, "max_rss_mib", context)?;

    let mut offline_env = BTreeMap::new();
    let env_object = value
        .get("offline_env")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("{context}: missing object field `offline_env`"))?;
    for (key, entry) in env_object {
        let text = entry
            .as_str()
            .ok_or_else(|| format!("{context}: offline_env.{key} is not a string"))?;
        offline_env.insert(key.clone(), text.to_string());
    }

    let mut groups = BTreeMap::new();
    let group_object = value
        .get("groups")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("{context}: missing object field `groups`"))?;
    for (name, entry) in group_object {
        let items = entry
            .as_array()
            .ok_or_else(|| format!("{context}: group `{name}` is not an array"))?;
        let mut files = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let file = item
                .as_str()
                .ok_or_else(|| format!("{context}: group `{name}[{index}]` is not a string"))?;
            files.push(file.to_string());
        }
        groups.insert(name.clone(), files);
    }

    let files_value = value
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{context}: missing array field `files`"))?;
    let mut files = Vec::with_capacity(files_value.len());
    for (index, entry) in files_value.iter().enumerate() {
        let item_context = format!("{context}: files[{index}]");
        let path = field_str(entry, "path", &item_context)?.to_string();
        let style = field_str(entry, "style", &item_context)?.to_string();
        let classification = field_str(entry, "classification", &item_context)?.to_string();
        let expected_definitions = field_u64(entry, "expected_definitions", &item_context)? as usize;
        let imports = string_array(entry, "imports", &item_context)?;
        let required_cases = string_array(entry, "required_cases", &item_context)?;
        let optional_items = entry
            .get("optional_cases")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("{item_context}: missing array field `optional_cases`"))?;
        let mut optional_cases = Vec::with_capacity(optional_items.len());
        for (optional_index, optional) in optional_items.iter().enumerate() {
            let optional_context = format!("{item_context}.optional_cases[{optional_index}]");
            optional_cases.push(OptionalSpec {
                name: field_str(optional, "name", &optional_context)?.to_string(),
                allowed_skip_reason: field_str(optional, "allowed_skip_reason", &optional_context)?
                    .to_string(),
            });
        }
        files.push(FileSpec {
            path,
            style,
            classification,
            expected_definitions,
            imports,
            required_cases,
            optional_cases,
        });
    }

    Ok(Profile {
        schema,
        issue,
        profile,
        python,
        requirements,
        working_directory,
        timeout_seconds,
        max_rss_mib,
        offline_env,
        groups,
        files,
    })
}

fn valid_relative_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && Path::new(path).is_relative()
        && Path::new(path)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn valid_relative_test_path(path: &str) -> bool {
    valid_relative_path(path) && path.starts_with("tests/") && path.ends_with(".py")
}

fn profile_problems(profile: &Profile) -> Vec<String> {
    let mut problems = Vec::new();
    if profile.schema != 1 {
        problems.push(format!("offline profile schema must be 1, got {}", profile.schema));
    }
    if profile.issue != 4168 {
        problems.push(format!("offline profile issue must be 4168, got {}", profile.issue));
    }
    if profile.profile != "cpu" {
        problems.push(format!("reviewed profile must be `cpu`, got `{}`", profile.profile));
    }
    if profile.python != "3.12" {
        problems.push(format!("supported test Python must be 3.12, got {}", profile.python));
    }
    if profile.requirements.trim().is_empty() {
        problems.push("requirements-test profile path must not be empty".into());
    } else if !valid_relative_path(&profile.requirements) {
        problems.push(format!(
            "requirements profile path must stay inside botmodels/: `{}`",
            profile.requirements
        ));
    }
    if profile.working_directory != "botmodels" {
        problems.push(format!(
            "working_directory must be botmodels, got `{}`",
            profile.working_directory
        ));
    }
    if profile.timeout_seconds == 0 || profile.timeout_seconds > 300 {
        problems.push(format!(
            "timeout_seconds must be within 1..=300, got {}",
            profile.timeout_seconds
        ));
    }
    if profile.max_rss_mib == 0 || profile.max_rss_mib > 16384 {
        problems.push(format!(
            "max_rss_mib must be within 1..=16384, got {}",
            profile.max_rss_mib
        ));
    }
    for (key, expected) in [
        ("CUDA_VISIBLE_DEVICES", ""),
        ("DEVICE", "cpu"),
        ("HF_HUB_OFFLINE", "1"),
        ("TRANSFORMERS_OFFLINE", "1"),
        ("PIP_NO_INDEX", "1"),
    ] {
        match profile.offline_env.get(key).map(String::as_str) {
            Some(value) if value == expected => {}
            Some(value) => problems.push(format!(
                "offline_env.{key} must be {expected:?}, got {value:?}"
            )),
            None => problems.push(format!("offline_env.{key} is required")),
        }
    }
    if profile.files.len() != EXPECTED_FILES {
        problems.push(format!(
            "reviewed selection must contain {EXPECTED_FILES} files, got {}",
            profile.files.len()
        ));
    }
    let mut seen_paths = BTreeSet::new();
    let mut total_definitions = 0usize;
    for spec in &profile.files {
        if !seen_paths.insert(spec.path.clone()) {
            problems.push(format!("duplicate reviewed file: {}", spec.path));
        }
        if !valid_relative_test_path(&spec.path) {
            problems.push(format!("invalid reviewed file path: {}", spec.path));
        }
        if !matches!(spec.style.as_str(), "unittest" | "pytest" | "mixed") {
            problems.push(format!(
                "{}: unsupported style `{}` (expected unittest, pytest or mixed)",
                spec.path, spec.style
            ));
        }
        if !matches!(
            spec.classification.as_str(),
            "pure-offline" | "in-process-fixture" | "optional-native"
        ) {
            problems.push(format!(
                "{}: unsupported classification `{}`",
                spec.path, spec.classification
            ));
        }
        if spec.expected_definitions == 0 {
            problems.push(format!("{}: expected_definitions must be positive", spec.path));
        }
        total_definitions += spec.expected_definitions;
        let mut names = BTreeSet::new();
        for name in spec
            .required_cases
            .iter()
            .chain(spec.optional_cases.iter().map(|item| &item.name))
        {
            if name.trim().is_empty() {
                problems.push(format!("{}: empty case name", spec.path));
            }
            if !names.insert(name.clone()) {
                problems.push(format!("{}: duplicate case `{name}`", spec.path));
            }
        }
        let listed = spec.required_cases.len() + spec.optional_cases.len();
        if listed != spec.expected_definitions {
            problems.push(format!(
                "{}: {} listed cases do not match expected_definitions={}",
                spec.path, listed, spec.expected_definitions
            ));
        }
        for optional in &spec.optional_cases {
            if optional.allowed_skip_reason.trim().is_empty() {
                problems.push(format!(
                    "{}: optional case `{}` needs an explicit skip reason",
                    spec.path, optional.name
                ));
            }
        }
        if spec.imports.is_empty() {
            problems.push(format!("{}: imports inventory is empty", spec.path));
        }
    }
    if total_definitions != EXPECTED_DEFINITIONS {
        problems.push(format!(
            "reviewed source definitions must total {EXPECTED_DEFINITIONS}, got {total_definitions}"
        ));
    }

    let manifest: BTreeSet<&str> = profile.files.iter().map(|spec| spec.path.as_str()).collect();
    match profile.groups.get("all") {
        Some(all) => {
            let all_set: BTreeSet<&str> = all.iter().map(String::as_str).collect();
            if all.len() != all_set.len() {
                problems.push("group `all` contains duplicate files".into());
            }
            if all_set != manifest {
                problems.push("group `all` must list every reviewed file exactly once".into());
            }
        }
        None => problems.push("group `all` is required".into()),
    }
    for (name, members) in &profile.groups {
        if name.trim().is_empty() {
            problems.push("group name must not be empty".into());
        }
        if members.is_empty() {
            problems.push(format!("group `{name}` is empty"));
        }
        let mut seen = BTreeSet::new();
        for member in members {
            if !seen.insert(member.as_str()) {
                problems.push(format!("group `{name}` lists `{member}` twice"));
            }
            if !manifest.contains(member.as_str()) {
                problems.push(format!("group `{name}` references unreviewed file `{member}`"));
            }
        }
    }
    for (group, expected_style) in [("unittest", "unittest"), ("pytest", "pytest")] {
        if let Some(members) = profile.groups.get(group) {
            for member in members {
                if let Some(spec) = profile.files.iter().find(|spec| &spec.path == member) {
                    if spec.style != expected_style && spec.style != "mixed" {
                        problems.push(format!(
                            "group `{group}` includes {} with style `{}`",
                            spec.path, spec.style
                        ));
                    }
                }
            }
        }
    }
    problems
}

fn load_valid_profile(root: &Path) -> Result<Profile, String> {
    let profile = load_profile(root)?;
    let problems = profile_problems(&profile);
    if problems.is_empty() {
        Ok(profile)
    } else {
        Err(format!("invalid offline profile: {}", problems.join("; ")))
    }
}

fn discover_python_files(root: &Path) -> Result<BTreeSet<String>, String> {
    let botmodels = root.join("botmodels");
    let mut found = BTreeSet::new();
    let mut stack = vec![botmodels.clone()];
    while let Some(directory) = stack.pop() {
        let entries = fs::read_dir(&directory)
            .map_err(|error| format!("read {}: {error}", directory.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("read {}: {error}", directory.display()))?;
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path)
                .map_err(|error| format!("inspect {}: {error}", path.display()))?;
            if metadata.file_type().is_symlink() {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if metadata.is_dir() {
                if !name.starts_with('.') && name != "__pycache__" && name != "models" && name != "outputs" {
                    stack.push(path);
                }
            } else if metadata.is_file() && name.ends_with(".py") {
                let relative = path
                    .strip_prefix(&botmodels)
                    .map_err(|_| format!("path escaped BotModels directory: {}", path.display()))?;
                let parts: Vec<_> = relative
                    .components()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
                    .collect();
                let relative_path = parts.join("/");
                if relative_path.starts_with("tests/") || name.starts_with("test_") {
                    found.insert(relative_path);
                }
            }
        }
    }
    Ok(found)
}

fn inventory_problems_from_sets(
    manifest: &BTreeSet<String>,
    discovered: &BTreeSet<String>,
) -> Vec<String> {
    let mut problems = Vec::new();
    for path in manifest.difference(discovered) {
        problems.push(format!("missing reviewed test file: {path}"));
    }
    for path in discovered.difference(manifest) {
        problems.push(format!(
            "unclassified test file: {path} (review and add it to {PROFILE_PATH})"
        ));
    }
    problems
}

fn inventory_problems(root: &Path, profile: &Profile) -> Result<Vec<String>, String> {
    let manifest: BTreeSet<String> = profile.files.iter().map(|spec| spec.path.clone()).collect();
    let discovered = discover_python_files(root)?;
    Ok(inventory_problems_from_sets(&manifest, &discovered))
}

fn source_definition_problems(spec: &FileSpec, text: &str) -> Vec<String> {
    let pattern = Regex::new(r"(?m)^[ \t]*(?:async[ \t]+)?def[ \t]+(test_[A-Za-z0-9_]+)[ \t]*\(")
        .expect("valid test-definition regex");
    let mut problems = Vec::new();
    let mut definitions = BTreeSet::new();
    for captures in pattern.captures_iter(text) {
        if let Some(name) = captures.get(1) {
            definitions.insert(name.as_str().to_string());
        }
    }
    if definitions.len() != spec.expected_definitions {
        problems.push(format!(
            "{}: source has {} test definitions, reviewed selection expects {}",
            spec.path,
            definitions.len(),
            spec.expected_definitions
        ));
    }
    for name in spec
        .required_cases
        .iter()
        .chain(spec.optional_cases.iter().map(|item| &item.name))
    {
        if !definitions.contains(name) {
            problems.push(format!("{}: missing mandatory case `{name}` in source", spec.path));
        }
    }
    problems
}

fn source_problems(root: &Path, profile: &Profile) -> Vec<String> {
    let mut problems = Vec::new();
    for spec in &profile.files {
        let path = root.join(&profile.working_directory).join(&spec.path);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => continue,
        };
        problems.extend(source_definition_problems(spec, &text));
    }
    problems
}

fn parse_attrs(tag: &str) -> BTreeMap<String, String> {
    let mut attrs = BTreeMap::new();
    let bytes = tag.as_bytes();
    let len = bytes.len();
    let mut index = 0usize;
    if index < len && bytes[index] == b'<' {
        index += 1;
    }
    while index < len && !bytes[index].is_ascii_whitespace() && bytes[index] != b'>' && bytes[index] != b'/' {
        index += 1;
    }
    while index < len {
        while index < len && (bytes[index].is_ascii_whitespace() || bytes[index] == b'/') {
            index += 1;
        }
        if index >= len || bytes[index] == b'>' {
            break;
        }
        let name_start = index;
        while index < len
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'>'
            && bytes[index] != b'/'
        {
            index += 1;
        }
        let name = &tag[name_start..index];
        while index < len && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= len || bytes[index] != b'=' {
            if index < len {
                index += 1;
            }
            continue;
        }
        index += 1;
        while index < len && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= len {
            break;
        }
        let quote = bytes[index];
        let raw = if quote == b'"' || quote == b'\'' {
            index += 1;
            let value_start = index;
            while index < len && bytes[index] != quote {
                index += 1;
            }
            let value = &tag[value_start..index];
            if index < len {
                index += 1;
            }
            value
        } else {
            let value_start = index;
            while index < len
                && !bytes[index].is_ascii_whitespace()
                && bytes[index] != b'>'
                && bytes[index] != b'/'
            {
                index += 1;
            }
            &tag[value_start..index]
        };
        if !name.is_empty() {
            attrs.insert(name.to_string(), unescape_xml(raw));
        }
    }
    attrs
}

fn unescape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let after = &rest[index + 1..];
        if let Some(end) = after.find(';') {
            let entity = &after[..end];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16).ok().and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
            } else {
                out.push('&');
                out.push_str(entity);
                out.push(';');
            }
            rest = &after[end + 1..];
        } else {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn find_tag_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut index = start;
    let mut quote = 0u8;
    while index < bytes.len() {
        let byte = bytes[index];
        if quote != 0 {
            if byte == quote {
                quote = 0;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = byte;
        } else if byte == b'>' {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn find_element(inner: &str, tag: &str) -> Option<String> {
    let needle = format!("<{tag}");
    let mut position = 0usize;
    while let Some(relative) = inner[position..].find(&needle) {
        let start = position + relative;
        let after = start + needle.len();
        let boundary = inner[after..].chars().next();
        if matches!(boundary, Some(ch) if ch.is_whitespace() || ch == '/' || ch == '>') {
            let end = find_tag_end(inner, start)?;
            return Some(inner[start..=end].to_string());
        }
        position = after;
    }
    None
}

fn reason_from_attrs(attrs: &BTreeMap<String, String>) -> Option<String> {
    attrs
        .get("message")
        .filter(|value| !value.trim().is_empty())
        .or_else(|| attrs.get("type").filter(|value| !value.trim().is_empty()))
        .cloned()
}

fn classify_case_inner(inner: &str) -> (CaseStatus, Option<String>) {
    if let Some(tag) = find_element(inner, "error") {
        let attrs = parse_attrs(&tag);
        return (CaseStatus::Errored, reason_from_attrs(&attrs));
    }
    if let Some(tag) = find_element(inner, "failure") {
        let attrs = parse_attrs(&tag);
        return (CaseStatus::Failed, reason_from_attrs(&attrs));
    }
    if let Some(tag) = find_element(inner, "skipped") {
        let attrs = parse_attrs(&tag);
        return (CaseStatus::Skipped, reason_from_attrs(&attrs));
    }
    (CaseStatus::Passed, None)
}

fn junit_document_closed(xml: &str) -> bool {
    let mut trimmed = xml.trim();
    if let Some(rest) = trimmed.strip_prefix("<?xml") {
        match rest.find("?>") {
            Some(end) => trimmed = rest[end + 2..].trim(),
            None => return false,
        }
    }
    if trimmed.ends_with("</testsuites>") || trimmed.ends_with("</testsuite>") {
        return true;
    }
    if !trimmed.starts_with('<') {
        return false;
    }
    find_tag_end(trimmed, 0)
        .map(|end| trimmed[..=end].trim_end_matches('>').trim_end().ends_with('/'))
        .unwrap_or(false)
}

fn parse_junit(xml: &str) -> Result<Vec<ParsedCase>, String> {
    if !junit_document_closed(xml) {
        return Err("truncated or malformed JUnit XML document".into());
    }
    let mut cases = Vec::new();
    let mut position = 0usize;
    while let Some(relative) = xml[position..].find("<testcase") {
        let start = position + relative;
        let after = start + "<testcase".len();
        let boundary = xml[after..].chars().next();
        if !matches!(boundary, Some(ch) if ch.is_whitespace() || ch == '/' || ch == '>') {
            position = after;
            continue;
        }
        let end = find_tag_end(xml, start).ok_or_else(|| "unterminated <testcase> tag".to_string())?;
        let tag = &xml[start..=end];
        let attrs = parse_attrs(tag);
        let name = attrs.get("name").cloned().unwrap_or_default();
        let classname = attrs.get("classname").cloned().unwrap_or_default();
        let self_closing = tag.trim_end().ends_with("/>");
        let (inner, next_position) = if self_closing {
            ("", end + 1)
        } else {
            let close = "</testcase>";
            let relative_close = xml[end + 1..]
                .find(close)
                .ok_or_else(|| format!("unterminated testcase `{name}`"))?;
            let inner_start = end + 1;
            let close_start = inner_start + relative_close;
            (
                &xml[inner_start..close_start],
                close_start + close.len(),
            )
        };
        if !name.is_empty() {
            let (status, reason) = classify_case_inner(inner);
            cases.push(ParsedCase {
                classname,
                name,
                status,
                reason,
            });
        }
        position = next_position;
    }
    if cases.is_empty() {
        if let Some(suite) = find_element(xml, "testsuite") {
            let attrs = parse_attrs(&suite);
            let errors = attrs
                .get("errors")
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0);
            let failures = attrs
                .get("failures")
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0);
            if errors > 0 || failures > 0 {
                let (status, reason) = if errors > 0 {
                    (CaseStatus::Errored, "collection error".to_string())
                } else {
                    (CaseStatus::Failed, "suite failure".to_string())
                };
                cases.push(ParsedCase {
                    classname: String::new(),
                    name: "collection".to_string(),
                    status,
                    reason: Some(reason),
                });
            }
        }
    }
    Ok(cases)
}

fn collapse_cases(cases: Vec<ParsedCase>) -> Vec<ParsedCase> {
    let mut collapsed: BTreeMap<(String, String), ParsedCase> = BTreeMap::new();
    for case in cases {
        let key = (case.classname.clone(), case.name.clone());
        match collapsed.get(&key) {
            Some(existing) if existing.status >= case.status => {}
            _ => {
                collapsed.insert(key, case);
            }
        }
    }
    collapsed.into_values().collect()
}

fn case_matches(expected: &str, actual: &str) -> bool {
    actual == expected
        || actual
            .strip_prefix(expected)
            .is_some_and(|suffix| {
                suffix.starts_with(' ')
                    || suffix.starts_with('[')
                    || suffix.starts_with('(')
            })
}

fn sanitize_reason(raw: &str) -> String {
    let first_line = raw.lines().next().unwrap_or("").trim();
    let mut parts = Vec::new();
    for token in first_line.split_whitespace() {
        let looks_like_secret = token.len() >= 32
            && token
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || "+/=_-".contains(ch));
        if looks_like_secret {
            parts.push("<redacted>".to_string());
        } else {
            parts.push(token.to_string());
        }
    }
    let joined = parts.join(" ");
    let mut out: String = joined.chars().take(180).collect();
    if joined.chars().count() > 180 {
        out.push('…');
    }
    if out.is_empty() {
        "no reason reported".to_string()
    } else {
        out
    }
}

fn evaluate_file(spec: &FileSpec, outcome: &Outcome) -> FileReport {
    let mut report = FileReport::new(spec);
    match outcome {
        Outcome::TimedOut(seconds) => {
            report.errored = 1;
            report.errors.push(format!("timeout after {seconds}s"));
            report.ok = false;
            return report;
        }
        Outcome::MemoryExceeded {
            limit_mib,
            observed_mib,
        } => {
            report.errored = 1;
            report.errors.push(format!(
                "memory budget exceeded: observed {observed_mib} MiB > {limit_mib} MiB"
            ));
            report.ok = false;
            return report;
        }
        Outcome::SpawnFailed(message) => {
            report.errored = 1;
            report
                .errors
                .push(format!("unable to start pytest: {}", sanitize_reason(message)));
            report.ok = false;
            return report;
        }
        Outcome::Completed {
            exit_code,
            cases,
            parse_error,
        } => {
            let collapsed = collapse_cases(cases.clone());
            report.collected = collapsed.len();
            report.selected = collapsed.len();
            report.deselected = 0;
            for case in &collapsed {
                match case.status {
                    CaseStatus::Passed => report.passed += 1,
                    CaseStatus::Failed => report.failed += 1,
                    CaseStatus::Errored => report.errored += 1,
                    CaseStatus::Skipped => report.skipped += 1,
                }
                if matches!(
                    case.status,
                    CaseStatus::Failed | CaseStatus::Errored | CaseStatus::Skipped
                ) {
                    let label = match case.status {
                        CaseStatus::Failed => "failed",
                        CaseStatus::Errored => "errored",
                        CaseStatus::Skipped => "skipped",
                        CaseStatus::Passed => "passed",
                    };
                    let raw_reason = case.reason.as_deref().unwrap_or(label);
                    report.reasons.push(format!(
                        "{label}: {}: {}",
                        case.name,
                        sanitize_reason(raw_reason)
                    ));
                }
            }
            if let Some(error) = parse_error {
                report.errors.push(sanitize_reason(error));
                if report.errored == 0 && report.failed == 0 {
                    report.errored = 1;
                }
            }
            if let Some(code) = exit_code {
                if *code != 0 && report.failed == 0 && report.errored == 0 {
                    report.errors.push(format!("pytest exited with status {code}"));
                    report.errored = 1;
                }
            } else if report.failed == 0 && report.errored == 0 {
                report.errors.push("pytest terminated by signal".into());
                report.errored = 1;
            }

            for required in &spec.required_cases {
                let matching: Vec<_> = collapsed
                    .iter()
                    .filter(|case| case_matches(required, &case.name))
                    .collect();
                if matching.is_empty() {
                    report.errors.push(format!("missing mandatory case: {required}"));
                } else if matching
                    .iter()
                    .all(|case| case.status == CaseStatus::Skipped)
                {
                    report
                        .errors
                        .push(format!("required case skipped: {required}"));
                }
            }
            for optional in &spec.optional_cases {
                let matching: Vec<_> = collapsed
                    .iter()
                    .filter(|case| case_matches(&optional.name, &case.name))
                    .collect();
                if matching.is_empty() {
                    report
                        .errors
                        .push(format!("missing optional case: {}", optional.name));
                }
                for case in matching {
                    if case.status == CaseStatus::Skipped {
                        let reason = case.reason.as_deref().unwrap_or("").trim();
                        if reason != optional.allowed_skip_reason {
                            report.errors.push(format!(
                                "optional case skipped for unexpected reason: {} ({})",
                                optional.name,
                                sanitize_reason(reason)
                            ));
                        }
                    }
                }
            }
            for case in &collapsed {
                if case.status == CaseStatus::Skipped
                    && !spec
                        .optional_cases
                        .iter()
                        .any(|optional| case_matches(&optional.name, &case.name))
                {
                    report
                        .errors
                        .push(format!("unexpected skipped case: {}", case.name));
                }
            }
            if report.collected == 0 {
                report.errors.push("zero selected tests".into());
            } else if report.collected < spec.expected_definitions {
                report.errors.push(format!(
                    "collected {} cases, below reviewed {} definitions",
                    report.collected, spec.expected_definitions
                ));
            }
            if report.passed == 0
                && report.skipped > 0
                && report.failed == 0
                && report.errored == 0
            {
                report.errors.push("entirely skipped required group".into());
            }
            if report.reasons.len() > 16 {
                report.reasons.truncate(16);
                report.reasons.push("… additional sanitized reasons omitted".into());
            }
            report.ok = report.failed == 0 && report.errored == 0 && report.errors.is_empty();
        }
    }
    report
}

fn process_rss_kib(pid: u32) -> Option<u64> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            return rest.split_whitespace().next()?.parse::<u64>().ok();
        }
    }
    None
}

fn read_capped(path: &Path, limit: u64) -> Result<String, String> {
    let file = File::open(path).map_err(|_| "report not produced".to_string())?;
    if file
        .metadata()
        .map(|metadata| metadata.len() > limit)
        .unwrap_or(false)
    {
        return Err(format!("report exceeds {limit} byte limit"));
    }
    let mut reader = file.take(limit.saturating_add(1));
    let mut text = String::new();
    reader
        .read_to_string(&mut text)
        .map_err(|_| "report is not readable UTF-8".to_string())?;
    if text.len() as u64 > limit {
        return Err(format!("report exceeds {limit} byte limit"));
    }
    Ok(text)
}

fn mib_for_rss_kib(kib: u64) -> u64 {
    (kib.saturating_add(1023) / 1024).max(1)
}

fn unique_run_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    env::temp_dir().join(format!(
        "botmodels-offline-cpu-{}-{nanos}",
        std::process::id()
    ))
}

fn execute_file(
    root: &Path,
    profile: &Profile,
    spec: &FileSpec,
    python: &str,
) -> Outcome {
    let run_dir = unique_run_dir();
    if let Err(error) = fs::create_dir_all(&run_dir) {
        return Outcome::SpawnFailed(format!("create temp dir: {error}"));
    }
    let junit_path = run_dir.join("junit.xml");
    let stdout_path = run_dir.join("pytest.stdout");
    let stderr_path = run_dir.join("pytest.stderr");
    let stdout = match File::create(&stdout_path) {
        Ok(file) => file,
        Err(error) => {
            let _ = fs::remove_dir_all(&run_dir);
            return Outcome::SpawnFailed(format!("create stdout file: {error}"));
        }
    };
    let stderr = match File::create(&stderr_path) {
        Ok(file) => file,
        Err(error) => {
            let _ = fs::remove_dir_all(&run_dir);
            return Outcome::SpawnFailed(format!("create stderr file: {error}"));
        }
    };

    let mut command = Command::new(python);
    command
        .current_dir(root.join(&profile.working_directory))
        .args([
            "-m",
            "pytest",
            "-q",
            "--color=no",
            "--tb=no",
            "-o",
            "addopts=",
            "-p",
            "no:cacheprovider",
            "--rootdir",
            ".",
            "--junitxml",
        ])
        .arg(&junit_path)
        .arg(&spec.path)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .env_clear();
    if let Some(path) = env::var_os("PATH") {
        command.env("PATH", path);
    }
    if let Some(system_root) = env::var_os("SYSTEMROOT") {
        command.env("SYSTEMROOT", system_root);
    }
    command
        .env("HOME", run_dir.as_os_str())
        .env("USERPROFILE", run_dir.as_os_str())
        .env("LANG", "C.UTF-8")
        .env("LC_ALL", "C.UTF-8")
        .env("TZ", "UTC")
        .env(
            "PYTHONPATH",
            root.join("botmodels").as_os_str().to_os_string(),
        )
        .env("PYTHONUNBUFFERED", "1")
        .env("TMPDIR", run_dir.as_os_str())
        .env("TEMP", run_dir.as_os_str())
        .env("TMP", run_dir.as_os_str())
        .env("OUTPUT_DIR", run_dir.join("outputs").into_os_string())
        .env("HF_HOME", run_dir.join("hf").into_os_string())
        .env("TORCH_HOME", run_dir.join("torch").into_os_string())
        .env("XDG_CACHE_HOME", run_dir.join("cache").into_os_string());
    for (key, value) in &profile.offline_env {
        command.env(key, value);
    }

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            let _ = fs::remove_dir_all(&run_dir);
            return Outcome::SpawnFailed(format!("spawn {python}: {error}"));
        }
    };
    let limit_kib = profile.max_rss_mib * 1024;
    let start = Instant::now();
    let mut timed_out = false;
    let mut memory_exceeded = None;
    let mut exit_code = None;
    let mut wait_error = None;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                exit_code = status.code();
                break;
            }
            Ok(None) => {
                if start.elapsed() > Duration::from_secs(profile.timeout_seconds) {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                if let Some(kib) = process_rss_kib(child.id()) {
                    if kib > limit_kib {
                        memory_exceeded = Some(mib_for_rss_kib(kib));
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(error) => {
                wait_error = Some(error.to_string());
                let _ = child.kill();
                let _ = child.wait();
                break;
            }
        }
    }

    let outcome = if timed_out {
        Outcome::TimedOut(profile.timeout_seconds)
    } else if let Some(observed_mib) = memory_exceeded {
        Outcome::MemoryExceeded {
            limit_mib: profile.max_rss_mib,
            observed_mib,
        }
    } else if let Some(error) = wait_error {
        Outcome::SpawnFailed(format!("wait for pytest: {error}"))
    } else {
        match read_capped(&junit_path, MAX_XML_BYTES) {
            Ok(xml) => match parse_junit(&xml) {
                Ok(cases) => Outcome::Completed {
                    exit_code,
                    cases,
                    parse_error: None,
                },
                Err(error) => Outcome::Completed {
                    exit_code,
                    cases: Vec::new(),
                    parse_error: Some(format!("invalid JUnit report: {error}")),
                },
            },
            Err(error) => Outcome::Completed {
                exit_code,
                cases: Vec::new(),
                parse_error: Some(error),
            },
        }
    };
    let _ = fs::remove_dir_all(&run_dir);
    outcome
}

fn file_json(report: &FileReport) -> Value {
    json!({
        "file": &report.path,
        "style": &report.style,
        "classification": &report.classification,
        "selected": report.selected,
        "collected": report.collected,
        "passed": report.passed,
        "failed": report.failed,
        "errored": report.errored,
        "skipped": report.skipped,
        "deselected": report.deselected,
        "status": if report.ok { "passed" } else { "failed" },
        "reasons": &report.reasons,
        "errors": &report.errors,
    })
}

fn totals_json(files: &[FileReport]) -> Value {
    let mut selected = 0usize;
    let mut collected = 0usize;
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut errored = 0usize;
    let mut skipped = 0usize;
    let mut deselected = 0usize;
    for file in files {
        selected += file.selected;
        collected += file.collected;
        passed += file.passed;
        failed += file.failed;
        errored += file.errored;
        skipped += file.skipped;
        deselected += file.deselected;
    }
    json!({
        "selected": selected,
        "collected": collected,
        "passed": passed,
        "failed": failed,
        "errored": errored,
        "skipped": skipped,
        "deselected": deselected,
    })
}

fn print_report(
    profile: &Profile,
    profile_name: &str,
    group: &str,
    python: &str,
    files: &[FileReport],
    errors: &[String],
    ok: bool,
    json_output: bool,
) {
    if json_output {
        println!(
            "{}",
            json!({
                "issue": profile.issue,
                "profile": profile_name,
                "selector": group,
                "python": &profile.python,
                "budget": {
                    "timeout_seconds": profile.timeout_seconds,
                    "max_rss_mib": profile.max_rss_mib,
                },
                "files": files.iter().map(file_json).collect::<Vec<_>>(),
                "totals": totals_json(files),
                "errors": errors,
                "ok": ok,
            })
        );
    } else {
        for report in files {
            println!(
                "{:<34} style={} selected={} collected={} passed={} failed={} errored={} skipped={} deselected={} [{}]",
                report.path,
                report.style,
                report.selected,
                report.collected,
                report.passed,
                report.failed,
                report.errored,
                report.skipped,
                report.deselected,
                if report.ok { "ok" } else { "FAIL" }
            );
            for reason in &report.reasons {
                println!("  reason: {reason}");
            }
            for error in &report.errors {
                println!("  error: {error}");
            }
        }
        for error in errors {
            println!("error: {error}");
        }
        let totals = totals_json(files);
        println!(
            "totals: selected={} collected={} passed={} failed={} errored={} skipped={} deselected={}",
            totals["selected"], totals["collected"], totals["passed"], totals["failed"],
            totals["errored"], totals["skipped"], totals["deselected"]
        );
        println!(
            "{}: BotModels offline {} profile ({python})",
            if ok { "PASS" } else { "FAIL" },
            profile.python
        );
    }
}

fn run_tests(
    root: &Path,
    python: &str,
    profile_name: &str,
    group: &str,
    json_output: bool,
) -> Result<bool, String> {
    if profile_name != "cpu" {
        return Err(format!(
            "unsupported profile `{profile_name}` (supported: cpu)"
        ));
    }
    let profile = load_valid_profile(root)?;
    if profile_name != profile.profile {
        return Err(format!(
            "unsupported profile `{profile_name}` (supported: {})",
            profile.profile
        ));
    }
    let available_groups = profile
        .groups
        .keys()
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    let members = profile
        .groups
        .get(group)
        .ok_or_else(|| format!("unknown group `{group}` (available: {available_groups})"))?
        .clone();
    let mut errors = Vec::new();
    errors.extend(inventory_problems(root, &profile)?);
    errors.extend(source_problems(root, &profile));
    if !errors.is_empty() {
        print_report(&profile, profile_name, group, python, &[], &errors, false, json_output);
        return Ok(false);
    }
    let mut specs: Vec<&FileSpec> = Vec::new();
    for spec in &profile.files {
        if members.iter().any(|member| member == &spec.path) {
            specs.push(spec);
        }
    }
    if specs.is_empty() {
        errors.push(format!("selector `{group}` selected zero reviewed files"));
        print_report(&profile, profile_name, group, python, &[], &errors, false, json_output);
        return Ok(false);
    }
    let mut reports = Vec::with_capacity(specs.len());
    for spec in specs {
        let outcome = execute_file(root, &profile, spec, python);
        reports.push(evaluate_file(spec, &outcome));
    }
    let ok = reports.iter().all(|report| report.ok);
    print_report(
        &profile,
        profile_name,
        group,
        python,
        &reports,
        &errors,
        ok,
        json_output,
    );
    Ok(ok)
}

fn yaml_job_block(text: &str, job: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let header = format!("  {job}:");
    let start = lines.iter().position(|line| line.trim_end() == header.as_str())?;
    let mut end = lines.len();
    for (index, line) in lines.iter().enumerate().skip(start + 1) {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - trimmed.len();
        if indent <= 2 {
            end = index;
            break;
        }
    }
    Some(lines[start..end].join("\n"))
}

fn verify_ci(root: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    for (workflow, require_setup) in [(GITHUB_WORKFLOW, true), (FORGEJO_WORKFLOW, false)] {
        let path = root.join(workflow);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => {
                problems.push(format!("{workflow}: cannot read: {error}"));
                continue;
            }
        };
        let Some(job) = yaml_job_block(&text, "botmodels-tests") else {
            problems.push(format!("{workflow}: missing job `botmodels-tests`"));
            continue;
        };
        for marker in [
            "name: BotModels offline CPU tests (#4168)",
            "botmodels/scripts/prepare_test_env.sh",
            "check-botmodels-tests",
            "--self-test",
            "--profile cpu",
            "--group all",
            "--json",
        ] {
            if !job.contains(marker) {
                problems.push(format!("{workflow}: botmodels-tests is missing `{marker}`"));
            }
        }
        if job.contains("continue-on-error: true") {
            problems.push(format!("{workflow}: botmodels-tests must not continue on error"));
        }
        if require_setup && !job.contains("python-version: \"3.12\"") {
            problems.push(format!("{workflow}: botmodels-tests must pin Python 3.12"));
        }
    }
    problems
}

fn verify_test_profile_files(root: &Path, profile: &Profile) -> Vec<String> {
    let mut problems = Vec::new();
    let test_reqs_path = root.join("botmodels").join(&profile.requirements);
    let test_reqs = match fs::read_to_string(&test_reqs_path) {
        Ok(text) => text,
        Err(error) => {
            problems.push(format!(
                "cannot read {}: {error}",
                test_reqs_path.display()
            ));
            return problems;
        }
    };
    let lines: Vec<String> = test_reqs
        .lines()
        .map(|line| line.split('#').next().unwrap_or("").trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    if !lines.iter().any(|line| line.starts_with("pytest==")) {
        problems.push("requirements-test.txt must pin pytest".into());
    }
    if !lines
        .iter()
        .any(|line| line.starts_with("torch==") && line.ends_with("+cpu"))
    {
        problems.push("requirements-test.txt must pin the CPU torch wheel".into());
    }
    if !lines.iter().any(|line| {
        line.starts_with("--extra-index-url")
            && line.contains("https://download.pytorch.org/whl/cpu")
    }) {
        problems.push(
            "requirements-test.txt must enable the wheelhouse CPU torch index via --extra-index-url"
                .into(),
        );
    }
    if lines.iter().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.contains("download.pytorch.org/whl/cu")
            || lower.contains("pypi.nvidia.com")
            || lower.contains("--extra-index-url https://pypi.org")
    }) {
        problems.push("requirements-test.txt must not enable CUDA or alternate package indexes".into());
    }
    match fs::read_to_string(root.join("botmodels/scripts/wheelhouse.py")) {
        Ok(wheelhouse) => {
            if !wheelhouse.contains("https://download.pytorch.org/whl/cpu") {
                problems.push("wheelhouse.py no longer declares the reviewed CPU torch index".into());
            }
        }
        Err(error) => problems.push(format!("cannot read wheelhouse.py: {error}")),
    }
    for forbidden in [
        "diffusers",
        "faster-whisper",
        "librosa",
        "onnxruntime",
        "opencv-python",
        "piper-tts",
        "pyzbar",
        "rapidocr",
        "scipy",
        "transformers",
    ] {
        if lines.iter().any(|line| {
            line.to_ascii_lowercase().starts_with(forbidden)
        }) {
            problems.push(format!(
                "requirements-test.txt must not install model dependency `{forbidden}`"
            ));
        }
    }
    let runtime_path = root.join("botmodels").join("requirements.txt");
    match fs::read_to_string(&runtime_path) {
        Ok(runtime) => {
            if runtime.lines().any(|line| {
                line.split('#')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .starts_with("pytest")
            }) {
                problems.push("test-only pytest leaked into shipped botmodels/requirements.txt".into());
            }
        }
        Err(error) => problems.push(format!("cannot read shipped requirements: {error}")),
    }
    let script_path = root.join("botmodels/scripts/prepare_test_env.sh");
    match fs::read_to_string(&script_path) {
        Ok(script) => {
            if !script.contains("3.12")
                || !script.contains("requirements-test.txt")
                || !script.contains("\"$venv/bin/python\"")
            {
                problems.push(
                    "prepare_test_env.sh must enforce Python 3.12 for the venv and requirements-test.txt"
                        .into(),
                );
            }
        }
        Err(error) => problems.push(format!("cannot read prepare_test_env.sh: {error}")),
    }
    problems
}

fn parsed_case(name: &str, status: CaseStatus, reason: Option<&str>) -> ParsedCase {
    ParsedCase {
        classname: "tests.synthetic".to_string(),
        name: name.to_string(),
        status,
        reason: reason.map(str::to_string),
    }
}

fn synthetic_cases(spec: &FileSpec, overrides: &BTreeMap<String, (CaseStatus, Option<&str>)>) -> Vec<ParsedCase> {
    let mut cases = Vec::new();
    for name in &spec.required_cases {
        let (status, reason) = overrides
            .get(name)
            .cloned()
            .unwrap_or((CaseStatus::Passed, None));
        cases.push(parsed_case(name, status, reason));
    }
    for optional in &spec.optional_cases {
        let (status, reason) = overrides
            .get(&optional.name)
            .cloned()
            .unwrap_or((CaseStatus::Passed, None));
        cases.push(parsed_case(&optional.name, status, reason));
    }
    cases
}

fn self_test(root: &Path) -> Result<bool, String> {
    let profile = load_valid_profile(root)?;
    let mut failures = Vec::new();
    let note = |message: &str| println!("self-test: {message}");

    // Inventory and static source accounting.
    let inventory = inventory_problems(root, &profile)?;
    if !inventory.is_empty() {
        failures.extend(inventory);
    }
    let sources = source_problems(root, &profile);
    if !sources.is_empty() {
        failures.extend(sources);
    }
    let discover_problem = inventory_problems_from_sets(
        &["tests/test_known.py".to_string()].into_iter().collect(),
        &[
            "tests/test_known.py".to_string(),
            "tests/test_new.py".to_string(),
        ]
        .into_iter()
        .collect(),
    );
    if !discover_problem
        .iter()
        .any(|problem| problem.contains("unclassified test file"))
    {
        failures.push("new test file was not rejected".into());
    }

    // 1. Planted fixture failure must prevent a pass and publish a sanitized reason.
    let first = profile
        .files
        .first()
        .ok_or_else(|| "profile has no files".to_string())?;
    let planted_message = "AssertionError: planted fixture failure token=0123456789abcdef0123456789abcdef\nSECRET_TOKEN=fedcba9876543210fedcba9876543210";
    let mut overrides = BTreeMap::new();
    if let Some(name) = first.required_cases.first() {
        overrides.insert(name.clone(), (CaseStatus::Failed, Some(planted_message)));
    }
    let failing = evaluate_file(
        first,
        &Outcome::Completed {
            exit_code: Some(1),
            cases: synthetic_cases(first, &overrides),
            parse_error: None,
        },
    );
    if failing.ok || failing.failed != 1 {
        failures.push("planted fixture failure did not fail the report".into());
    }
    let reason_text = failing.reasons.join(" | ");
    if reason_text.contains("SECRET_TOKEN")
        || reason_text.contains("0123456789abcdef0123456789abcdef")
        || reason_text.contains("fedcba9876543210fedcba9876543210")
        || reason_text.contains('\n')
        || !reason_text.contains("<redacted>")
    {
        failures.push("planted failure reason was not sanitized".into());
    } else {
        note(&format!(
            "planted fixture failure -> failed={} collected={} reason={}",
            failing.failed,
            failing.collected,
            reason_text
        ));
    }

    // 2. Unavailable optional dependency must report truthful state and not fail the file.
    let optional_spec = profile
        .files
        .iter()
        .find(|spec| !spec.optional_cases.is_empty())
        .ok_or_else(|| "profile has no optional dependency case".to_string())?;
    let optional_case = &optional_spec.optional_cases[0];
    let mut optional_overrides = BTreeMap::new();
    optional_overrides.insert(
        optional_case.name.clone(),
        (
            CaseStatus::Skipped,
            Some(optional_case.allowed_skip_reason.as_str()),
        ),
    );
    let optional_report = evaluate_file(
        optional_spec,
        &Outcome::Completed {
            exit_code: Some(0),
            cases: synthetic_cases(optional_spec, &optional_overrides),
            parse_error: None,
        },
    );
    if !optional_report.ok
        || optional_report.skipped != 1
        || optional_report.passed != optional_spec.required_cases.len()
    {
        failures.push(format!(
            "allowed optional dependency skip was rejected: {}",
            optional_report.errors.join("; ")
        ));
    } else {
        note(&format!(
            "unavailable optional dependency -> skipped={} passed={} reason={}",
            optional_report.skipped,
            optional_report.passed,
            optional_report.reasons.join(" | ")
        ));
    }
    let mut unexpected_overrides = BTreeMap::new();
    unexpected_overrides.insert(
        optional_case.name.clone(),
        (CaseStatus::Skipped, Some("unrelated reason")),
    );
    let unexpected_report = evaluate_file(
        optional_spec,
        &Outcome::Completed {
            exit_code: Some(0),
            cases: synthetic_cases(optional_spec, &unexpected_overrides),
            parse_error: None,
        },
    );
    if unexpected_report.ok
        || !unexpected_report
            .errors
            .iter()
            .any(|error| error.contains("unexpected reason"))
    {
        failures.push("optional skip with unexpected reason was not rejected".into());
    }

    // 3. If every required case is skipped, the group must fail.
    let mut skipped_overrides = BTreeMap::new();
    for name in &first.required_cases {
        skipped_overrides.insert(name.clone(), (CaseStatus::Skipped, Some("not run")));
    }
    let all_skipped = evaluate_file(
        first,
        &Outcome::Completed {
            exit_code: Some(0),
            cases: synthetic_cases(first, &skipped_overrides),
            parse_error: None,
        },
    );
    if all_skipped.ok
        || !all_skipped
            .errors
            .iter()
            .any(|error| error.contains("entirely skipped"))
    {
        failures.push("entirely skipped required group was not rejected".into());
    }

    // 4. Zero selected tests must fail.
    let zero = evaluate_file(
        first,
        &Outcome::Completed {
            exit_code: Some(0),
            cases: Vec::new(),
            parse_error: None,
        },
    );
    if zero.ok
        || !zero
            .errors
            .iter()
            .any(|error| error.contains("zero selected tests"))
    {
        failures.push("zero selected tests was not rejected".into());
    }

    // 5. Missing mandatory case must fail.
    if first.required_cases.len() > 1 {
        let missing = first.required_cases[1].clone();
        let mut cases: Vec<ParsedCase> = synthetic_cases(first, &BTreeMap::new())
            .into_iter()
            .filter(|case| case.name != missing)
            .collect();
        if cases.is_empty() {
            cases.push(parsed_case("other", CaseStatus::Passed, None));
        }
        let missing_report = evaluate_file(
            first,
            &Outcome::Completed {
                exit_code: Some(0),
                cases,
                parse_error: None,
            },
        );
        if missing_report.ok
            || !missing_report
                .errors
                .iter()
                .any(|error| error.contains("missing mandatory case"))
        {
            failures.push("missing mandatory case was not rejected".into());
        }
    } else {
        failures.push("profile first file has no mandatory cases to test".into());
    }

    // 6. JUnit failure, error, skip and collection-error fixtures are classified.
    let junit_fixture = r#"<?xml version="1.0"?><testsuites><testsuite name="pytest" tests="4" failures="1" errors="1" skipped="1"><testcase classname="tests.test_planted" name="test_ok" time="0.001"/><testcase classname="tests.test_planted" name="test_fail" time="0.001"><failure message="AssertionError: &quot;planted&quot; token=0123456789abcdef0123456789abcdef">Traceback with details</failure></testcase><testcase classname="tests.test_planted" name="test_error" time="0.001"><error message="RuntimeError: broke">Traceback</error></testcase><testcase classname="tests.test_planted" name="test_skip" time="0.001"><skipped message="local Tesseract is absent"/></testcase></testsuite></testsuites>"#;
    match parse_junit(junit_fixture) {
        Ok(cases) => {
            let collapsed = collapse_cases(cases);
            let failed = collapsed
                .iter()
                .filter(|case| case.status == CaseStatus::Failed)
                .count();
            let errored = collapsed
                .iter()
                .filter(|case| case.status == CaseStatus::Errored)
                .count();
            let skipped = collapsed
                .iter()
                .filter(|case| case.status == CaseStatus::Skipped)
                .count();
            if collapsed.len() != 4 || (failed, errored, skipped) != (1, 1, 1) {
                failures.push("JUnit status classification mismatch".into());
            }
            let failed_case = collapsed
                .iter()
                .find(|case| case.status == CaseStatus::Failed)
                .and_then(|case| case.reason.as_deref())
                .unwrap_or("");
            let safe_failure = sanitize_reason(failed_case);
            if !safe_failure.contains("planted") || safe_failure.contains("0123456789abcdef") {
                failures.push("JUnit failure reason was not sanitized".into());
            }
        }
        Err(error) => failures.push(format!("JUnit fixture failed to parse: {error}")),
    }
    let collection_xml = r#"<?xml version="1.0"?><testsuites><testsuite name="pytest" tests="0" errors="1" failures="0" skipped="0"><testcase classname="" name="tests.test_planted" time="0.001"><error message="collection failure">Traceback with details</error></testcase></testsuite></testsuites>"#;
    match parse_junit(collection_xml) {
        Ok(cases) => {
            let report = evaluate_file(
                first,
                &Outcome::Completed {
                    exit_code: Some(2),
                    cases,
                    parse_error: None,
                },
            );
            if report.ok || report.errored != 1 {
                failures.push("collection error did not fail the report".into());
            }
        }
        Err(error) => failures.push(format!("collection error fixture failed to parse: {error}")),
    }
    if parse_junit(r#"<testsuites><testsuite name="pytest"><testcase classname="tests.test_x" name="test_x"/>"#).is_ok() {
        failures.push("truncated JUnit XML was accepted".into());
    }

    // 7. Bounded runner outcomes must fail closed with no invented passes.
    for outcome in [
        Outcome::TimedOut(profile.timeout_seconds),
        Outcome::MemoryExceeded {
            limit_mib: profile.max_rss_mib,
            observed_mib: profile.max_rss_mib + 1,
        },
        Outcome::SpawnFailed("missing interpreter".into()),
    ] {
        let report = evaluate_file(first, &outcome);
        if report.ok || report.errored != 1 || report.passed != 0 || report.errors.is_empty() {
            failures.push("bounded runner failure did not fail closed".into());
        }
    }

    // 8. CI wiring and reviewed dependency profile.
    let ci_problems = verify_ci(root);
    if !ci_problems.is_empty() {
        failures.extend(ci_problems);
    }
    let requirement_problems = verify_test_profile_files(root, &profile);
    if !requirement_problems.is_empty() {
        failures.extend(requirement_problems);
    }

    if failures.is_empty() {
        note("OK — 13 files, 103 definitions, planted failure, optional skip, inventory and CI wiring verified");
        Ok(true)
    } else {
        for failure in failures {
            eprintln!("self-test: FAILED: {failure}");
        }
        Ok(false)
    }
}

fn default_python() -> String {
    env::var("BOTMODELS_TEST_PYTHON")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "python3".to_string())
}

fn run(args: &[String]) -> Result<ExitCode, String> {
    let mut root = default_root();
    let mut python = default_python();
    let mut profile_name = "cpu".to_string();
    let mut group = "all".to_string();
    let mut json_output = false;
    let mut list = false;
    let mut self_test_flag = false;
    let mut verify_ci_flag = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print!("{}", usage());
                return Ok(ExitCode::SUCCESS);
            }
            "--json" => json_output = true,
            "--list" => list = true,
            "--self-test" => self_test_flag = true,
            "--verify-ci" => verify_ci_flag = true,
            "--root" | "--python" | "--profile" | "--group" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| format!("{} requires a value", args[index - 1]))?
                    .clone();
                match args[index - 1].as_str() {
                    "--root" => root = PathBuf::from(value),
                    "--python" => python = value,
                    "--profile" => profile_name = value,
                    "--group" => group = value,
                    _ => unreachable!(),
                }
            }
            other => return Err(format!("unknown argument `{other}`\n{}", usage())),
        }
        index += 1;
    }

    if self_test_flag {
        return Ok(if self_test(&root)? {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    if verify_ci_flag {
        let problems = verify_ci(&root);
        if problems.is_empty() {
            println!("OK: both CI manifests wire the independent BotModels offline CPU job");
            Ok(ExitCode::SUCCESS)
        } else {
            for problem in problems {
                println!("FAIL: {problem}");
            }
            Ok(ExitCode::FAILURE)
        }
    } else if list {
        let profile = load_valid_profile(&root)?;
        let manifest: Vec<Value> = profile
            .files
            .iter()
            .map(|spec| {
                json!({
                    "file": &spec.path,
                    "style": &spec.style,
                    "classification": &spec.classification,
                    "definitions": spec.expected_definitions,
                    "imports": &spec.imports,
                })
            })
            .collect();
        let groups: serde_json::Map<String, Value> = profile
            .groups
            .iter()
            .map(|(name, members)| (name.clone(), json!(members)))
            .collect();
        if json_output {
            println!(
                "{}",
                json!({
                    "python": &profile.python,
                    "profile": &profile.profile,
                    "requirements": &profile.requirements,
                    "budget": {
                        "timeout_seconds": profile.timeout_seconds,
                        "max_rss_mib": profile.max_rss_mib,
                    },
                    "files": manifest,
                    "groups": groups,
                })
            );
        } else {
            for spec in &profile.files {
                println!(
                    "{}\t{}\t{}\t{} definitions",
                    spec.path, spec.style, spec.classification, spec.expected_definitions
                );
            }
            println!("{} files, {} groups", profile.files.len(), profile.groups.len());
        }
        Ok(ExitCode::SUCCESS)
    } else {
        let ok = run_tests(&root, &python, &profile_name, &group, json_output)?;
        Ok(if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("check-botmodels-tests: {message}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repository_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn reviewed_profile_accounts_for_all_thirteen_files_and_103_definitions() {
        let profile = load_valid_profile(&repository_root()).expect("valid reviewed profile");
        assert_eq!(profile.files.len(), EXPECTED_FILES);
        let total: usize = profile
            .files
            .iter()
            .map(|spec| spec.expected_definitions)
            .sum();
        assert_eq!(total, EXPECTED_DEFINITIONS);
        assert!(profile.groups.contains_key("all"));
        assert_eq!(profile.groups["all"].len(), EXPECTED_FILES);
        assert!(profile.files.iter().any(|spec| spec.style == "unittest"));
        assert!(profile.files.iter().any(|spec| spec.style == "pytest"));
    }

    #[test]
    fn repository_inventory_and_ci_wiring_pass() {
        let root = repository_root();
        let profile = load_valid_profile(&root).expect("valid profile");
        assert!(inventory_problems(&root, &profile).unwrap().is_empty());
        assert!(source_problems(&root, &profile).is_empty());
        assert!(verify_ci(&root).is_empty());
        assert!(verify_test_profile_files(&root, &profile).is_empty());
    }

    #[test]
    fn new_test_file_is_unclassified() {
        let manifest: BTreeSet<String> = ["tests/test_a.py".to_string()].into_iter().collect();
        let discovered: BTreeSet<String> = ["tests/test_a.py".to_string(), "tests/test_b.py".to_string()]
            .into_iter()
            .collect();
        let problems = inventory_problems_from_sets(&manifest, &discovered);
        assert!(problems.iter().any(|problem| problem.contains("unclassified test file")));
    }

    #[test]
    fn planted_failure_is_counted_and_reason_is_sanitized() {
        let profile = load_valid_profile(&repository_root()).expect("valid profile");
        let spec = &profile.files[0];
        let planted = "AssertionError: planted fixture failure\nSECRET_TOKEN=0123456789abcdef0123456789abcdef";
        let mut overrides = BTreeMap::new();
        overrides.insert(
            spec.required_cases[0].clone(),
            (CaseStatus::Failed, Some(planted)),
        );
        let report = evaluate_file(
            spec,
            &Outcome::Completed {
                exit_code: Some(1),
                cases: synthetic_cases(spec, &overrides),
                parse_error: None,
            },
        );
        assert!(!report.ok);
        assert_eq!(report.failed, 1);
        assert_eq!(report.passed, spec.expected_definitions - 1);
        let joined = report.reasons.join("\n");
        assert!(joined.contains("planted fixture failure"));
        assert!(!joined.contains("SECRET_TOKEN"));
        assert!(!joined.contains('\n'));
    }

    #[test]
    fn unavailable_optional_native_dependency_is_allowed_with_reason() {
        let profile = load_valid_profile(&repository_root()).expect("valid profile");
        let spec = profile
            .files
            .iter()
            .find(|spec| !spec.optional_cases.is_empty())
            .expect("optional case");
        let optional = &spec.optional_cases[0];
        let mut overrides = BTreeMap::new();
        overrides.insert(
            optional.name.clone(),
            (
                CaseStatus::Skipped,
                Some(optional.allowed_skip_reason.as_str()),
            ),
        );
        let report = evaluate_file(
            spec,
            &Outcome::Completed {
                exit_code: Some(0),
                cases: synthetic_cases(spec, &overrides),
                parse_error: None,
            },
        );
        assert!(report.ok, "{:?}", report.errors);
        assert_eq!(report.skipped, 1);
        assert!(report.reasons.join(" ").contains(&optional.allowed_skip_reason));
    }

    #[test]
    fn unexpected_optional_skip_reason_fails() {
        let profile = load_valid_profile(&repository_root()).expect("valid profile");
        let spec = profile
            .files
            .iter()
            .find(|spec| !spec.optional_cases.is_empty())
            .expect("optional case");
        let optional = &spec.optional_cases[0];
        let mut overrides = BTreeMap::new();
        overrides.insert(
            optional.name.clone(),
            (CaseStatus::Skipped, Some("unrelated reason")),
        );
        let report = evaluate_file(
            spec,
            &Outcome::Completed {
                exit_code: Some(0),
                cases: synthetic_cases(spec, &overrides),
                parse_error: None,
            },
        );
        assert!(!report.ok);
        assert!(report
            .errors
            .iter()
            .any(|error| error.contains("unexpected reason")));
    }

    #[test]
    fn all_skipped_zero_selected_and_missing_case_fail() {
        let profile = load_valid_profile(&repository_root()).expect("valid profile");
        let spec = &profile.files[0];
        let mut all_skipped = BTreeMap::new();
        for name in &spec.required_cases {
            all_skipped.insert(name.clone(), (CaseStatus::Skipped, Some("not run")));
        }
        let report = evaluate_file(
            spec,
            &Outcome::Completed {
                exit_code: Some(0),
                cases: synthetic_cases(spec, &all_skipped),
                parse_error: None,
            },
        );
        assert!(!report.ok);
        assert!(report
            .errors
            .iter()
            .any(|error| error.contains("entirely skipped")));

        let zero = evaluate_file(
            spec,
            &Outcome::Completed {
                exit_code: Some(0),
                cases: Vec::new(),
                parse_error: None,
            },
        );
        assert!(!zero.ok);
        assert!(zero.errors.iter().any(|error| error.contains("zero selected")));

        let missing = &spec.required_cases[0];
        let cases: Vec<ParsedCase> = synthetic_cases(spec, &BTreeMap::new())
            .into_iter()
            .filter(|case| &case.name != missing)
            .collect();
        let report = evaluate_file(
            spec,
            &Outcome::Completed {
                exit_code: Some(0),
                cases,
                parse_error: None,
            },
        );
        assert!(!report.ok);
        assert!(report
            .errors
            .iter()
            .any(|error| error.contains("missing mandatory case")));
    }

    #[test]
    fn junit_parser_reports_failure_error_skip_and_collection_error() {
        let xml = r#"<?xml version="1.0"?><testsuites><testsuite name="pytest" tests="4" failures="1" errors="1" skipped="1"><testcase classname="tests.test_x" name="test_ok" time="0.1"/><testcase classname="tests.test_x" name="test_fail" time="0.1"><failure message="AssertionError: &quot;planted&quot;">trace</failure></testcase><testcase classname="tests.test_x" name="test_error" time="0.1"><error message="RuntimeError: broke">trace</error></testcase><testcase classname="tests.test_x" name="test_skip"><skipped message="local Tesseract is absent"/></testcase></testsuite></testsuites>"#;
        let cases = collapse_cases(parse_junit(xml).expect("parse"));
        assert_eq!(cases.len(), 4);
        let failed = cases.iter().filter(|case| case.status == CaseStatus::Failed).count();
        let errored = cases.iter().filter(|case| case.status == CaseStatus::Errored).count();
        let skipped = cases.iter().filter(|case| case.status == CaseStatus::Skipped).count();
        assert_eq!((failed, errored, skipped), (1, 1, 1));

        let collection = r#"<testsuites><testsuite name="pytest" tests="0" errors="1"><testcase classname="" name="tests.test_bad"><error message="collection failure">trace</error></testcase></testsuite></testsuites>"#;
        let cases = parse_junit(collection).expect("parse collection");
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].status, CaseStatus::Errored);
    }

    #[test]
    fn timeout_memory_and_spawn_failures_are_bounded_errors() {
        let profile = load_valid_profile(&repository_root()).expect("valid profile");
        let spec = &profile.files[0];
        for outcome in [
            Outcome::TimedOut(45),
            Outcome::MemoryExceeded {
                limit_mib: 2048,
                observed_mib: 4096,
            },
            Outcome::SpawnFailed("missing interpreter".into()),
        ] {
            let report = evaluate_file(spec, &outcome);
            assert!(!report.ok);
            assert_eq!(report.errored, 1);
        }
    }

    #[test]
    fn sanitizer_removes_multiline_and_long_tokens() {
        let raw = "AssertionError: planted\n0123456789abcdef0123456789abcdef";
        let safe = sanitize_reason(raw);
        assert_eq!(safe, "AssertionError: planted");
        let token = sanitize_reason("token=0123456789abcdef0123456789abcdef failed");
        assert!(!token.contains("0123456789abcdef"));
        assert!(token.contains("<redacted>"));
        assert!(sanitize_reason(&"x".repeat(300)).chars().count() <= 181);
    }

    #[test]
    fn source_definition_accounting_rejects_extra_and_missing_cases() {
        let profile = load_valid_profile(&repository_root()).expect("valid profile");
        let spec = &profile.files[0];
        let mut source = String::new();
        for name in &spec.required_cases {
            source.push_str(&format!("    def {name}(self):\n        pass\n"));
        }
        assert!(source_definition_problems(spec, &source).is_empty());

        let extra = format!("{source}    def test_unreviewed_extra(self):\n        pass\n");
        let problems = source_definition_problems(spec, &extra);
        assert!(problems
            .iter()
            .any(|problem| problem.contains("source has") && problem.contains("expects")));

        let missing = spec.required_cases[0].clone();
        let shortened = source.replacen(&format!("def {missing}("), "def renamed_missing(", 1);
        let problems = source_definition_problems(spec, &shortened);
        assert!(problems
            .iter()
            .any(|problem| problem.contains("missing mandatory case")));
    }

    #[test]
    fn junit_parser_rejects_truncation_and_collapses_duplicate_statuses() {
        assert!(parse_junit(
            r#"<testsuites><testsuite name="pytest"><testcase classname="tests.test_x" name="test_x"/>"#
        )
        .is_err());
        assert!(parse_junit("").is_err());
        assert!(parse_junit(r#"<?xml version="1.0"?><testsuites/>"#)
            .expect("self-closing root")
            .is_empty());

        let duplicate = r#"<testsuites><testsuite name="pytest" tests="2"><testcase classname="tests.test_x" name="test_dup"/><testcase classname="tests.test_x" name="test_dup"><failure message="AssertionError: broke">trace</failure></testcase></testsuite></testsuites>"#;
        let cases = collapse_cases(parse_junit(duplicate).expect("parse duplicate"));
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].status, CaseStatus::Failed);
        assert_eq!(cases[0].reason.as_deref(), Some("AssertionError: broke"));
    }

    #[test]
    fn case_matching_accepts_parameterised_suffixes_only() {
        assert!(case_matches("test_x", "test_x"));
        assert!(case_matches("test_x", "test_x[a]"));
        assert!(case_matches("test_x", "test_x (case 1)"));
        assert!(!case_matches("test_x", "test_xy"));
        assert!(!case_matches("test_x", "prefix_test_x"));
    }

    #[test]
    fn read_capped_rejects_oversized_reports_and_memory_rounds_up() {
        let dir = unique_run_dir();
        fs::create_dir_all(&dir).expect("create temp dir");
        let path = dir.join("junit.xml");
        fs::write(&path, b"0123456789").expect("write fixture");
        assert_eq!(read_capped(&path, 10).expect("at limit"), "0123456789");
        let error = read_capped(&path, 9).expect_err("over limit");
        assert!(error.contains("exceeds"));
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(mib_for_rss_kib(1), 1);
        assert_eq!(mib_for_rss_kib(2048 * 1024), 2048);
        assert_eq!(mib_for_rss_kib(2048 * 1024 + 1), 2049);
    }

    #[test]
    fn profile_validation_rejects_escaping_requirements_and_misclassified_groups() {
        let mut profile = load_valid_profile(&repository_root()).expect("valid profile");
        profile.requirements = "../requirements-test.txt".into();
        assert!(profile_problems(&profile)
            .iter()
            .any(|problem| problem.contains("policy") || problem.contains("inside botmodels")));

        let mut profile = load_valid_profile(&repository_root()).expect("valid profile");
        profile
            .groups
            .get_mut("unittest")
            .expect("unittest group")
            .push("tests/test_ocr_service.py".into());
        assert!(profile_problems(&profile)
            .iter()
            .any(|problem| problem.contains("group `unittest` includes")));
    }

    #[test]
    fn requirements_profile_requires_active_cpu_index_not_comment() {
        let root = unique_run_dir();
        fs::create_dir_all(root.join("botmodels/scripts")).expect("create fixture tree");
        fs::write(
            root.join("botmodels/requirements.txt"),
            "fastapi==0.133.0\n",
        )
        .expect("write runtime requirements");
        fs::write(
            root.join("botmodels/scripts/wheelhouse.py"),
            "TORCH_INDEX = \"https://download.pytorch.org/whl/cpu\"\n",
        )
        .expect("write wheelhouse");
        fs::write(
            root.join("botmodels/scripts/prepare_test_env.sh"),
            "check_python_312() { test 3.12; }\n\"$venv/bin/python\" -m pip install -r requirements-test.txt\n",
        )
        .expect("write prepare script");
        let commented = "# --extra-index-url https://download.pytorch.org/whl/cpu\n--extra-index-url https://download.pytorch.org/whl/cu121\npytest==8.3.5\ntorch==2.9.0+cpu\n";
        fs::write(root.join("botmodels/requirements-test.txt"), commented)
            .expect("write commented requirements");
        let profile = load_valid_profile(&repository_root()).expect("valid profile");
        let problems = verify_test_profile_files(&root, &profile);
        assert!(problems
            .iter()
            .any(|problem| problem.contains("enable the wheelhouse CPU torch index")));
        assert!(problems
            .iter()
            .any(|problem| problem.contains("must not enable CUDA")));

        let active = "--extra-index-url https://download.pytorch.org/whl/cpu\npytest==8.3.5\ntorch==2.9.0+cpu\n";
        fs::write(root.join("botmodels/requirements-test.txt"), active)
            .expect("write active requirements");
        assert!(verify_test_profile_files(&root, &profile).is_empty());
        let _ = fs::remove_dir_all(&root);
    }
}

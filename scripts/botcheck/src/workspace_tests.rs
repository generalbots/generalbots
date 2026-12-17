//! Shared workspace inventory and CI Rust test-selection checker (#4162).
//!
//! The inventory derives package roots from the root `Cargo.toml`
//! `[workspace].members` table, assigns every `.rs` file to the deepest
//! matching member (so a nested member is never counted by its parent), and
//! keeps package names separate from member paths (renamed packages).
//!
//! The selection report walks `.github/workflows/ci.yml` for `cargo test -p`
//! invocations, classifies each workspace member into full library, full
//! binary, platform-specific, integration-only, filtered or deferred, and
//! requires every deferred member to carry a reviewed owner/reason/follow-up
//! disposition from `workspace-test-matrix.toml`.

use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use toml::Value as TomlValue;

pub const DEFAULT_CONFIG: &str = "workspace-test-matrix.toml";
pub const DEFAULT_WORKFLOW: &str = ".github/workflows/ci.yml";
pub const COVERAGE_PAGE: &str = "botbook/src/12-ecosystem-reference/unit-coverage.md";

const SKIP_DIRS: [&str; 5] = ["target", "node_modules", ".git", "work", "botserver-stack"];
const EXPECTED_KEYS: [&str; 9] = [
    "members",
    "members_with_test_markers",
    "full_library",
    "full_binary",
    "filtered",
    "platform_specific",
    "integration_only",
    "deferred",
    "exclusions",
];
const CATEGORY_KEYS: [&str; 6] = [
    "full_library",
    "full_binary",
    "filtered",
    "platform_specific",
    "integration_only",
    "deferred",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceMember {
    pub package: String,
    pub path: String,
    pub lib: bool,
    pub bins: Vec<String>,
    pub integration_tests: Vec<String>,
    pub test_functions: usize,
    pub test_names: Vec<String>,
    pub rs_files: usize,
    pub feature_test_files: usize,
    pub topics: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceExclusion {
    pub path: String,
    pub package: Option<String>,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct Inventory {
    pub root: PathBuf,
    pub members: Vec<WorkspaceMember>,
    pub exclusions: Vec<WorkspaceExclusion>,
    pub total_tests: usize,
    pub total_files: usize,
}

#[derive(Clone, Debug)]
pub struct Disposition {
    pub class: String,
    pub owner: String,
    pub reason: String,
    pub follow_up: String,
    pub crates: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Fixture {
    pub id: String,
    pub package: String,
    pub target: String,
    pub target_name: Option<String>,
    pub features: Vec<String>,
    pub no_default_features: bool,
    pub selector: String,
    pub job: Option<String>,
    pub required_tests: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct MatrixConfig {
    pub workflow: String,
    pub expected: BTreeMap<String, usize>,
    pub dispositions: Vec<Disposition>,
    pub fixtures: Vec<Fixture>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub job: String,
    pub package: String,
    pub target: String,
    pub target_name: Option<String>,
    pub features: Vec<String>,
    pub no_default_features: bool,
    pub all_features: bool,
    pub selector: Option<String>,
    pub raw: String,
    pub platform_specific: bool,
}

impl Invocation {
    pub fn feature_mode(&self) -> bool {
        !self.features.is_empty() || self.no_default_features || self.all_features
    }

    pub fn full_library(&self) -> bool {
        self.target == "lib" && self.selector.is_none() && !self.feature_mode()
    }

    pub fn full_binary(&self) -> bool {
        self.target == "bin"
            && self.target_name.is_some()
            && self.selector.is_none()
            && !self.feature_mode()
    }

    pub fn unfiltered_integration(&self) -> bool {
        (self.target == "test" || self.target == "tests")
            && self.selector.is_none()
            && !self.feature_mode()
    }
}

#[derive(Clone, Debug)]
pub struct MemberSelection {
    pub member: WorkspaceMember,
    pub category: String,
    pub invocations: Vec<Invocation>,
    pub disposition: Option<Disposition>,
}

#[derive(Clone, Debug)]
pub struct MatrixReport {
    pub root: PathBuf,
    pub config: MatrixConfig,
    pub inventory: Inventory,
    pub invocations: Vec<Invocation>,
    pub members: Vec<MemberSelection>,
    pub counts: BTreeMap<String, usize>,
    pub coverage_floors: Vec<String>,
    pub linked_doc: String,
    pub errors: Vec<String>,
}

impl MatrixReport {
    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }
}

#[derive(Clone, Debug, Default)]
pub struct ParsedTestLog {
    pub passed: usize,
    pub failed: usize,
    pub ignored: usize,
    pub filtered_out: usize,
    pub saw_result: bool,
    pub tests: BTreeMap<String, String>,
}

fn normalize_rel(raw: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let normalized = raw.replace('\\', "/");
    for part in normalized.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn join_rel(base: &str, name: &str) -> String {
    if base.is_empty() {
        normalize_rel(name)
    } else {
        normalize_rel(&format!("{base}/{name}"))
    }
}

fn leading_spaces(line: &str) -> usize {
    line.chars().take_while(|ch| *ch == ' ').count()
}

fn parse_toml(path: &Path) -> Result<TomlValue, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    toml::from_str(&text).map_err(|error| format!("cannot parse {}: {error}", path.display()))
}

fn string_array(value: Option<&TomlValue>, label: &str) -> Result<Vec<String>, String> {
    let Some(value) = value else {
        return Err(format!("{label}: expected an array of strings"));
    };
    let Some(items) = value.as_array() else {
        return Err(format!("{label}: expected an array of strings"));
    };
    let mut out = Vec::new();
    for item in items {
        let Some(text) = item.as_str() else {
            return Err(format!("{label}: expected an array of strings"));
        };
        out.push(text.to_string());
    }
    Ok(out)
}

fn collect_dir_tree(root: &Path, rel: &str, out: &mut Vec<String>) -> Result<(), String> {
    out.push(rel.to_string());
    let directory = if rel.is_empty() { root.to_path_buf() } else { root.join(rel) };
    let entries = match fs::read_dir(&directory) {
        Ok(entries) => entries,
        Err(_) => return Ok(()),
    };
    let mut names: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        if entry.path().is_dir() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !SKIP_DIRS.contains(&name.as_str()) {
                names.push(name);
            }
        }
    }
    names.sort();
    for name in names {
        collect_dir_tree(root, &join_rel(rel, &name), out)?;
    }
    Ok(())
}

fn expand_member_pattern(root: &Path, pattern: &str) -> Result<Vec<String>, String> {
    let normalized = normalize_rel(pattern);
    if !normalized.contains('*') {
        return Ok(vec![normalized]);
    }
    let mut candidates = vec![String::new()];
    for segment in normalized.split('/') {
        let mut next = Vec::new();
        for base in &candidates {
            if segment == "*" {
                let directory = if base.is_empty() { root.to_path_buf() } else { root.join(base) };
                let mut names: Vec<String> = Vec::new();
                let entries = fs::read_dir(&directory)
                    .map_err(|error| format!("cannot read {}: {error}", directory.display()))?;
                for entry in entries {
                    let entry = entry.map_err(|error| format!("cannot read {}: {error}", directory.display()))?;
                    if entry.path().is_dir() {
                        names.push(entry.file_name().to_string_lossy().into_owned());
                    }
                }
                names.sort();
                for name in names {
                    next.push(join_rel(base, &name));
                }
            } else if segment == "**" {
                let mut all = Vec::new();
                collect_dir_tree(root, base, &mut all)?;
                next.extend(all);
            } else {
                next.push(join_rel(base, segment));
            }
        }
        candidates = next;
    }
    candidates.sort();
    candidates.dedup();
    candidates.retain(|path| root.join(path).join("Cargo.toml").is_file());
    Ok(candidates)
}

fn package_targets(
    root: &Path,
    member_path: &str,
    manifest: &TomlValue,
    package: &str,
) -> (bool, Vec<String>, Vec<String>) {
    let base = root.join(member_path);
    let has_lib = manifest.get("lib").is_some() || base.join("src/lib.rs").is_file();
    let mut bins: BTreeSet<String> = BTreeSet::new();
    if let Some(entries) = manifest.get("bin").and_then(TomlValue::as_array) {
        for entry in entries {
            if let Some(name) = entry.get("name").and_then(TomlValue::as_str) {
                bins.insert(name.to_string());
            }
        }
    }
    if base.join("src/main.rs").is_file() {
        bins.insert(package.to_string());
    }
    let mut integration_tests: BTreeSet<String> = BTreeSet::new();
    if let Some(entries) = manifest.get("test").and_then(TomlValue::as_array) {
        for entry in entries {
            if let Some(name) = entry.get("name").and_then(TomlValue::as_str) {
                integration_tests.insert(name.to_string());
            }
        }
    }
    let tests_dir = base.join("tests");
    if tests_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&tests_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                    if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
                        integration_tests.insert(stem.to_string());
                    }
                }
            }
        }
    }
    (has_lib, bins.into_iter().collect(), integration_tests.into_iter().collect())
}

struct TestScan {
    test_attr: Regex,
    test_name: Regex,
}

impl TestScan {
    fn new() -> Result<Self, String> {
        let test_attr = Regex::new(r"(?m)^\s*#\[(?:tokio::)?test(?:\([^\]]*\))?\]")
            .map_err(|error| format!("invalid test attribute regex: {error}"))?;
        let test_name = Regex::new(
            r"(?m)^\s*#\[(?:tokio::)?test(?:\([^\]]*\))?\]\s*\n\s*(?:pub\s+)?(?:async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)",
        )
        .map_err(|error| format!("invalid test name regex: {error}"))?;
        Ok(Self { test_attr, test_name })
    }
}

fn walk_member_files(
    root: &Path,
    current_dir: &Path,
    rel_dir: &str,
    member_path: &str,
    member_paths: &BTreeSet<String>,
    scan: &TestScan,
    out: &mut Vec<(String, String)>,
) -> Result<(), String> {
    let entries = fs::read_dir(current_dir)
        .map_err(|error| format!("cannot read {}: {error}", current_dir.display()))?;
    let mut items: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read {}: {error}", current_dir.display()))?;
        items.push(entry.path());
    }
    items.sort();
    for path in items {
        let name = path.file_name().map(|value| value.to_string_lossy().into_owned()).unwrap_or_default();
        let child_rel = join_rel(rel_dir, &name);
        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            if child_rel != member_path && member_paths.contains(&child_rel) {
                // Nested workspace member: counted by its own member root.
                continue;
            }
            walk_member_files(root, &path, &child_rel, member_path, member_paths, scan, out)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            let text = fs::read_to_string(&path).unwrap_or_default();
            out.push((child_rel, text));
        }
    }
    let _ = root;
    Ok(())
}

pub fn load_inventory(root: &Path) -> Result<Inventory, String> {
    let root_manifest = parse_toml(&root.join("Cargo.toml"))?;
    let workspace = root_manifest
        .get("workspace")
        .and_then(TomlValue::as_table)
        .ok_or_else(|| "root Cargo.toml has no [workspace] table".to_string())?;
    let member_patterns = string_array(workspace.get("members"), "workspace.members")?;
    let exclude_patterns = match workspace.get("exclude") {
        Some(value) => string_array(Some(value), "workspace.exclude")?,
        None => Vec::new(),
    };
    let excluded_paths: BTreeSet<String> = exclude_patterns
        .iter()
        .map(|pattern| normalize_rel(pattern))
        .collect();

    let mut member_paths: BTreeSet<String> = BTreeSet::new();
    for pattern in &member_patterns {
        for expanded in expand_member_pattern(root, pattern)? {
            if excluded_paths
                .iter()
                .any(|excluded| expanded == *excluded || expanded.starts_with(&format!("{excluded}/")))
            {
                continue;
            }
            member_paths.insert(expanded);
        }
    }

    let scan = TestScan::new()?;
    let mut members: Vec<WorkspaceMember> = Vec::new();
    let mut seen_packages: BTreeSet<String> = BTreeSet::new();
    let mut total_tests = 0usize;
    let mut total_files = 0usize;
    for member_path in &member_paths {
        let manifest_path = root.join(member_path).join("Cargo.toml");
        if !manifest_path.is_file() {
            return Err(format!("workspace member `{member_path}` has no Cargo.toml"));
        }
        let manifest = parse_toml(&manifest_path)?;
        let package = manifest
            .get("package")
            .and_then(TomlValue::as_table)
            .and_then(|table| table.get("name"))
            .and_then(TomlValue::as_str)
            .ok_or_else(|| format!("workspace member `{member_path}` has no [package].name"))?
            .to_string();
        if !seen_packages.insert(package.clone()) {
            return Err(format!("duplicate workspace package name `{package}`"));
        }
        let (lib, bins, integration_tests) =
            package_targets(root, member_path, &manifest, &package);
        let mut files: Vec<(String, String)> = Vec::new();
        walk_member_files(
            root,
            &root.join(member_path),
            member_path,
            member_path,
            &member_paths,
            &scan,
            &mut files,
        )?;
        let mut test_functions = 0usize;
        let mut test_names: BTreeSet<String> = BTreeSet::new();
        let mut topics: BTreeSet<String> = BTreeSet::new();
        let mut feature_test_files = 0usize;
        for (file_rel, text) in &files {
            let count = scan.test_attr.find_iter(text).count();
            test_functions += count;
            for captures in scan.test_name.captures_iter(text) {
                if let Some(name) = captures.get(1) {
                    test_names.insert(name.as_str().to_string());
                }
            }
            if count > 0 && text.contains("#[cfg(feature") {
                feature_test_files += 1;
            }
            let name = file_rel.rsplit('/').next().unwrap_or(file_rel);
            if let Some(stem) = name.strip_suffix("_tests.rs") {
                topics.insert(stem.to_string());
            } else if file_rel.contains("/tests/") || file_rel.starts_with("tests/") {
                if let Some(stem) = Path::new(name).file_stem().and_then(|value| value.to_str()) {
                    topics.insert(format!("{stem} (integration)"));
                }
            }
        }
        let file_count = files.len();
        total_tests += test_functions;
        total_files += file_count;
        members.push(WorkspaceMember {
            package,
            path: member_path.clone(),
            lib,
            bins,
            integration_tests,
            test_functions,
            test_names: test_names.into_iter().collect(),
            rs_files: file_count,
            feature_test_files,
            topics: topics.into_iter().collect(),
        });
    }
    members.sort_by(|left, right| left.package.cmp(&right.package));

    let mut exclusions: Vec<WorkspaceExclusion> = Vec::new();
    let mut exclusion_paths: BTreeSet<String> = BTreeSet::new();
    for path in &excluded_paths {
        let manifest = root.join(path).join("Cargo.toml");
        let package = parse_toml(&manifest).ok().and_then(|value| {
            value
                .get("package")
                .and_then(TomlValue::as_table)
                .and_then(|table| table.get("name"))
                .and_then(TomlValue::as_str)
                .map(str::to_string)
        });
        let reason = if path.starts_with("3rdparty/") {
            "vendored third-party code"
        } else if manifest.is_file()
            && parse_toml(&manifest)
                .ok()
                .map(|value| value.get("workspace").is_some())
                .unwrap_or(false)
        {
            "standalone workspace"
        } else {
            "excluded by root Cargo.toml"
        };
        exclusion_paths.insert(path.clone());
        exclusions.push(WorkspaceExclusion {
            path: path.clone(),
            package,
            reason: reason.to_string(),
        });
    }

    let mut manifests = Vec::new();
    collect_manifests(root, "", &mut manifests)?;
    manifests.sort();
    for rel in manifests {
        if rel == "Cargo.toml" || member_paths.contains(&rel) {
            continue;
        }
        if member_paths
            .iter()
            .any(|member| rel.starts_with(&format!("{member}/")))
        {
            continue;
        }
        if exclusion_paths
            .iter()
            .any(|excluded| rel == *excluded || rel.starts_with(&format!("{excluded}/")))
        {
            continue;
        }
        let path = root.join(&rel);
        let Ok(manifest) = parse_toml(&path) else {
            continue;
        };
        if manifest.get("workspace").is_none() {
            continue;
        }
        let package = manifest
            .get("package")
            .and_then(TomlValue::as_table)
            .and_then(|table| table.get("name"))
            .and_then(TomlValue::as_str)
            .map(str::to_string);
        exclusion_paths.insert(rel.clone());
        exclusions.push(WorkspaceExclusion {
            path: rel,
            package,
            reason: "standalone workspace".to_string(),
        });
    }
    exclusions.sort_by(|left, right| left.path.cmp(&right.path));

    Ok(Inventory {
        root: root.to_path_buf(),
        members,
        exclusions,
        total_tests,
        total_files,
    })
}

fn collect_manifests(root: &Path, rel_dir: &str, out: &mut Vec<String>) -> Result<(), String> {
    let directory = if rel_dir.is_empty() { root.to_path_buf() } else { root.join(rel_dir) };
    let entries = fs::read_dir(&directory)
        .map_err(|error| format!("cannot read {}: {error}", directory.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read {}: {error}", directory.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let child_rel = join_rel(rel_dir, &name);
        if entry.path().is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            collect_manifests(root, &child_rel, out)?;
        } else if name == "Cargo.toml" {
            out.push(child_rel);
        }
    }
    Ok(())
}

fn required_string(table: &toml::map::Map<String, TomlValue>, key: &str, label: &str) -> Result<String, String> {
    let Some(value) = table.get(key).and_then(TomlValue::as_str) else {
        return Err(format!("{label} needs a string `{key}`"));
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(format!("{label} needs a non-empty `{key}`"));
    }
    Ok(trimmed.to_string())
}

pub fn load_config(root: &Path, path: &Path) -> Result<MatrixConfig, String> {
    let config_path = if path.is_absolute() { path.to_path_buf() } else { root.join(path) };
    let value = parse_toml(&config_path)?;
    let table = value
        .as_table()
        .ok_or_else(|| format!("{}: top-level table expected", config_path.display()))?;
    let workflow = table
        .get("meta")
        .and_then(TomlValue::as_table)
        .and_then(|meta| meta.get("workflow"))
        .and_then(TomlValue::as_str)
        .map(|value| normalize_rel(value))
        .unwrap_or_else(|| DEFAULT_WORKFLOW.to_string());

    let mut expected: BTreeMap<String, usize> = BTreeMap::new();
    if let Some(raw) = table.get("expected") {
        let Some(expected_table) = raw.as_table() else {
            return Err("workspace-test-matrix.toml: [expected] must be a table".to_string());
        };
        for (key, value) in expected_table {
            if !EXPECTED_KEYS.contains(&key.as_str()) {
                return Err(format!("workspace-test-matrix.toml: unknown expected count `{key}`"));
            }
            let Some(number) = value.as_integer() else {
                return Err(format!("workspace-test-matrix.toml: expected.{key} must be an integer"));
            };
            if number < 0 {
                return Err(format!("workspace-test-matrix.toml: expected.{key} must be non-negative"));
            }
            expected.insert(key.clone(), number as usize);
        }
    }
    if !expected.contains_key("members") {
        return Err("workspace-test-matrix.toml: [expected] needs `members` (stale-count guard)".to_string());
    }

    let mut dispositions: Vec<Disposition> = Vec::new();
    if let Some(raw) = table.get("disposition") {
        let Some(entries) = raw.as_array() else {
            return Err("workspace-test-matrix.toml: [[disposition]] must be an array of tables".to_string());
        };
        for (index, entry) in entries.iter().enumerate() {
            let label = format!("[[disposition]] #{}", index + 1);
            let Some(table) = entry.as_table() else {
                return Err(format!("{label} must be a table"));
            };
            let class = table
                .get("class")
                .and_then(TomlValue::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or("deferred")
                .to_string();
            let owner = required_string(table, "owner", &label)?;
            let reason = required_string(table, "reason", &label)?;
            if reason.chars().count() < 20 {
                return Err(format!("{label} needs a real reason (>= 20 chars)"));
            }
            let follow_up = required_string(table, "follow_up", &label)?;
            let mut crates: Vec<String> = Vec::new();
            if let Some(item) = table.get("crate").and_then(TomlValue::as_str) {
                crates.push(item.trim().to_string());
            }
            if table.get("crates").is_some() {
                crates.extend(string_array(table.get("crates"), &format!("{label}.crates"))?);
            }
            crates = crates
                .into_iter()
                .map(|item| item.trim().to_string())
                .filter(|item| !item.is_empty())
                .collect();
            if crates.is_empty() {
                return Err(format!("{label} needs `crate` or `crates`"));
            }
            dispositions.push(Disposition {
                class,
                owner,
                reason,
                follow_up,
                crates,
            });
        }
    }

    let mut fixtures: Vec<Fixture> = Vec::new();
    if let Some(raw) = table.get("fixture") {
        let Some(entries) = raw.as_array() else {
            return Err("workspace-test-matrix.toml: [[fixture]] must be an array of tables".to_string());
        };
        let mut seen_ids: BTreeSet<String> = BTreeSet::new();
        for (index, entry) in entries.iter().enumerate() {
            let label = format!("[[fixture]] #{}", index + 1);
            let Some(table) = entry.as_table() else {
                return Err(format!("{label} must be a table"));
            };
            let id = required_string(table, "id", &label)?;
            if !seen_ids.insert(id.clone()) {
                return Err(format!("{label}: duplicate fixture id `{id}`"));
            }
            let package = required_string(table, "crate", &label)?;
            let target = table
                .get("target")
                .and_then(TomlValue::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or("lib")
                .to_string();
            let target_name = table
                .get("target_name")
                .and_then(TomlValue::as_str)
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty());
            let features = match table.get("features") {
                Some(value) => string_array(Some(value), &format!("{label}.features"))?
                    .into_iter()
                    .map(|item| item.trim().to_string())
                    .filter(|item| !item.is_empty())
                    .collect(),
                None => Vec::new(),
            };
            let no_default_features = table
                .get("no_default_features")
                .and_then(TomlValue::as_bool)
                .unwrap_or(false);
            let selector = required_string(table, "selector", &label)?;
            let job = table
                .get("job")
                .and_then(TomlValue::as_str)
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty());
            let required_tests = string_array(table.get("required_tests"), &format!("{label}.required_tests"))?;
            if required_tests.is_empty() {
                return Err(format!("{label} needs at least one required test"));
            }
            fixtures.push(Fixture {
                id,
                package,
                target,
                target_name,
                features,
                no_default_features,
                selector,
                job,
                required_tests,
            });
        }
    }

    Ok(MatrixConfig {
        workflow,
        expected,
        dispositions,
        fixtures,
    })
}

fn extract_matrix_crates(lines: &[String]) -> Vec<String> {
    for (index, line) in lines.iter().enumerate() {
        let trimmed_line = line.trim();
        if let Some(rest) = trimmed_line.strip_prefix("crate:") {
            let rest = rest.trim();
            if rest.starts_with('[') && rest.ends_with(']') {
                let inner = &rest[1..rest.len() - 1];
                let crates: Vec<String> = inner
                    .split(',')
                    .map(|item| item.trim().trim_matches('"').trim_matches('\'').to_string())
                    .filter(|item| !item.is_empty())
                    .collect();
                if !crates.is_empty() {
                    return crates;
                }
            }
        }
        if trimmed_line != "crate:" {
            continue;
        }
        let indent = leading_spaces(line);
        let mut crates = Vec::new();
        for next in &lines[index + 1..] {
            let trimmed = next.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let next_indent = leading_spaces(next);
            if next_indent <= indent {
                break;
            }
            if let Some(rest) = trimmed.strip_prefix("- ") {
                let name = rest.trim().trim_matches('"').trim_matches('\'').to_string();
                if !name.is_empty() {
                    crates.push(name);
                }
            }
        }
        if !crates.is_empty() {
            return crates;
        }
    }
    Vec::new()
}

fn tokenize_command(command: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for ch in command.chars() {
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            } else {
                current.push(ch);
            }
        } else if ch == '\'' || ch == '"' {
            quote = Some(ch);
        } else if ch.is_whitespace() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

fn parse_cargo_test_command(
    job: &str,
    matrix_crates: &[String],
    platform_specific: bool,
    command: &str,
) -> Vec<Invocation> {
    let mut sanitized = command.to_string();
    if let Ok(pattern) = Regex::new(r"\$\{\{\s*matrix\.crate\s*\}\}") {
        sanitized = pattern.replace_all(&sanitized, "__MATRIX_CRATE__").into_owned();
    }
    let tokens = tokenize_command(&sanitized);
    let Some(test_index) = tokens.iter().position(|token| token.as_str() == "test") else {
        return Vec::new();
    };
    if test_index == 0 || tokens.get(test_index - 1).map(String::as_str) != Some("cargo") {
        return Vec::new();
    }
    let mut package: Option<String> = None;
    let mut target = "default".to_string();
    let mut target_name: Option<String> = None;
    let mut features: Vec<String> = Vec::new();
    let mut no_default_features = false;
    let mut all_features = false;
    let mut selector_parts: Vec<String> = Vec::new();
    let mut harness_args: Vec<String> = Vec::new();
    let mut in_harness = false;
    let mut index = test_index + 1;
    while index < tokens.len() {
        let token = &tokens[index];
        if in_harness {
            if token == "|" || token == "&&" || token == ";" || token.starts_with("2>") {
                break;
            }
            harness_args.push(token.clone());
            index += 1;
            continue;
        }
        if token == "|" || token == "&&" || token == ";" || token.starts_with("2>") || token.starts_with('>') {
            break;
        }
        match token.as_str() {
            "-p" | "--package" => {
                if let Some(value) = tokens.get(index + 1) {
                    package = Some(value.trim_matches('"').to_string());
                    index += 1;
                }
            }
            "--lib" => target = "lib".to_string(),
            "--bin" => {
                target = "bin".to_string();
                if let Some(value) = tokens.get(index + 1) {
                    target_name = Some(value.trim_matches('"').to_string());
                    index += 1;
                }
            }
            "--test" => {
                target = "test".to_string();
                if let Some(value) = tokens.get(index + 1) {
                    target_name = Some(value.trim_matches('"').to_string());
                    index += 1;
                }
            }
            "--tests" => target = "tests".to_string(),
            "--bins" => target = "bins".to_string(),
            "--all-targets" => target = "all".to_string(),
            "--features" => {
                if let Some(value) = tokens.get(index + 1) {
                    features.extend(value.split(',').map(|item| item.trim().to_string()).filter(|item| !item.is_empty()));
                    index += 1;
                }
            }
            "--no-default-features" => no_default_features = true,
            "--all-features" => all_features = true,
            "--" => in_harness = true,
            "--manifest-path" | "--target" | "--profile" | "--color" | "--config" | "--jobs" | "-j" | "--test-threads" => {
                index += 1;
            }
            other => {
                if let Some(value) = other.strip_prefix("--package=") {
                    package = Some(value.trim_matches('"').to_string());
                } else if let Some(value) = other.strip_prefix("--features=") {
                    features.extend(value.split(',').map(|item| item.trim().to_string()).filter(|item| !item.is_empty()));
                } else if let Some(value) = other.strip_prefix("--bin=") {
                    target = "bin".to_string();
                    target_name = Some(value.to_string());
                } else if let Some(value) = other.strip_prefix("--test=") {
                    target = "test".to_string();
                    target_name = Some(value.to_string());
                } else if other.starts_with('-') {
                    // Boolean flag or an unmodeled option; do not treat as test filter.
                } else {
                    selector_parts.push(other.to_string());
                }
            }
        }
        index += 1;
    }
    let harness_filter = harness_args.iter().any(|token| {
        token == "--ignored" || !token.starts_with('-')
    });
    let selector = if !selector_parts.is_empty() {
        Some(selector_parts.join(" "))
    } else if harness_filter && !harness_args.is_empty() {
        Some(harness_args.join(" "))
    } else {
        None
    };
    features.sort();
    features.dedup();
    let Some(package) = package else {
        return Vec::new();
    };
    let mut packages: Vec<String> = Vec::new();
    if package == "__MATRIX_CRATE__" {
        packages.extend(matrix_crates.iter().cloned());
    } else {
        packages.push(package);
    }
    let mut out = Vec::new();
    for package in packages {
        out.push(Invocation {
            job: job.to_string(),
            package,
            target: target.clone(),
            target_name: target_name.clone(),
            features: features.clone(),
            no_default_features,
            all_features,
            selector: selector.clone(),
            raw: command.trim().to_string(),
            platform_specific,
        });
    }
    out
}

fn invocation_commands(line: &str) -> Vec<String> {
    let mut commands = Vec::new();
    let mut rest = line.trim();
    if rest.starts_with('#') {
        return commands;
    }
    let mut cursor = 0usize;
    while let Some(offset) = rest[cursor..].find("cargo test") {
        let start = cursor + offset;
        let before = rest[..start].chars().last();
        if let Some(ch) = before {
            if ch.is_alphanumeric() || ch == '_' || ch == '-' {
                cursor = start + "cargo test".len();
                continue;
            }
        }
        let mut tail = &rest[start..];
        for marker in [" |", " &&", " ;", " 2>"] {
            if let Some(index) = tail.find(marker) {
                tail = &tail[..index];
            }
        }
        if let Some(index) = tail.find('#') {
            tail = &tail[..index];
        }
        let command = tail.trim();
        if !command.is_empty() {
            commands.push(command.to_string());
        }
        break;
    }
    commands
}

pub fn parse_workflow_invocations(root: &Path, workflow_rel: &str) -> Result<Vec<Invocation>, String> {
    let path = root.join(workflow_rel);
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    Ok(parse_invocations_from_text(&text))
}

pub fn parse_invocations_from_text(text: &str) -> Vec<Invocation> {
    let lines: Vec<&str> = text.lines().collect();
    let mut jobs: Vec<(String, Vec<String>)> = Vec::new();
    let mut current: Option<(String, Vec<String>)> = None;
    for line in &lines {
        if line.starts_with("  ") && !line.starts_with("    ") {
            let trimmed = line.trim();
            if let Some(name) = trimmed.strip_suffix(':') {
                let valid = !name.is_empty()
                    && name
                        .chars()
                        .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-');
                if valid {
                    if let Some(job) = current.take() {
                        jobs.push(job);
                    }
                    current = Some((name.to_string(), Vec::new()));
                    continue;
                }
            }
        }
        if let Some((_, job_lines)) = current.as_mut() {
            job_lines.push((*line).to_string());
        }
    }
    if let Some(job) = current.take() {
        jobs.push(job);
    }

    let mut invocations: Vec<Invocation> = Vec::new();
    for (job_name, job_lines) in jobs {
        let matrix_crates = extract_matrix_crates(&job_lines);
        let platform_specific = job_name == "botapp-security"
            || job_lines.iter().any(|line| line.contains("libwebkit2gtk"));
        let mut pending = String::new();
        for line in &job_lines {
            let trimmed = line.trim();
            if pending.is_empty() && (trimmed.is_empty() || trimmed.starts_with('#')) {
                continue;
            }
            let without_continuation = trimmed.strip_suffix('\\').unwrap_or(trimmed).trim_end();
            if pending.is_empty() {
                pending = without_continuation.to_string();
            } else if !without_continuation.is_empty() {
                pending.push(' ');
                pending.push_str(without_continuation);
            }
            if trimmed.ends_with('\\') {
                continue;
            }
            let logical = std::mem::take(&mut pending);
            for command in invocation_commands(&logical) {
                invocations.extend(parse_cargo_test_command(
                    &job_name,
                    &matrix_crates,
                    platform_specific,
                    &command,
                ));
            }
        }
        if !pending.is_empty() {
            for command in invocation_commands(&pending) {
                invocations.extend(parse_cargo_test_command(
                    &job_name,
                    &matrix_crates,
                    platform_specific,
                    &command,
                ));
            }
        }
    }
    invocations.sort_by(|left, right| {
        left.package
            .cmp(&right.package)
            .then_with(|| left.job.cmp(&right.job))
            .then_with(|| left.raw.cmp(&right.raw))
    });
    invocations
}

pub fn classify_invocations(invocations: &[Invocation]) -> String {
    if invocations.is_empty() {
        return "deferred".to_string();
    }
    if invocations.iter().any(Invocation::full_library) {
        return "full_library".to_string();
    }
    if invocations.iter().any(Invocation::full_binary) {
        return "full_binary".to_string();
    }
    if invocations.iter().any(|inv| inv.platform_specific) {
        return "platform_specific".to_string();
    }
    if invocations.iter().any(Invocation::unfiltered_integration) {
        return "integration_only".to_string();
    }
    "filtered".to_string()
}

fn load_coverage_floors(root: &Path) -> Vec<String> {
    let path = root.join("coverage-exclusions.toml");
    let Ok(value) = parse_toml(&path) else {
        return Vec::new();
    };
    let mut floors: Vec<String> = value
        .get("floors")
        .and_then(TomlValue::as_table)
        .map(|table| table.keys().cloned().collect())
        .unwrap_or_default();
    floors.sort();
    floors
}

pub fn build_matrix_report(root: &Path, config_path: Option<&Path>) -> Result<MatrixReport, String> {
    let inventory = load_inventory(root)?;
    let config_relative = config_path.unwrap_or_else(|| Path::new(DEFAULT_CONFIG));
    let config = load_config(root, config_relative)?;
    let invocations = parse_workflow_invocations(root, &config.workflow)?;
    let coverage_floors = load_coverage_floors(root);
    let mut errors: Vec<String> = Vec::new();

    let mut invocation_by_package: BTreeMap<String, Vec<Invocation>> = BTreeMap::new();
    for invocation in &invocations {
        invocation_by_package
            .entry(invocation.package.clone())
            .or_default()
            .push(invocation.clone());
    }
    let member_names: BTreeSet<String> = inventory.members.iter().map(|member| member.package.clone()).collect();

    let mut disposition_index: BTreeMap<String, usize> = BTreeMap::new();
    for (index, disposition) in config.dispositions.iter().enumerate() {
        if disposition.class != "deferred" {
            errors.push(format!(
                "[[disposition]] #{} has unsupported class `{}` for an unselected member (use `deferred`)",
                index + 1,
                disposition.class
            ));
        }
        for crate_name in &disposition.crates {
            if !member_names.contains(crate_name) {
                errors.push(format!(
                    "[[disposition]] #{} names unknown workspace member `{crate_name}` (stale disposition)",
                    index + 1
                ));
            }
            if let Some(previous) = disposition_index.insert(crate_name.clone(), index) {
                errors.push(format!(
                    "`{crate_name}` is named by both [[disposition]] #{} and #{}",
                    previous + 1,
                    index + 1
                ));
            }
        }
    }

    let mut members: Vec<MemberSelection> = Vec::new();
    let mut counts: BTreeMap<String, usize> = CATEGORY_KEYS
        .iter()
        .map(|key| ((*key).to_string(), 0usize))
        .collect();
    for member in &inventory.members {
        let mut member_invocations = invocation_by_package
            .get(&member.package)
            .cloned()
            .unwrap_or_default();
        member_invocations.sort_by(|left, right| {
            left.job
                .cmp(&right.job)
                .then_with(|| left.raw.cmp(&right.raw))
        });
        let category = classify_invocations(&member_invocations);
        let disposition = disposition_index.get(&member.package).map(|index| {
            let entry = &config.dispositions[*index];
            Disposition {
                class: entry.class.clone(),
                owner: entry.owner.clone(),
                reason: entry.reason.clone(),
                follow_up: entry.follow_up.clone(),
                crates: Vec::new(),
            }
        });
        if category == "deferred" {
            if disposition.is_none() {
                errors.push(format!(
                    "unaccounted workspace member `{}`: {category} with {} source test attribute(s) and no reviewed disposition",
                    member.package, member.test_functions
                ));
            }
        } else if disposition.is_some() {
            let jobs: Vec<&str> = member_invocations
                .iter()
                .map(|invocation| invocation.job.as_str())
                .collect();
            errors.push(format!(
                "stale reviewed disposition for `{}`: now selected by CI job(s) {}",
                member.package,
                jobs.join(", ")
            ));
        }
        *counts.entry(category.clone()).or_insert(0) += 1;
        members.push(MemberSelection {
            member: member.clone(),
            category,
            invocations: member_invocations,
            disposition,
        });
    }
    for invocation in &invocations {
        if !member_names.contains(&invocation.package) {
            errors.push(format!(
                "CI job `{}` selects `{}`, which is not a declared workspace member (stale selector)",
                invocation.job, invocation.package
            ));
        }
    }
    members.sort_by(|left, right| left.member.package.cmp(&right.member.package));

    let members_with_test_markers = inventory
        .members
        .iter()
        .filter(|member| member.test_functions > 0)
        .count();
    let mut observed: BTreeMap<String, usize> = BTreeMap::new();
    observed.insert("members".to_string(), inventory.members.len());
    observed.insert("members_with_test_markers".to_string(), members_with_test_markers);
    observed.insert("exclusions".to_string(), inventory.exclusions.len());
    for key in CATEGORY_KEYS {
        observed.insert(key.to_string(), *counts.get(key).unwrap_or(&0));
    }
    for (key, expected) in &config.expected {
        let actual = observed.get(key).copied().unwrap_or(0);
        if actual != *expected {
            errors.push(format!(
                "stale expected count `{key}`: workspace-test-matrix.toml says {expected}, actual is {actual}"
            ));
        }
    }
    for key in ["full_library", "full_binary", "filtered", "platform_specific", "integration_only", "deferred"] {
        if !config.expected.contains_key(key) {
            errors.push(format!(
                "workspace-test-matrix.toml [expected] is missing `{key}` (stale-count guard)"
            ));
        }
    }

    for fixture in &config.fixtures {
        let Some(member) = inventory.members.iter().find(|member| member.package == fixture.package) else {
            errors.push(format!(
                "fixture `{}` names unknown workspace member `{}`",
                fixture.id, fixture.package
            ));
            continue;
        };
        if fixture.features.iter().any(|feature| feature.as_str() == "desktop-local") {
            errors.push(format!(
                "fixture `{}` enables desktop-local; keep plain Linux unit fixtures free of desktop dependencies",
                fixture.id
            ));
        }
        for required in &fixture.required_tests {
            if !member.test_names.contains(required) {
                errors.push(format!(
                    "fixture `{}` requires test `{}` in `{}`, but the owning crate has no such test function",
                    fixture.id, required, fixture.package
                ));
            }
        }
        let wanted_features: BTreeSet<String> = fixture.features.iter().cloned().collect();
        let matched = invocations.iter().any(|invocation| {
            if invocation.package != fixture.package
                || invocation.target != fixture.target
                || invocation.target_name != fixture.target_name
                || invocation.selector.as_deref() != Some(fixture.selector.as_str())
                || invocation.no_default_features != fixture.no_default_features
            {
                return false;
            }
            let actual_features: BTreeSet<String> = invocation.features.iter().cloned().collect();
            if actual_features != wanted_features {
                return false;
            }
            match &fixture.job {
                Some(job) => invocation.job == *job,
                None => true,
            }
        });
        if !matched {
            errors.push(format!(
                "fixture `{}` has no matching CI selector in `{}` (package={}, target={}, features={:?}, selector={})",
                fixture.id, config.workflow, fixture.package, fixture.target, fixture.features, fixture.selector
            ));
        }
    }

    let mut linked_doc = String::new();
    let summary_path = root.join("botbook/src/SUMMARY.md");
    match fs::read_to_string(&summary_path) {
        Ok(summary) => {
            if summary.contains("12-ecosystem-reference/unit-coverage.md") {
                if root.join(COVERAGE_PAGE).is_file() {
                    linked_doc = COVERAGE_PAGE.to_string();
                } else {
                    errors.push(format!(
                        "BotBook SUMMARY.md links {COVERAGE_PAGE}, but the page does not exist"
                    ));
                }
            } else {
                errors.push(
                    "BotBook SUMMARY.md does not link 12-ecosystem-reference/unit-coverage.md"
                        .to_string(),
                );
            }
        }
        Err(error) => errors.push(format!("cannot read {}: {error}", summary_path.display())),
    }

    Ok(MatrixReport {
        root: root.to_path_buf(),
        config,
        inventory,
        invocations,
        members,
        counts,
        coverage_floors,
        linked_doc,
        errors,
    })
}

fn no_test_reason(crate_name: &str) -> &'static str {
    match crate_name {
        "botchannelbindings" => "Diesel models plus three routes; the only pure function is the `ChannelBinding::empty()` constructor.",
        "botchannels-core" => "Provider metadata and token-expiry helpers that read the system clock; no injected clock, so the expiry branches need a small refactor first.",
        "botcoresession" => "Session store over Diesel and Valkey; the one pure helper (`is_placeholder_title`) is a four-line predicate.",
        "boteditor" => "File CRUD plus a local `html_escape` that duplicates `botuifragments::htmx_escape` (covered there).",
        "bothandoff" => "Thin CRUD: handlers/db/routes/storage over the `handoff_*` tables.",
        "bothr" => "Thin CRUD: handlers/db/routes/storage over the `hr_*` tables.",
        "botitsm" => "Thin CRUD: handlers/db/routes/storage over the `itsm_*` tables.",
        "botlegal" => "Contract DTOs and expiry helpers that read the clock; no pure parser.",
        "botmultimodal" => "Configuration readers over the `ConfigProvider` trait; every path is I/O.",
        "botnvidia" => "Shells out to `nvidia-smi`; no pure logic.",
        "botpublic" => "Twelve lines of route registration.",
        "botsales" => "Thin CRUD: leads and quotes over the `sales_*` tables.",
        "bottasks" => "**Gap:** the scheduler queries `system_automations`; `should_run_now` reads the clock directly, so it needs an injected `now` before it can be unit-tested.",
        _ => "**Unclassified** — needs a tier decision.",
    }
}

fn describe_topics(topics: &[String], tests: usize) -> String {
    if tests == 0 {
        return "—".to_string();
    }
    if topics.is_empty() {
        return "inline `#[cfg(test)]` modules".to_string();
    }
    let shown: Vec<String> = topics
        .iter()
        .take(4)
        .map(|topic| format!("`{topic}`"))
        .collect();
    let mut text = shown.join(", ");
    if topics.len() > 4 {
        text.push_str(&format!(", +{} more", topics.len() - 4));
    }
    text
}

fn describe_targets(member: &WorkspaceMember) -> String {
    let mut parts: Vec<String> = Vec::new();
    if member.lib {
        parts.push("lib".to_string());
    }
    if !member.bins.is_empty() {
        parts.push(format!("bin: {}", member.bins.join(", ")));
    }
    if !member.integration_tests.is_empty() {
        parts.push(format!("integration: {}", member.integration_tests.join(", ")));
    }
    if member.feature_test_files > 0 {
        parts.push(format!("feature-gated test files: {}", member.feature_test_files));
    }
    if parts.is_empty() {
        "—".to_string()
    } else {
        parts.join("; ")
    }
}

fn markdown_escape(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

fn render_fixture_features(fixture: &Fixture) -> String {
    let mut parts: Vec<String> = Vec::new();
    if fixture.no_default_features {
        parts.push("no-default".to_string());
    }
    parts.extend(fixture.features.iter().cloned());
    if parts.is_empty() {
        "default".to_string()
    } else {
        parts.join(", ")
    }
}

pub fn render_matrix_markdown(report: &MatrixReport) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push("## CI test selection and dispositions".to_string());
    lines.push(String::new());
    lines.push("Generated from `workspace-test-matrix.toml` and the workflow selectors in the tree. Source presence here is not execution evidence: per-fixture run reports (`verify-run` JSON artifacts) carry package, target, feature set, selector, executed, skipped and failed counts for a tested revision.".to_string());
    lines.push(String::new());
    lines.push("| Category | Members |".to_string());
    lines.push("|----------|--------:|".to_string());
    let labels = [
        ("full_library", "Full library (`--lib`, unfiltered)"),
        ("full_binary", "Full binary (`--bin`, unfiltered)"),
        ("platform_specific", "Platform-specific"),
        ("integration_only", "Integration-only"),
        ("filtered", "Filtered / feature-specific"),
        ("deferred", "Deferred (reviewed disposition)"),
    ];
    for (key, label) in labels {
        lines.push(format!(
            "| {label} | {} |",
            report.counts.get(key).copied().unwrap_or(0)
        ));
    }
    lines.push(String::new());
    lines.push("### Selected members".to_string());
    lines.push(String::new());
    lines.push("| Package | Category | Job(s) | Selector(s) |".to_string());
    lines.push("|---------|----------|--------|-------------|".to_string());
    for selection in &report.members {
        if selection.category == "deferred" {
            continue;
        }
        let mut jobs: BTreeSet<&str> = BTreeSet::new();
        let mut selectors: BTreeSet<&str> = BTreeSet::new();
        for invocation in &selection.invocations {
            jobs.insert(&invocation.job);
            selectors.insert(&invocation.raw);
        }
        lines.push(format!(
            "| `{}` | {} | {} | {} |",
            selection.member.package,
            selection.category,
            markdown_escape(&jobs.into_iter().collect::<Vec<_>>().join(", ")),
            markdown_escape(&selectors.into_iter().collect::<Vec<_>>().join(" <br> "))
        ));
    }
    lines.push(String::new());
    lines.push("### Deferred members (reviewed exceptions)".to_string());
    lines.push(String::new());
    lines.push("| Package | Test attributes | Owner | Reason | Follow-up |".to_string());
    lines.push("|---------|----------------:|-------|--------|-----------|".to_string());
    for selection in &report.members {
        if selection.category != "deferred" {
            continue;
        }
        let (owner, reason, follow_up) = match &selection.disposition {
            Some(disposition) => (
                disposition.owner.as_str(),
                disposition.reason.as_str(),
                disposition.follow_up.as_str(),
            ),
            None => ("MISSING", "MISSING DISPOSITION", "MISSING"),
        };
        lines.push(format!(
            "| `{}` | {} | {} | {} | {} |",
            selection.member.package,
            selection.member.test_functions,
            markdown_escape(owner),
            markdown_escape(reason),
            markdown_escape(follow_up)
        ));
    }
    if report.config.fixtures.is_empty() {
        lines.push(String::new());
        lines.push("### Offline fixtures".to_string());
        lines.push(String::new());
        lines.push("No named offline fixtures configured.".to_string());
    } else {
        lines.push(String::new());
        lines.push("### Offline fixtures".to_string());
        lines.push(String::new());
        lines.push("| Fixture | Package | Target | Features | Selector | Required tests | Job |".to_string());
        lines.push("|---------|---------|--------|----------|----------|----------------|-----|".to_string());
        for fixture in &report.config.fixtures {
            lines.push(format!(
                "| `{}` | `{}` | {} | {} | `{}` | {} | {} |",
                fixture.id,
                fixture.package,
                fixture.target,
                render_fixture_features(fixture),
                markdown_escape(&fixture.selector),
                fixture
                    .required_tests
                    .iter()
                    .map(|name| format!("`{name}`"))
                    .collect::<Vec<_>>()
                    .join(", "),
                fixture.job.as_deref().unwrap_or("—")
            ));
        }
    }
    if !report.inventory.exclusions.is_empty() {
        lines.push(String::new());
        lines.push("### Excluded standalone and vendored manifests".to_string());
        lines.push(String::new());
        lines.push("| Path | Package | Reason |".to_string());
        lines.push("|------|---------|--------|".to_string());
        for exclusion in &report.inventory.exclusions {
            lines.push(format!(
                "| `{}` | {} | {} |",
                exclusion.path,
                exclusion
                    .package
                    .as_deref()
                    .map(|name| format!("`{name}`"))
                    .unwrap_or_else(|| "—".to_string()),
                markdown_escape(&exclusion.reason)
            ));
        }
    }
    lines.push(String::new());
    lines.push("### Coverage floors (separate from test selection)".to_string());
    lines.push(String::new());
    lines.push(format!(
        "Configured floors in `coverage-exclusions.toml`: **{}** ({}). Coverage measurement runs in the separate `unit-coverage` matrix and is not inferred from source test presence or from the selection table above.",
        report.coverage_floors.len(),
        if report.coverage_floors.is_empty() {
            "none".to_string()
        } else {
            report
                .coverage_floors
                .iter()
                .map(|name| format!("`{name}`"))
                .collect::<Vec<_>>()
                .join(", ")
        }
    ));
    lines.join("\n")
}

pub fn render_unit_coverage_page(report: &MatrixReport) -> String {
    let mut rows: Vec<&WorkspaceMember> = report.inventory.members.iter().collect();
    rows.sort_by(|left, right| {
        right
            .test_functions
            .cmp(&left.test_functions)
            .then_with(|| left.package.cmp(&right.package))
    });
    let total_tests = report.inventory.total_tests;
    let total_files = report.inventory.total_files;
    let zero: Vec<&&WorkspaceMember> = rows.iter().filter(|row| row.test_functions == 0).collect();
    let under_five: Vec<&&WorkspaceMember> = rows
        .iter()
        .filter(|row| row.test_functions > 0 && row.test_functions < 5)
        .collect();
    let with_markers = rows.iter().filter(|row| row.test_functions > 0).count();

    let mut lines: Vec<String> = Vec::new();
    lines.push("# Unit test coverage by crate".to_string());
    lines.push(String::new());
    lines.push("Deterministic inventory of the Rust workspace derived from the root `Cargo.toml` `[workspace].members` table: one row per declared member, each member path assigned once (including renamed packages and nested members), and the `#[test]` / `#[tokio::test]` attributes found under that member's own source tree. It is generated from the tree — never edited by hand:".to_string());
    lines.push(String::new());
    lines.push("```bash".to_string());
    lines.push("cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin quality-tools -- unit_coverage_report".to_string());
    lines.push("cargo run --locked --quiet --manifest-path scripts/botcheck/Cargo.toml --no-default-features --features tools --bin quality-tools -- unit_coverage_report --check".to_string());
    lines.push("```".to_string());
    lines.push(String::new());
    lines.push("The attribute count is a static function count, not a line-coverage percentage, and not proof that a test is compiled, registered, selected or executed. The generator can prove the declared member count, the files scanned, the static attribute count and the reviewed selection dispositions below; per-crate line/branch floors are measured separately by the `unit-coverage` matrix (#2074), and current-run fixture counts live in separate CI `verify-run` JSON artifacts.".to_string());
    lines.push(String::new());
    lines.push("## Summary".to_string());
    lines.push(String::new());
    lines.push(format!("- Workspace members (Cargo.toml): **{}**", report.inventory.members.len()));
    lines.push(format!("- `.rs` files scanned: **{total_files}**"));
    lines.push(format!("- Test attributes (`#[test]` / `#[tokio::test]`): **{total_tests}**"));
    lines.push(format!("- Members with source test attributes: **{with_markers}**"));
    lines.push(format!("- Members with no source test attributes: **{}**", zero.len()));
    lines.push(format!("- Members with 1–4 test attributes: **{}**", under_five.len()));
    lines.push(format!(
        "- CI full-library selections: **{}**",
        report.counts.get("full_library").copied().unwrap_or(0)
    ));
    lines.push(format!(
        "- CI full-binary selections: **{}**",
        report.counts.get("full_binary").copied().unwrap_or(0)
    ));
    lines.push(format!(
        "- CI platform-specific / integration-only / filtered selections: **{} / {} / {}**",
        report.counts.get("platform_specific").copied().unwrap_or(0),
        report.counts.get("integration_only").copied().unwrap_or(0),
        report.counts.get("filtered").copied().unwrap_or(0)
    ));
    lines.push(format!(
        "- Deferred members with explicit disposition: **{}**",
        report.counts.get("deferred").copied().unwrap_or(0)
    ));
    lines.push(format!(
        "- Excluded standalone/vendored manifests (outside the denominator): **{}**",
        report.inventory.exclusions.len()
    ));
    lines.push(format!(
        "- Configured coverage floors (separate measured gate): **{}**",
        report.coverage_floors.len()
    ));
    lines.push(String::new());
    lines.push("Run one crate at a time (`cargo test -p <crate> --lib`); the workspace graph does not fit the 4.5 GiB dev container in one go (AGENTS.md).".to_string());
    lines.push(String::new());
    lines.push("## Workspace member inventory".to_string());
    lines.push(String::new());
    lines.push("| Package | Member path | Targets | Test attributes | Test modules |".to_string());
    lines.push("|---------|-------------|---------|----------------:|--------------|".to_string());
    for member in &rows {
        lines.push(format!(
            "| `{}` | `{}` | {} | {} | {} |",
            member.package,
            member.path,
            markdown_escape(&describe_targets(member)),
            member.test_functions,
            markdown_escape(&describe_topics(&member.topics, member.test_functions))
        ));
    }
    lines.push(String::new());
    lines.push("## Members without source test attributes".to_string());
    lines.push(String::new());
    lines.push("Every member below has zero static test attributes. The reason states whether it is thin glue (Tier C: covered by the integration suite and listed in `coverage-exclusions.toml`) or a **gap** — a crate that does hold pure logic and still needs a test.".to_string());
    lines.push(String::new());
    lines.push("| Package | Reason |".to_string());
    lines.push("|---------|--------|".to_string());
    for member in &zero {
        lines.push(format!(
            "| `{}` | {} |",
            member.package,
            no_test_reason(&member.package)
        ));
    }
    lines.push(String::new());
    lines.push("## Members with fewer than five test attributes".to_string());
    lines.push(String::new());
    lines.push("| Package | Tests | Test modules |".to_string());
    lines.push("|---------|------:|--------------|".to_string());
    for member in &under_five {
        lines.push(format!(
            "| `{}` | {} | {} |",
            member.package,
            member.test_functions,
            markdown_escape(&describe_topics(&member.topics, member.test_functions))
        ));
    }
    lines.push(String::new());
    lines.push(render_matrix_markdown(report));
    lines.push(String::new());
    lines.join("\n")
}

pub fn render_inventory_only_page(inventory: &Inventory) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push("# Unit test coverage by crate".to_string());
    lines.push(String::new());
    lines.push("Deterministic inventory derived from the root `Cargo.toml` `[workspace].members` table. CI selection metadata is unavailable in this fixture (no `workspace-test-matrix.toml`).".to_string());
    lines.push(String::new());
    lines.push(format!("- Workspace members (Cargo.toml): **{}**", inventory.members.len()));
    lines.push(format!("- `.rs` files scanned: **{}**", inventory.total_files));
    lines.push(format!("- Test attributes (`#[test]` / `#[tokio::test]`): **{}**", inventory.total_tests));
    lines.push(String::new());
    lines.push("| Package | Member path | Targets | Test attributes | Test modules |".to_string());
    lines.push("|---------|-------------|---------|----------------:|--------------|".to_string());
    for member in &inventory.members {
        lines.push(format!(
            "| `{}` | `{}` | {} | {} | {} |",
            member.package,
            member.path,
            markdown_escape(&describe_targets(member)),
            member.test_functions,
            markdown_escape(&describe_topics(&member.topics, member.test_functions))
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

pub fn report_to_json(report: &MatrixReport) -> String {
    let members: Vec<Value> = report
        .members
        .iter()
        .map(|selection| {
            let member = &selection.member;
            let jobs: BTreeSet<&str> = selection
                .invocations
                .iter()
                .map(|invocation| invocation.job.as_str())
                .collect();
            let invocations: Vec<Value> = selection
                .invocations
                .iter()
                .map(|invocation| {
                    json!({
                        "job": invocation.job,
                        "target": invocation.target,
                        "target_name": invocation.target_name,
                        "features": invocation.features,
                        "no_default_features": invocation.no_default_features,
                        "all_features": invocation.all_features,
                        "selector": invocation.selector,
                        "platform_specific": invocation.platform_specific,
                        "raw": invocation.raw,
                    })
                })
                .collect();
            let disposition = selection.disposition.as_ref().map(|entry| {
                json!({
                    "class": entry.class,
                    "owner": entry.owner,
                    "reason": entry.reason,
                    "follow_up": entry.follow_up,
                })
            });
            json!({
                "package": member.package,
                "path": member.path,
                "lib": member.lib,
                "bins": member.bins,
                "integration_tests": member.integration_tests,
                "test_functions": member.test_functions,
                "rs_files": member.rs_files,
                "feature_test_files": member.feature_test_files,
                "topics": member.topics,
                "category": selection.category,
                "jobs": jobs,
                "invocations": invocations,
                "disposition": disposition,
            })
        })
        .collect();
    let exclusions: Vec<Value> = report
        .inventory
        .exclusions
        .iter()
        .map(|exclusion| {
            json!({
                "path": exclusion.path,
                "package": exclusion.package,
                "reason": exclusion.reason,
            })
        })
        .collect();
    let fixtures: Vec<Value> = report
        .config
        .fixtures
        .iter()
        .map(|fixture| {
            json!({
                "id": fixture.id,
                "crate": fixture.package,
                "target": fixture.target,
                "target_name": fixture.target_name,
                "features": fixture.features,
                "no_default_features": fixture.no_default_features,
                "selector": fixture.selector,
                "job": fixture.job,
                "required_tests": fixture.required_tests,
            })
        })
        .collect();
    let payload = json!({
        "issue": 4162,
        "workflow": report.config.workflow,
        "linked_doc": report.linked_doc,
        "workspace_members": report.inventory.members.len(),
        "total_rs_files": report.inventory.total_files,
        "total_test_functions": report.inventory.total_tests,
        "members_with_test_markers": report.inventory.members.iter().filter(|member| member.test_functions > 0).count(),
        "counts": report.counts,
        "coverage_floors": report.coverage_floors,
        "exclusions": exclusions,
        "fixtures": fixtures,
        "members": members,
        "errors": report.errors,
    });
    format!(
        "{}\n",
        serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
    )
}

pub fn parse_cargo_test_log(text: &str) -> Result<ParsedTestLog, String> {
    let test_line = Regex::new(r"^test\s+(\S+)\s+\.\.\.\s+(ok|FAILED|ignored)\s*$")
        .map_err(|error| error.to_string())?;
    let result_line = Regex::new(
        r"test result:\s+(ok|FAILED)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored;\s+(\d+)\s+measured;\s+(\d+)\s+filtered out",
    )
    .map_err(|error| error.to_string())?;
    let mut parsed = ParsedTestLog::default();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(captures) = test_line.captures(trimmed) {
            let name = captures.get(1).map(|value| value.as_str()).unwrap_or("").to_string();
            let status = captures.get(2).map(|value| value.as_str()).unwrap_or("").to_string();
            parsed.tests.insert(name, status);
            continue;
        }
        if let Some(captures) = result_line.captures(trimmed) {
            parsed.saw_result = true;
            let status = captures.get(1).map(|value| value.as_str()).unwrap_or("");
            let number = |index: usize| -> usize {
                captures
                    .get(index)
                    .and_then(|value| value.as_str().parse::<usize>().ok())
                    .unwrap_or(0)
            };
            parsed.passed += number(2);
            parsed.failed += number(3);
            parsed.ignored += number(4);
            parsed.filtered_out += number(6);
            if status == "FAILED" && number(3) == 0 {
                parsed.failed += 1;
            }
        }
    }
    if !parsed.saw_result {
        return Err("cargo test log has no `test result:` summary line".to_string());
    }
    Ok(parsed)
}

#[derive(Clone, Debug)]
pub struct RunVerification {
    pub executed: usize,
    pub skipped: usize,
    pub failed: usize,
    pub status: String,
    pub passed: bool,
    pub errors: Vec<String>,
}

pub fn verify_run(
    fixture: &Fixture,
    log_text: &str,
) -> Result<RunVerification, String> {
    let parsed = parse_cargo_test_log(log_text)?;
    let mut errors: Vec<String> = Vec::new();
    if parsed.failed > 0 {
        errors.push(format!("fixture `{}` reported {} failed test(s)", fixture.id, parsed.failed));
    }
    if parsed.passed == 0 {
        errors.push(format!(
            "fixture `{}` matched zero executed tests (zero matched cannot produce an executed status)",
            fixture.id
        ));
    }
    for required in &fixture.required_tests {
        let matched = parsed.tests.iter().find(|(name, _)| {
            *name == required || name.ends_with(&format!("::{required}"))
        });
        match matched {
            Some((_, status)) if status == "ok" => {}
            Some((name, status)) => errors.push(format!(
                "fixture `{}` required test `{}` ({name}) has status `{status}`, not `ok`",
                fixture.id, required
            )),
            None => errors.push(format!(
                "fixture `{}` required test `{}` was not executed",
                fixture.id, required
            )),
        }
    }
    let passed = errors.is_empty();
    let status = if passed {
        "executed"
    } else if parsed.failed > 0 {
        "failed"
    } else if parsed.passed == 0 {
        "not-executed"
    } else {
        "failed"
    };
    Ok(RunVerification {
        executed: parsed.passed,
        skipped: parsed.ignored,
        failed: parsed.failed,
        status: status.to_string(),
        passed,
        errors,
    })
}

pub fn run_report_json(
    fixture: &Fixture,
    verification: &RunVerification,
    revision: &str,
) -> String {
    let tests: Vec<Value> = fixture
        .required_tests
        .iter()
        .map(|name| json!({"name": name, "required": true}))
        .collect();
    let payload = json!({
        "issue": 4162,
        "revision": revision,
        "fixture": fixture.id,
        "package": fixture.package,
        "target": fixture.target,
        "target_name": fixture.target_name,
        "features": fixture.features,
        "no_default_features": fixture.no_default_features,
        "selector": fixture.selector,
        "status": verification.status,
        "executed": verification.executed,
        "skipped": verification.skipped,
        "failed": verification.failed,
        "required_tests": tests,
        "errors": verification.errors,
    });
    format!(
        "{}\n",
        serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
    )
}

fn run_report_feature_set(fixture: &Fixture) -> String {
    let mut parts: Vec<String> = Vec::new();
    if fixture.no_default_features {
        parts.push("--no-default-features".to_string());
    }
    if !fixture.features.is_empty() {
        parts.push(format!("--features {}", fixture.features.join(",")));
    }
    if parts.is_empty() {
        "default features".to_string()
    } else {
        parts.join(" ")
    }
}

pub fn run_report_markdown(
    fixture: &Fixture,
    verification: &RunVerification,
    revision: &str,
) -> String {
    let mut out = String::new();
    out.push_str("## Offline Rust fixture result (#4162)\n\n");
    out.push_str(&format!("- Tested revision: `{revision}`\n"));
    out.push_str(&format!("- Fixture: `{}`\n", fixture.id));
    out.push_str(&format!("- Package: `{}`\n", fixture.package));
    out.push_str(&format!("- Target: `{}`\n", fixture.target));
    if let Some(target_name) = &fixture.target_name {
        out.push_str(&format!("- Target name: `{target_name}`\n"));
    }
    out.push_str(&format!(
        "- Feature set: `{}`\n",
        run_report_feature_set(fixture)
    ));
    out.push_str(&format!("- Selector: `{}`\n", fixture.selector));
    out.push_str(&format!("- Status: `{}`\n", verification.status));
    out.push_str(&format!("- Executed: {}\n", verification.executed));
    out.push_str(&format!("- Skipped: {}\n", verification.skipped));
    out.push_str(&format!("- Failed: {}\n", verification.failed));
    if !verification.errors.is_empty() {
        out.push_str("- Errors:\n");
        for error in &verification.errors {
            out.push_str(&format!("  - {error}\n"));
        }
    }
    out
}

pub fn coverage_page_path(root: &Path) -> PathBuf {
    root.join(COVERAGE_PAGE)
}

#[allow(dead_code)]
fn _component_check(path: &Path) -> bool {
    path.components().any(|component| matches!(component, Component::Normal(_)))
}

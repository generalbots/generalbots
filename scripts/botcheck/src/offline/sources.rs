use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const MANIFEST_HEADER: &str = "path\tclassification\towner\texecution\tparent\tdisposition";
const REPLACEMENTS_FILE: &str = "scripts/botcheck/offline-replacements.tsv";
const REPLACEMENTS_HEADER: &str =
    "former_path\treplacement_file\treplacement_test\towner\tdisposition";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryData {
    pub path: String,
    pub classification: String,
    pub owner: String,
    pub execution: String,
    pub parent: Option<String>,
    pub disposition: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplacementData {
    pub former_path: String,
    pub replacement_file: String,
    pub replacement_test: String,
    pub owner: String,
    pub disposition: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Execution {
    pub npm: bool,
    pub ci: bool,
    pub botcheck: Option<String>,
    pub none: bool,
}

impl Execution {
    pub fn any(&self) -> bool {
        self.npm || self.ci || self.botcheck.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogCase {
    pub id: String,
    pub path: String,
}

pub fn normalize_path(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    let absolute = replaced.starts_with('/');
    let mut parts = Vec::<&str>::new();
    for part in replaced.split('/') {
        match part {
            "" | "." => {}
            ".." => match parts.last().copied() {
                Some(last) if last != ".." => {
                    parts.pop();
                }
                _ if absolute => {}
                _ => parts.push(".."),
            },
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    if absolute {
        format!("/{joined}")
    } else {
        joined
    }
}

fn node_paths(text: &str) -> Result<Vec<String>, String> {
    let pattern = Regex::new(r#"\bnode\s+([^\s&|;]+)"#).map_err(|e| e.to_string())?;
    let mut paths = Vec::new();
    for capture in pattern.captures_iter(text) {
        let raw = capture
            .get(1)
            .map(|value| value.as_str().trim_matches(|c| c == '"' || c == '\''))
            .unwrap_or("");
        if raw.is_empty() || raw.contains('$') || raw.starts_with('-') {
            continue;
        }
        paths.push(raw.to_owned());
    }
    Ok(paths)
}

pub fn package_entries(root: &Path) -> Result<Vec<String>, String> {
    let manifest = root.join("botui/package.json");
    if !manifest.is_file() {
        return Ok(Vec::new());
    }
    let bytes = fs::read(&manifest).map_err(|error| format!("{}: {error}", manifest.display()))?;
    let value: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|error| format!("{}: {error}", manifest.display()))?;
    let scripts = value
        .get("scripts")
        .and_then(|value| value.as_object())
        .ok_or_else(|| "botui/package.json has no scripts object".to_owned())?;
    let mut entries = Vec::new();
    for command in scripts.values() {
        let command = match command.as_str() {
            Some(command) => command,
            None => continue,
        };
        for raw in node_paths(command)? {
            let raw = raw.trim_start_matches("./");
            let path = if raw.starts_with("botui/") {
                normalize_path(raw)
            } else {
                normalize_path(&format!("botui/{raw}"))
            };
            entries.push(path);
        }
    }
    entries.sort();
    entries.dedup();
    Ok(entries)
}

pub fn ci_entries(root: &Path) -> Result<Vec<String>, String> {
    let workflow = root.join(".github/workflows/ci.yml");
    if !workflow.is_file() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&workflow)
        .map_err(|error| format!("{}: {error}", workflow.display()))?;
    let mut entries = Vec::new();
    for raw in node_paths(&text)? {
        let path = normalize_path(&raw);
        if path.starts_with("botui/") {
            entries.push(path);
        }
    }
    entries.sort();
    entries.dedup();
    Ok(entries)
}

pub fn pending_entries(root: &Path) -> Result<Vec<String>, String> {
    let pending = root.join("scripts/botcheck/pending.txt");
    if !pending.is_file() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&pending)
        .map_err(|error| format!("{}: {error}", pending.display()))?;
    let mut entries: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(normalize_path)
        .collect();
    entries.sort();
    entries.dedup();
    Ok(entries)
}

pub fn catalog_cases(root: &Path) -> Result<Vec<CatalogCase>, String> {
    let catalog = root.join("scripts/botcheck/src/catalog.rs");
    if !catalog.is_file() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&catalog)
        .map_err(|error| format!("{}: {error}", catalog.display()))?;
    let direct = Regex::new(r#"(?s)id:\s*"([^"]+)"\s*,\s*path:\s*"([^"]+)""#)
        .map_err(|e| e.to_string())?;
    let suite = Regex::new(r#"(?s)suite!\s*\(\s*"([^"]+)"\s*,\s*"([^"]+)""#)
        .map_err(|e| e.to_string())?;
    let mut cases = Vec::<CatalogCase>::new();
    for capture in direct.captures_iter(&text) {
        cases.push(CatalogCase {
            id: capture[1].to_owned(),
            path: normalize_path(&capture[2]),
        });
    }
    for capture in suite.captures_iter(&text) {
        cases.push(CatalogCase {
            id: capture[1].to_owned(),
            path: normalize_path(&format!("botui/ui/suite/tests/{}", &capture[2])),
        });
    }
    let mut seen_ids = BTreeSet::new();
    cases.sort_by(|left, right| left.path.cmp(&right.path).then(left.id.cmp(&right.id)));
    let mut unique = Vec::<CatalogCase>::new();
    for case in cases {
        if !seen_ids.insert(case.id.clone()) {
            return Err(format!("duplicate botcheck catalog case id: {}", case.id));
        }
        if matches!(unique.last(), Some(previous) if previous.path == case.path) {
            return Err(format!("duplicate botcheck catalog case path: {}", case.path));
        }
        unique.push(case);
    }
    Ok(unique)
}

fn manifest_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let directory = root.join("scripts/botcheck/offline-inventory");
    if directory.is_dir() {
        let mut files = Vec::new();
        let listing = fs::read_dir(&directory)
            .map_err(|error| format!("{}: {error}", directory.display()))?;
        for item in listing {
            let item = item.map_err(|error| format!("{}: {error}", directory.display()))?;
            let path = item.path();
            if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("tsv") {
                files.push(path);
            }
        }
        files.sort();
        if files.is_empty() {
            return Err("offline inventory directory has no .tsv files".into());
        }
        return Ok(files);
    }
    let single = root.join("scripts/botcheck/offline-inventory.tsv");
    if single.is_file() {
        return Ok(vec![single]);
    }
    Err("missing scripts/botcheck/offline-inventory/*.tsv manifest".into())
}

pub fn load_manifest(root: &Path) -> Result<Vec<EntryData>, String> {
    let mut entries = Vec::new();
    for file in manifest_files(root)? {
        let text = fs::read_to_string(&file)
            .map_err(|error| format!("{}: {error}", file.display()))?;
        for (index, line) in text.lines().enumerate() {
            let line = line.trim_end_matches('\r');
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed == MANIFEST_HEADER {
                continue;
            }
            let columns: Vec<&str> = line.split('\t').collect();
            if columns.len() != 6 {
                return Err(format!(
                    "{}:{} expected 6 tab-separated columns, found {}",
                    file.display(),
                    index + 1,
                    columns.len()
                ));
            }
            if columns[0].trim().is_empty() {
                return Err(format!(
                    "{}:{} empty manifest path",
                    file.display(),
                    index + 1
                ));
            }
            let parent = match columns[4].trim() {
                "" | "-" => None,
                value => Some(value.to_owned()),
            };
            entries.push(EntryData {
                path: columns[0].trim().to_owned(),
                classification: columns[1].trim().to_owned(),
                owner: columns[2].trim().to_owned(),
                execution: columns[3].trim().to_owned(),
                parent,
                disposition: columns[5].trim().to_owned(),
            });
        }
    }
    Ok(entries)
}

pub fn replacement_entries(root: &Path) -> Result<Vec<ReplacementData>, String> {
    let manifest = root.join(REPLACEMENTS_FILE);
    if !manifest.is_file() {
        return Ok(Vec::new());
    }
    let text = fs::read_to_string(&manifest)
        .map_err(|error| format!("{}: {error}", manifest.display()))?;
    let mut entries = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed == REPLACEMENTS_HEADER {
            continue;
        }
        let columns: Vec<&str> = line.split('\t').collect();
        if columns.len() != 5 {
            return Err(format!(
                "{}:{} expected 5 tab-separated columns, found {}",
                manifest.display(),
                index + 1,
                columns.len()
            ));
        }
        if columns[0].trim().is_empty() {
            return Err(format!(
                "{}:{} empty retired path",
                manifest.display(),
                index + 1
            ));
        }
        entries.push(ReplacementData {
            former_path: normalize_path(columns[0].trim()),
            replacement_file: normalize_path(columns[1].trim()),
            replacement_test: columns[2].trim().to_owned(),
            owner: columns[3].trim().to_owned(),
            disposition: columns[4].trim().to_owned(),
        });
    }
    Ok(entries)
}

pub fn validate_replacement_entries(
    root: &Path,
    entries: &BTreeMap<String, EntryData>,
    replacements: &[ReplacementData],
) -> Vec<String> {
    let mut errors = Vec::new();
    let mut seen = BTreeSet::new();
    let workflow = root.join(".github/workflows/ci.yml");
    let ci = fs::read_to_string(&workflow).unwrap_or_default();
    for item in replacements {
        let former = normalize_path(&item.former_path);
        if !seen.insert(former.clone()) {
            errors.push(format!("duplicate retired replacement path: {former}"));
        }
        let owner = item.owner.trim();
        if owner.is_empty() || owner == "-" || owner.eq_ignore_ascii_case("unknown") {
            errors.push(format!("missing replacement owner for {former}"));
        }
        let disposition = item.disposition.trim();
        if disposition.is_empty() || disposition == "-" {
            errors.push(format!("missing replacement disposition for {former}"));
        }
        if let Some(entry) = entries.get(&former) {
            if entry.classification != "retired-with-replacement" {
                errors.push(format!(
                    "replacement entry {former} is classified {:?}, not retired-with-replacement",
                    entry.classification
                ));
            }
        }
        let replacement = normalize_path(&item.replacement_file);
        let eligible = replacement.starts_with("scripts/botcheck/src/bin/ui-tests-batch-")
            || replacement.starts_with("scripts/botcheck/src/bin/ui_tests_batch_");
        if !eligible {
            errors.push(format!(
                "replacement for {former} must live in a ui-tests-batch Rust target: {replacement}"
            ));
        }
        let test = item.replacement_test.trim();
        if test.is_empty() || test == "-" {
            errors.push(format!("missing replacement test for {former}"));
        }
        match fs::read_to_string(root.join(&replacement)) {
            Ok(text) => {
                if !test.is_empty() && !text.contains(&format!("fn {test}(")) {
                    errors.push(format!(
                        "missing replacement test {test} in {replacement} for {former}"
                    ));
                }
            }
            Err(_) => errors.push(format!(
                "missing retired replacement file {replacement} for {former}"
            )),
        }
    }
    if !replacements.is_empty()
        && (!ci.contains("ui-tests-batch-*.rs") || !ci.contains("cargo test"))
    {
        errors.push("CI workflow does not run ui-tests-batch-* Rust replacements".into());
    }
    for (path, entry) in entries {
        if entry.classification == "retired-with-replacement" && !seen.contains(path) {
            errors.push(format!(
                "retired-with-replacement offline entry has no reviewed replacement: {path}"
            ));
        }
    }
    errors
}

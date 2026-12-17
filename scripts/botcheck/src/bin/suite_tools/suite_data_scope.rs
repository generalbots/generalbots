//! Suite source inventory and QA ownership guard (#3664, #4163).
//!
//! Port of `scripts/suite_data_scope_check.py` with the reviewed ownership
//! baseline, app-contract reconciliation, fixture-state tracking and sorted
//! JSON report from #4163. Source review never becomes a runtime verdict.

use regex::Regex;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

const INVENTORY: &str = "security/assurance/suite-data-scope.md";
const MANIFEST: &str = "security/assurance/suite-data-scope.toml";
const CONTRACTS: &str = "issues/app-contracts/apps.toml";
const OWNERSHIP: &str = "botserver/src/apps/registry/ownership.rs";
const SECTION: &str = "## Registry inventory";
const HEADER: &str =
    "| App ID | Resource and operations | Owner scope | Source files | Observed behavior or gap |";
const SEPARATOR: &str = "| --- | --- | --- | --- | --- |";
const SCOPES: [&str; 7] = [
    "user",
    "bot",
    "branch",
    "organization",
    "shared catalog",
    "local",
    "unclassified",
];
const OPERATION_CATEGORIES: [&str; 5] = ["read", "read_write", "execute", "background", "local"];
const FIXTURE_STATES: [&str; 5] = [
    "pending",
    "authored",
    "executed_pass",
    "executed_fail",
    "skipped",
];
const BROWSER_STATES: [&str; 4] = ["pending", "passed", "failed", "skipped"];
const SCOPE_EVIDENCE_USER: [&str; 3] = ["owner", "user_id", "user"];
const SCOPE_EVIDENCE_BOT: [&str; 1] = ["bot"];
const SCOPE_EVIDENCE_BRANCH: [&str; 1] = ["branch"];
const SCOPE_EVIDENCE_ORG: [&str; 1] = ["org"];
const SCOPE_EVIDENCE_SHARED: [&str; 5] = ["catalog", "public", "nil", "shared", "template"];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn product_root() -> PathBuf {
    match env::var("GB_PRODUCT_ROOT") {
        Ok(value) if !value.is_empty() => PathBuf::from(value),
        _ => repo_root(),
    }
}

fn scope_tokens(scope: &str) -> &'static [&'static str] {
    match scope {
        "user" => &SCOPE_EVIDENCE_USER,
        "bot" => &SCOPE_EVIDENCE_BOT,
        "branch" => &SCOPE_EVIDENCE_BRANCH,
        "organization" => &SCOPE_EVIDENCE_ORG,
        "shared catalog" => &SCOPE_EVIDENCE_SHARED,
        _ => &[],
    }
}

fn py_repr(text: &str) -> String {
    if text.contains('\'') && !text.contains('"') {
        format!("\"{text}\"")
    } else {
        format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
    }
}

fn sorted_apps(apps: &HashSet<String>) -> Vec<String> {
    let mut out: Vec<String> = apps.iter().cloned().collect();
    out.sort();
    out
}

fn registry_ids(root: &Path) -> Result<HashSet<String>, String> {
    let registry = root.join("botserver/src/apps/registry");
    let Ok(rx) = Regex::new(r#"id:\s*"([^"]+)""#) else {
        return Ok(HashSet::new());
    };
    let mut ids = HashSet::new();
    let entries =
        fs::read_dir(&registry).map_err(|error| format!("{}: {error}", registry.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let text =
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        for captures in rx.captures_iter(&text) {
            if let Some(value) = captures.get(1) {
                ids.insert(value.as_str().to_string());
            }
        }
    }
    Ok(ids)
}

fn registry_owners(root: &Path) -> Result<HashMap<String, String>, String> {
    let ownership = root.join(OWNERSHIP);
    let text = fs::read_to_string(&ownership)
        .map_err(|error| format!("{}: {error}", ownership.display()))?;
    let rx = Regex::new(r#"^\s*\("([^"]+)",\s*"([^"]+)",\s*AppStatus::"#)
        .map_err(|error| format!("{OWNERSHIP}: owner regex: {error}"))?;
    let mut owners = HashMap::new();
    for line in text.lines() {
        if let Some(captures) = rx.captures(line) {
            if let (Some(app), Some(team)) = (captures.get(1), captures.get(2)) {
                owners.insert(app.as_str().to_string(), team.as_str().to_string());
            }
        }
    }
    if owners.is_empty() {
        return Err(format!("{OWNERSHIP}: no ownership rows found"));
    }
    Ok(owners)
}

fn split_row(line: &str) -> Option<Vec<String>> {
    let fields: Vec<String> = line
        .trim()
        .split('|')
        .map(|field| field.trim().to_string())
        .collect();
    if fields.len() != 7
        || !fields[0].is_empty()
        || !fields[6].is_empty()
        || fields[1..6].iter().any(|field| field.is_empty())
    {
        return None;
    }
    Some(fields[1..6].to_vec())
}

fn parse_resource_cell(cell: &str) -> Option<(String, String, String)> {
    let mut parts = cell.splitn(3, '·');
    let id_part = parts.next()?.trim();
    let operation = parts.next()?.trim();
    let description = parts.next()?.trim();
    let id = id_part.strip_prefix('`')?.strip_suffix('`')?.trim();
    if id.is_empty() || operation.is_empty() || description.is_empty() {
        return None;
    }
    if id.starts_with('-')
        || id.ends_with('-')
        || !id
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    {
        return None;
    }
    Some((id.to_string(), operation.to_string(), description.to_string()))
}

fn normalize_lexical(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    Some(out)
}

fn source_text(root: &Path, source: &str) -> Option<String> {
    let raw = source.trim_matches('`');
    let candidate = if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        root.join(raw)
    };
    let canonical_root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let resolved = fs::canonicalize(&candidate)
        .ok()
        .or_else(|| normalize_lexical(&candidate))?;
    if !resolved.starts_with(&canonical_root) || !resolved.is_file() {
        return None;
    }
    let bytes = fs::read(&resolved).ok()?;
    Some(String::from_utf8_lossy(&bytes).to_string())
}

#[derive(Clone, Debug)]
struct InventoryRow {
    line: usize,
    app: String,
    resource_id: String,
    operation: String,
    description: String,
    scope: String,
    sources: Vec<String>,
}

impl InventoryRow {
    fn key(&self) -> String {
        format!("{}/{}", self.app, self.resource_id)
    }

    fn decision(&self) -> &'static str {
        if self.scope == "unclassified" {
            "pending"
        } else {
            "decided"
        }
    }
}

#[derive(Clone, Debug, Default)]
struct FixtureEvidence {
    tracking_issue: u64,
    evidence_type: String,
    evidence_ref: String,
    assertions: String,
    browser_evidence: String,
    revision: Option<String>,
    fixture_ref: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct Manifest {
    issue: u64,
    pending_issue: u64,
    decided_issue: u64,
    baseline: HashMap<String, String>,
    mappings: BTreeMap<String, Vec<String>>,
    owner_overrides: HashMap<String, String>,
    fixture_pending: HashSet<String>,
    fixture_authored: HashSet<String>,
    fixture_source_checked: HashSet<String>,
    fixture_executed_pass: HashSet<String>,
    fixture_executed_fail: HashSet<String>,
    fixture_skipped: HashSet<String>,
    fixture_browser_pending: HashSet<String>,
    fixture_evidence: HashMap<String, FixtureEvidence>,
}

#[derive(Clone, Debug)]
struct FixtureInfo {
    state: String,
    source_checked: bool,
    execution_status: String,
    browser_evidence: String,
    evidence_type: String,
    evidence_ref: String,
    assertions: String,
    tracking_issue: u64,
}

fn toml_table<'a>(value: &'a toml::Value) -> Option<&'a toml::map::Map<String, toml::Value>> {
    value.as_table()
}

fn toml_str(value: Option<&toml::Value>) -> Option<String> {
    value.and_then(|item| item.as_str()).map(|text| text.to_string())
}

fn toml_u64(value: Option<&toml::Value>) -> Option<u64> {
    value
        .and_then(|item| item.as_integer())
        .and_then(|number| u64::try_from(number).ok())
}

fn toml_str_vec(value: Option<&toml::Value>, label: &str) -> Result<Vec<String>, String> {
    match value {
        None => Ok(Vec::new()),
        Some(toml::Value::Array(items)) => {
            let mut out = Vec::new();
            for item in items {
                match item {
                    toml::Value::String(text) if !text.trim().is_empty() => out.push(text.clone()),
                    _ => {
                        return Err(format!(
                            "{MANIFEST}: {label} must contain nonempty strings"
                        ))
                    }
                }
            }
            Ok(out)
        }
        Some(_) => Err(format!("{MANIFEST}: {label} must be an array of strings")),
    }
}

fn load_manifest(path: &Path) -> Result<Manifest, String> {
    let text = fs::read_to_string(path)
        .map_err(|error| format!("{MANIFEST}: cannot read manifest ({error})"))?;
    let document: toml::Value =
        toml::from_str(&text).map_err(|error| format!("{MANIFEST}: invalid TOML ({error})"))?;
    let root = toml_table(&document).ok_or_else(|| format!("{MANIFEST}: top level must be a table"))?;
    let issue = toml_u64(root.get("issue"))
        .ok_or_else(|| format!("{MANIFEST}: missing positive `issue`"))?;
    let meta = root
        .get("meta")
        .and_then(toml_table)
        .ok_or_else(|| format!("{MANIFEST}: missing [meta] table"))?;
    let pending_issue = toml_u64(meta.get("pending_tracking_issue"))
        .filter(|value| *value > 0)
        .ok_or_else(|| format!("{MANIFEST}: missing positive meta.pending_tracking_issue"))?;
    let decided_issue = toml_u64(meta.get("decided_tracking_issue"))
        .filter(|value| *value > 0)
        .ok_or_else(|| format!("{MANIFEST}: missing positive meta.decided_tracking_issue"))?;

    let baseline_table = root
        .get("baseline")
        .and_then(toml_table)
        .ok_or_else(|| format!("{MANIFEST}: missing [baseline] table"))?;
    let mut baseline = HashMap::new();
    for (state, field) in [("decided", "decided"), ("pending", "pending")] {
        let values = toml_str_vec(baseline_table.get(field), &format!("baseline.{field}"))?;
        for key in values {
            if let Some(previous) = baseline.insert(key.clone(), state.to_string()) {
                return Err(format!(
                    "{MANIFEST}: duplicate baseline id {key} ({previous} and {state})"
                ));
            }
        }
    }
    if baseline.is_empty() {
        return Err(format!("{MANIFEST}: baseline is empty"));
    }

    let mut mappings = BTreeMap::new();
    if let Some(table) = root.get("mappings").and_then(toml_table) {
        for (old_id, value) in table {
            let targets = toml_str_vec(Some(value), &format!("mappings.{old_id}"))?;
            if targets.is_empty() {
                return Err(format!("{MANIFEST}: mapping for {old_id} has no targets"));
            }
            mappings.insert(old_id.clone(), targets);
        }
    }

    let mut owner_overrides = HashMap::new();
    if let Some(table) = root.get("owner_overrides").and_then(toml_table) {
        for (key, value) in table {
            let team = toml_str(Some(value))
                .filter(|text| !text.trim().is_empty())
                .ok_or_else(|| format!("{MANIFEST}: owner override for {key} must be a team"))?;
            owner_overrides.insert(key.clone(), team);
        }
    }

    let fixture = root
        .get("fixture")
        .and_then(toml_table)
        .ok_or_else(|| format!("{MANIFEST}: missing [fixture] table"))?;
    let mut fixture_evidence = HashMap::new();
    if let Some(evidence_table) = fixture.get("evidence").and_then(toml_table) {
        for (app, value) in evidence_table {
            let entry = value
                .as_table()
                .ok_or_else(|| format!("{MANIFEST}: fixture.evidence.{app} must be a table"))?;
            let tracking_issue = toml_u64(entry.get("tracking_issue"))
                .filter(|issue| *issue > 0)
                .ok_or_else(|| format!("{MANIFEST}: fixture.evidence.{app} needs tracking_issue"))?;
            let evidence_type = toml_str(entry.get("evidence_type")).unwrap_or_default();
            if evidence_type.is_empty() {
                return Err(format!(
                    "{MANIFEST}: fixture.evidence.{app} needs evidence_type"
                ));
            }
            fixture_evidence.insert(
                app.clone(),
                FixtureEvidence {
                    tracking_issue,
                    evidence_type,
                    evidence_ref: toml_str(entry.get("evidence_ref")).unwrap_or_default(),
                    assertions: toml_str(entry.get("assertions")).unwrap_or_default(),
                    browser_evidence: toml_str(entry.get("browser_evidence"))
                        .unwrap_or_else(|| "pending".to_string()),
                    revision: toml_str(entry.get("revision")),
                    fixture_ref: toml_str(entry.get("fixture_ref")),
                },
            );
        }
    }

    Ok(Manifest {
        issue,
        pending_issue,
        decided_issue,
        baseline,
        mappings,
        owner_overrides,
        fixture_pending: toml_str_vec(fixture.get("pending"), "fixture.pending")?
            .into_iter()
            .collect(),
        fixture_authored: toml_str_vec(fixture.get("authored"), "fixture.authored")?
            .into_iter()
            .collect(),
        fixture_source_checked: toml_str_vec(
            fixture.get("source_checked"),
            "fixture.source_checked",
        )?
        .into_iter()
        .collect(),
        fixture_executed_pass: toml_str_vec(
            fixture.get("executed_pass"),
            "fixture.executed_pass",
        )?
        .into_iter()
        .collect(),
        fixture_executed_fail: toml_str_vec(
            fixture.get("executed_fail"),
            "fixture.executed_fail",
        )?
        .into_iter()
        .collect(),
        fixture_skipped: toml_str_vec(fixture.get("skipped"), "fixture.skipped")?
            .into_iter()
            .collect(),
        fixture_browser_pending: toml_str_vec(
            fixture.get("browser_pending"),
            "fixture.browser_pending",
        )?
        .into_iter()
        .collect(),
        fixture_evidence,
    })
}

fn load_contracts(path: &Path) -> Result<BTreeMap<String, toml::Value>, String> {
    let text =
        fs::read_to_string(path).map_err(|error| format!("{CONTRACTS}: cannot read ({error})"))?;
    let document: toml::Value =
        toml::from_str(&text).map_err(|error| format!("{CONTRACTS}: invalid TOML ({error})"))?;
    let apps = document
        .get("app")
        .and_then(|value| value.as_table())
        .ok_or_else(|| format!("{CONTRACTS}: no [app.<id>] entries"))?;
    let mut out = BTreeMap::new();
    for (id, value) in apps {
        if !value.is_table() {
            return Err(format!("{CONTRACTS}: app.{id} must be a table"));
        }
        out.insert(id.clone(), value.clone());
    }
    Ok(out)
}

fn owner_for(
    app: &str,
    resource_id: &str,
    owners: &HashMap<String, String>,
    manifest: &Manifest,
) -> Option<String> {
    let key = format!("{app}/{resource_id}");
    manifest
        .owner_overrides
        .get(&key)
        .cloned()
        .or_else(|| owners.get(app).cloned())
}

fn audit_inventory<F>(
    rows: &[(usize, String)],
    apps: &HashSet<String>,
    owners: &HashMap<String, String>,
    manifest: &Manifest,
    mut read_source: F,
) -> (Vec<InventoryRow>, Vec<String>, Vec<(usize, String)>)
where
    F: FnMut(&str) -> Option<String>,
{
    let mut seen: HashSet<String> = HashSet::new();
    let mut inventoried: HashSet<String> = HashSet::new();
    let mut parsed_rows: Vec<InventoryRow> = Vec::new();
    let mut gaps = Vec::new();
    let mut errors = Vec::new();
    for (number, line) in rows {
        let location = format!("{INVENTORY}:{number}");
        let Some(fields) = split_row(line) else {
            errors.push(format!(
                "{location}: expected five nonempty table cells"
            ));
            continue;
        };
        let app = &fields[0];
        let Some((resource_id, operation, description)) = parse_resource_cell(&fields[1]) else {
            errors.push(format!(
                "{location}: resource cell needs `stable-id` · operation · description"
            ));
            continue;
        };
        let scope = &fields[2];
        let evidence = &fields[3];
        if !apps.contains(app) {
            errors.push(format!("{location}: unknown registry app {app}"));
        }
        let key = format!("{app}/{resource_id}");
        if !seen.insert(key.clone()) {
            errors.push(format!(
                "{location}: duplicate resource group {app} / {resource_id}"
            ));
        }
        inventoried.insert(app.clone());
        if !SCOPES.contains(&scope.as_str()) {
            errors.push(format!(
                "{location}: invalid owner scope {}",
                py_repr(scope)
            ));
            continue;
        }
        if !OPERATION_CATEGORIES.contains(&operation.as_str()) {
            errors.push(format!(
                "{location}: invalid operation category {}",
                py_repr(&operation)
            ));
        }
        let sources: Vec<String> = evidence
            .split(',')
            .map(|cell| cell.trim().trim_matches('`').to_string())
            .filter(|source| !source.is_empty())
            .collect();
        if sources.is_empty() {
            errors.push(format!("{location}: invalid source file (none listed)"));
        }
        let mut texts = Vec::new();
        for source in &sources {
            match read_source(source) {
                None => errors.push(format!("{location}: invalid source file {source}")),
                Some(text) => texts.push(text.to_lowercase()),
            }
        }
        if let Some(owner) = owner_for(app, &resource_id, owners, manifest) {
            if owner.trim().is_empty() {
                errors.push(format!("{location}: empty owning team for {key}"));
            }
        } else {
            errors.push(format!("{location}: missing owning team for {key}"));
        }
        if scope == "unclassified" {
            gaps.push((
                *number,
                format!(
                    "Unclassified data scope: {app} / {resource_id} (owner {}, issue #{})",
                    owner_for(app, &resource_id, owners, manifest).unwrap_or_else(|| "unowned".into()),
                    manifest.pending_issue
                ),
            ));
        } else {
            let tokens = scope_tokens(scope);
            if !tokens.is_empty()
                && !texts
                    .iter()
                    .any(|text| tokens.iter().any(|token| text.contains(token)))
            {
                errors.push(format!(
                    "{location}: {scope} classification has no source naming {}",
                    tokens.join("/")
                ));
            }
        }
        parsed_rows.push(InventoryRow {
            line: *number,
            app: app.clone(),
            resource_id,
            operation,
            description,
            scope: scope.clone(),
            sources,
        });
    }

    let missing: BTreeSet<String> = apps
        .iter()
        .filter(|app| !inventoried.contains(*app))
        .cloned()
        .collect();
    for app in missing {
        errors.push(format!(
            "{INVENTORY}: registry app {app} has no data scope entry"
        ));
    }
    if apps.is_empty() {
        errors.push("suite registry is empty".to_string());
    }

    let current: HashMap<String, (&InventoryRow, String)> = parsed_rows
        .iter()
        .map(|row| (row.key(), (row, row.decision().to_string())))
        .collect();

    for (old_id, targets) in &manifest.mappings {
        if current.contains_key(old_id) {
            errors.push(format!(
                "{MANIFEST}: mapping source {old_id} is still present in the inventory"
            ));
        }
        for target in targets {
            if !current.contains_key(target) {
                errors.push(format!(
                    "{MANIFEST}: mapping target {target} for {old_id} is missing from the inventory"
                ));
            }
        }
    }
    for key in manifest.owner_overrides.keys() {
        if !current.contains_key(key) {
            errors.push(format!(
                "{MANIFEST}: owner override {key} does not name a current resource group"
            ));
        }
    }

    for (key, expected) in &manifest.baseline {
        match current.get(key) {
            None => {
                let mapped = manifest
                    .mappings
                    .get(key)
                    .map(|targets| {
                        !targets.is_empty()
                            && targets.iter().all(|target| current.contains_key(target))
                    })
                    .unwrap_or(false);
                if !mapped {
                    errors.push(format!(
                        "{MANIFEST}: baseline resource {key} was deleted without a reviewed mapping"
                    ));
                }
            }
            Some((_row, actual)) => {
                if expected == "decided" && actual == "pending" {
                    errors.push(format!(
                        "{MANIFEST}: previously decided resource {key} lost its classification (reverted to unclassified)"
                    ));
                } else if expected == "pending" && actual == "decided" {
                    errors.push(format!(
                        "{MANIFEST}: resource {key} changed from pending to decided; update the reviewed baseline"
                    ));
                }
            }
        }
    }
    for key in current.keys() {
        if manifest.baseline.contains_key(key) {
            continue;
        }
        let mapped = manifest
            .mappings
            .iter()
            .any(|(old_id, targets)| {
                !current.contains_key(old_id) && targets.iter().any(|target| target == key)
            });
        if !mapped {
            errors.push(format!(
                "{MANIFEST}: new resource group {key} is not in the reviewed baseline"
            ));
        }
    }

    (parsed_rows, errors, gaps)
}

fn validate_fixtures<F>(
    apps: &HashSet<String>,
    manifest: &Manifest,
    mut read_source: F,
) -> (HashMap<String, FixtureInfo>, Vec<String>)
where
    F: FnMut(&str) -> Option<String>,
{
    let mut errors = Vec::new();
    let mut primary: HashMap<String, String> = HashMap::new();
    let state_lists: [(&str, &HashSet<String>); 5] = [
        ("pending", &manifest.fixture_pending),
        ("authored", &manifest.fixture_authored),
        ("executed_pass", &manifest.fixture_executed_pass),
        ("executed_fail", &manifest.fixture_executed_fail),
        ("skipped", &manifest.fixture_skipped),
    ];
    for (state, set) in state_lists {
        for app in set {
            if !apps.contains(app) {
                errors.push(format!(
                    "{MANIFEST}: fixture state {state} names unknown app {app}"
                ));
                continue;
            }
            if let Some(previous) = primary.insert(app.clone(), state.to_string()) {
                errors.push(format!(
                    "{MANIFEST}: app {app} has more than one fixture state ({previous}, {state})"
                ));
            }
        }
    }
    for app in sorted_apps(apps) {
        if !primary.contains_key(&app) {
            errors.push(format!(
                "{MANIFEST}: registry app {app} has no fixture state entry"
            ));
        }
    }
    for app in &manifest.fixture_source_checked {
        if !apps.contains(app) {
            errors.push(format!(
                "{MANIFEST}: source_checked fixture names unknown app {app}"
            ));
        } else if matches!(
            primary.get(app).map(|state| state.as_str()),
            None | Some("pending") | Some("skipped")
        ) {
            errors.push(format!(
                "{MANIFEST}: fixture {app} is marked source_checked without an authored or executed fixture"
            ));
        }
    }
    for app in &manifest.fixture_browser_pending {
        if !apps.contains(app) {
            errors.push(format!(
                "{MANIFEST}: browser_pending names unknown app {app}"
            ));
        }
    }
    for (app, evidence) in &manifest.fixture_evidence {
        if !apps.contains(app) {
            errors.push(format!(
                "{MANIFEST}: fixture evidence names unknown app {app}"
            ));
            continue;
        }
        if !BROWSER_STATES.contains(&evidence.browser_evidence.as_str()) {
            errors.push(format!(
                "{MANIFEST}: fixture evidence for {app} has invalid browser_evidence {}",
                py_repr(&evidence.browser_evidence)
            ));
        }
        match evidence.evidence_type.as_str() {
            "none" => {
                if !evidence.evidence_ref.trim().is_empty() {
                    errors.push(format!(
                        "{MANIFEST}: fixture evidence for {app} has type none but cites {}",
                        evidence.evidence_ref
                    ));
                }
            }
            "test_source" | "source" | "fixture_source" | "result" => {
                if evidence.evidence_ref.trim().is_empty() {
                    errors.push(format!(
                        "{MANIFEST}: fixture evidence for {app} needs evidence_ref"
                    ));
                } else {
                    match read_source(&evidence.evidence_ref) {
                        None => errors.push(format!(
                            "{MANIFEST}: fixture evidence for {app} cites missing source {}",
                            evidence.evidence_ref
                        )),
                        Some(text) => {
                            if evidence.evidence_type == "test_source"
                                && !text.contains("#[test]")
                                && !text.contains("#[tokio::test]")
                            {
                                errors.push(format!(
                                    "{MANIFEST}: test_source evidence for {app} cites no Rust test in {}",
                                    evidence.evidence_ref
                                ));
                            }
                        }
                    }
                }
            }
            other => errors.push(format!(
                "{MANIFEST}: fixture evidence for {app} has invalid evidence_type {}",
                py_repr(other)
            )),
        }
    }

    let mut fixtures = HashMap::new();
    for app in sorted_apps(apps) {
        let state = primary
            .get(&app)
            .cloned()
            .unwrap_or_else(|| "pending".to_string());
        let evidence = manifest.fixture_evidence.get(&app);
        if state == "authored" && evidence.is_none() {
            errors.push(format!(
                "{MANIFEST}: authored fixture for {app} has no fixture_evidence entry"
            ));
        }
        if matches!(state.as_str(), "executed_pass" | "executed_fail") {
            let complete = evidence
                .map(|entry| {
                    entry
                        .revision
                        .as_deref()
                        .map(|text| !text.trim().is_empty())
                        .unwrap_or(false)
                        && entry
                            .fixture_ref
                            .as_deref()
                            .map(|text| !text.trim().is_empty())
                            .unwrap_or(false)
                })
                .unwrap_or(false);
            if !complete {
                errors.push(format!(
                    "{MANIFEST}: executed fixture claim for {app} requires revision and fixture_ref"
                ));
            }
        }
        let execution_status = match state.as_str() {
            "authored" => "awaiting_execution",
            "executed_pass" => "passed",
            "executed_fail" => "failed",
            "skipped" => "skipped",
            _ => "not_run",
        };
        let evidence_type = evidence
            .map(|entry| entry.evidence_type.clone())
            .unwrap_or_else(|| "none".to_string());
        if state == "pending" && evidence_type != "none" {
            errors.push(format!(
                "{MANIFEST}: pending fixture for {app} must not claim {evidence_type} evidence"
            ));
        }
        let evidence_ref = evidence
            .map(|entry| entry.evidence_ref.clone())
            .unwrap_or_default();
        let assertions = evidence
            .map(|entry| entry.assertions.clone())
            .unwrap_or_else(|| {
                "Synthetic data-scope fixture not authored yet; owner, approved collaborator, branch, organization, revoked-grant, list/detail/pagination/export, denied-edit, delayed-task and branch-change outcomes remain pending.".to_string()
            });
        let tracking_issue = evidence
            .map(|entry| entry.tracking_issue)
            .unwrap_or(manifest.pending_issue);
        let browser_evidence = evidence
            .map(|entry| entry.browser_evidence.clone())
            .unwrap_or_else(|| {
                if manifest.fixture_browser_pending.contains(&app) {
                    "pending".to_string()
                } else {
                    "not_recorded".to_string()
                }
            });
        let source_checked = manifest.fixture_source_checked.contains(&app);
        if !FIXTURE_STATES.contains(&state.as_str()) {
            errors.push(format!(
                "{MANIFEST}: invalid fixture state {} for {app}",
                py_repr(&state)
            ));
        }
        fixtures.insert(
            app,
            FixtureInfo {
                state,
                source_checked,
                execution_status: execution_status.to_string(),
                browser_evidence,
                evidence_type,
                evidence_ref,
                assertions,
                tracking_issue,
            },
        );
    }
    (fixtures, errors)
}

fn app_decision_state(rows: &[InventoryRow], app: &str) -> String {
    let mut decided = 0usize;
    let mut pending = 0usize;
    for row in rows.iter().filter(|row| row.app == app) {
        if row.scope == "unclassified" {
            pending += 1;
        } else {
            decided += 1;
        }
    }
    if pending > 0 && decided > 0 {
        "mixed".to_string()
    } else if pending > 0 {
        "pending".to_string()
    } else if decided > 0 {
        "decided".to_string()
    } else {
        "pending".to_string()
    }
}

fn validate_contracts(
    contracts: &BTreeMap<String, toml::Value>,
    apps: &HashSet<String>,
    owners: &HashMap<String, String>,
    rows: &[InventoryRow],
    fixtures: &HashMap<String, FixtureInfo>,
    manifest: &Manifest,
) -> Vec<String> {
    let mut errors = Vec::new();
    for id in contracts.keys() {
        if !apps.contains(id) {
            errors.push(format!("contract for `{id}`, which is not a registry app"));
        }
    }
    for app in sorted_apps(apps) {
        let Some(entry) = contracts.get(&app) else {
            errors.push(format!("`{app}` has no [app.{app}] contract entry"));
            continue;
        };
        let Some(table) = entry.as_table() else {
            errors.push(format!("{CONTRACTS}: app.{app} must be a table"));
            continue;
        };
        let owner = owners.get(&app).cloned().unwrap_or_default();
        let decision = app_decision_state(rows, &app);
        let fixture = fixtures.get(&app);
        let expected_fixture = fixture
            .map(|info| info.state.clone())
            .unwrap_or_else(|| "pending".to_string());
        let expected_fixture_issue = fixture
            .map(|info| info.tracking_issue)
            .unwrap_or(manifest.pending_issue);
        let expected = [
            ("qa_owner", owner),
            ("qa_decision", decision),
            ("qa_fixture", expected_fixture),
            ("qa_issue", manifest.issue.to_string()),
            ("qa_fixture_issue", expected_fixture_issue.to_string()),
        ];
        for (field, want) in expected {
            let got = table
                .get(field)
                .map(|value| match value {
                    toml::Value::String(text) => text.clone(),
                    toml::Value::Integer(number) => number.to_string(),
                    other => format!("{other:?}"),
                })
                .unwrap_or_else(|| "<missing>".to_string());
            if got != want {
                errors.push(format!(
                    "{CONTRACTS}: app.{app}.{field} is {got}, expected {want}"
                ));
            }
        }
    }
    errors
}

fn build_report(
    apps: &HashSet<String>,
    contract_count: usize,
    owners: &HashMap<String, String>,
    rows: &[InventoryRow],
    manifest: &Manifest,
    fixtures: &HashMap<String, FixtureInfo>,
) -> Value {
    let mut sorted_rows: Vec<&InventoryRow> = rows.iter().collect();
    sorted_rows.sort_by(|left, right| {
        left.app
            .cmp(&right.app)
            .then(left.resource_id.cmp(&right.resource_id))
    });

    let mut scope_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut decision_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut app_decision_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut fixture_state_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut resources = Vec::new();
    let mut resources_by_app: HashMap<String, Vec<&InventoryRow>> = HashMap::new();
    for row in rows {
        resources_by_app.entry(row.app.clone()).or_default().push(row);
    }
    for row in &sorted_rows {
        let decision = row.decision();
        *scope_counts.entry(row.scope.clone()).or_default() += 1;
        *decision_counts.entry(decision.to_string()).or_default() += 1;
        let owner = owner_for(&row.app, &row.resource_id, owners, manifest)
            .unwrap_or_else(|| "unowned".to_string());
        let tracking_issue = if decision == "pending" {
            manifest.pending_issue
        } else {
            manifest.decided_issue
        };
        resources.push(json!({
            "app_id": row.app.clone(),
            "resource_id": row.resource_id.clone(),
            "operation_category": row.operation.clone(),
            "scope": row.scope.clone(),
            "decision_status": decision,
            "owning_team": owner,
            "evidence_type": if decision == "decided" { "source" } else { "source_lead" },
            "evidence_ref": row.sources.join(","),
            "tracking_issue": tracking_issue,
            "inventory_line": row.line,
            "description": row.description.clone(),
        }));
    }

    let mut app_entries = Vec::new();
    let mut fixture_entries = Vec::new();
    for app in sorted_apps(apps) {
        let rows_for_app = resources_by_app.get(&app).cloned().unwrap_or_default();
        let decided = rows_for_app
            .iter()
            .filter(|row| row.scope != "unclassified")
            .count();
        let pending = rows_for_app.len().saturating_sub(decided);
        let decision_state = app_decision_state(rows, &app);
        *app_decision_counts
            .entry(decision_state.clone())
            .or_default() += 1;
        let fixture = fixtures.get(&app);
        let fixture_state = fixture
            .map(|info| info.state.clone())
            .unwrap_or_else(|| "pending".to_string());
        *fixture_state_counts
            .entry(fixture_state.clone())
            .or_default() += 1;
        let fixture_execution = fixture
            .map(|info| info.execution_status.clone())
            .unwrap_or_else(|| "not_run".to_string());
        let fixture_evidence_type = fixture
            .map(|info| info.evidence_type.clone())
            .unwrap_or_else(|| "none".to_string());
        let fixture_evidence_ref = fixture
            .map(|info| info.evidence_ref.clone())
            .unwrap_or_default();
        let fixture_tracking_issue = fixture
            .map(|info| info.tracking_issue)
            .unwrap_or(manifest.pending_issue);
        let browser_evidence = fixture
            .map(|info| info.browser_evidence.clone())
            .unwrap_or_else(|| "pending".to_string());
        let fixture_source_checked = fixture
            .map(|info| info.source_checked)
            .unwrap_or(false);
        let assertions = fixture
            .map(|info| info.assertions.clone())
            .unwrap_or_default();
        app_entries.push(json!({
            "app_id": app.clone(),
            "owning_team": owners.get(&app).cloned().unwrap_or_else(|| "unowned".to_string()),
            "decision_state": decision_state.clone(),
            "resource_count": rows_for_app.len(),
            "decided_count": decided,
            "pending_count": pending,
            "fixture_state": fixture_state.clone(),
            "fixture_source_checked": fixture_source_checked,
            "fixture_execution_status": fixture_execution.clone(),
            "fixture_evidence_type": fixture_evidence_type.clone(),
            "fixture_evidence_ref": fixture_evidence_ref.clone(),
            "fixture_tracking_issue": fixture_tracking_issue,
            "browser_evidence": browser_evidence.clone(),
        }));
        fixture_entries.push(json!({
            "app_id": app,
            "state": fixture_state,
            "source_checked": fixture_source_checked,
            "execution_status": fixture_execution,
            "browser_evidence": browser_evidence,
            "evidence_type": fixture_evidence_type,
            "evidence_ref": fixture_evidence_ref,
            "assertions": assertions,
            "tracking_issue": fixture_tracking_issue,
        }));
    }

    let inventory_app_count = resources_by_app.len();
    let fixture_source_checked_count = fixtures.values().filter(|info| info.source_checked).count();
    let browser_pending_count = fixtures
        .values()
        .filter(|info| info.browser_evidence == "pending")
        .count();
    let awaiting_execution_count = fixtures
        .values()
        .filter(|info| info.execution_status == "awaiting_execution")
        .count();
    let fixture_dimensions = json!({
        "pending": fixture_state_counts.get("pending").copied().unwrap_or(0),
        "authored": fixture_state_counts.get("authored").copied().unwrap_or(0),
        "source_checked": fixture_source_checked_count,
        "executed_pass": fixture_state_counts.get("executed_pass").copied().unwrap_or(0),
        "executed_fail": fixture_state_counts.get("executed_fail").copied().unwrap_or(0),
        "skipped": fixture_state_counts.get("skipped").copied().unwrap_or(0),
        "awaiting_execution": awaiting_execution_count,
        "browser_pending": browser_pending_count,
    });
    json!({
        "issue": manifest.issue,
        "inventory": INVENTORY,
        "manifest": MANIFEST,
        "contracts": CONTRACTS,
        "counts": {
            "registry_apps": apps.len(),
            "contract_apps": contract_count,
            "inventory_apps": inventory_app_count,
            "resource_groups": rows.len(),
            "decided_groups": decision_counts.get("decided").copied().unwrap_or(0),
            "pending_groups": decision_counts.get("pending").copied().unwrap_or(0),
            "app_decision_states": app_decision_counts,
            "scopes": scope_counts,
            "fixture_states": fixture_state_counts,
            "fixture_dimensions": fixture_dimensions,
        },
        "resources": resources,
        "apps": app_entries,
        "fixtures": fixture_entries,
    })
}

fn run_self_test() -> i32 {
    fn synthetic_contract(
        owner: &str,
        decision: &str,
        fixture: &str,
        fixture_issue: u64,
    ) -> toml::Value {
        let mut table = toml::map::Map::new();
        table.insert(
            "qa_owner".to_string(),
            toml::Value::String(owner.to_string()),
        );
        table.insert(
            "qa_decision".to_string(),
            toml::Value::String(decision.to_string()),
        );
        table.insert(
            "qa_fixture".to_string(),
            toml::Value::String(fixture.to_string()),
        );
        table.insert("qa_issue".to_string(), toml::Value::Integer(4163));
        table.insert(
            "qa_fixture_issue".to_string(),
            toml::Value::Integer(fixture_issue as i64),
        );
        toml::Value::Table(table)
    }

    fn synthetic_contracts() -> BTreeMap<String, toml::Value> {
        let mut contracts = BTreeMap::new();
        contracts.insert(
            "about".to_string(),
            synthetic_contract("platform", "pending", "pending", 4163),
        );
        contracts.insert(
            "banking".to_string(),
            synthetic_contract("business", "decided", "pending", 4163),
        );
        contracts.insert(
            "docs".to_string(),
            synthetic_contract("office", "decided", "pending", 4163),
        );
        contracts
    }

    fn synthetic_manifest() -> Manifest {
        let mut baseline = HashMap::new();
        baseline.insert("about/metadata".to_string(), "pending".to_string());
        baseline.insert("banking/accounts".to_string(), "decided".to_string());
        baseline.insert("docs/documents".to_string(), "decided".to_string());
        let fixture_pending: HashSet<String> = ["about", "banking", "docs"]
            .iter()
            .map(|app| (*app).to_string())
            .collect();
        let fixture_browser_pending = fixture_pending.clone();
        Manifest {
            issue: 4163,
            pending_issue: 4163,
            decided_issue: 3664,
            baseline,
            mappings: BTreeMap::new(),
            owner_overrides: HashMap::new(),
            fixture_pending,
            fixture_authored: HashSet::new(),
            fixture_source_checked: HashSet::new(),
            fixture_executed_pass: HashSet::new(),
            fixture_executed_fail: HashSet::new(),
            fixture_skipped: HashSet::new(),
            fixture_browser_pending,
            fixture_evidence: HashMap::new(),
        }
    }

    fn validate_synthetic(
        rows: &[&str],
        apps: &HashSet<String>,
        owners: &HashMap<String, String>,
        manifest: &Manifest,
        contracts: &BTreeMap<String, toml::Value>,
        sources: &HashMap<String, String>,
    ) -> (Vec<String>, Vec<InventoryRow>, Vec<(usize, String)>, HashMap<String, FixtureInfo>) {
        let numbered: Vec<(usize, String)> = rows
            .iter()
            .enumerate()
            .map(|(index, line)| (index + 2, (*line).to_string()))
            .collect();
        let (parsed, mut errors, gaps) =
            audit_inventory(&numbered, apps, owners, manifest, |source| {
                sources.get(source).cloned()
            });
        let (fixtures, fixture_errors) =
            validate_fixtures(apps, manifest, |source| sources.get(source).cloned());
        errors.extend(fixture_errors);
        errors.extend(validate_contracts(
            contracts, apps, owners, &parsed, &fixtures, manifest,
        ));
        (errors, parsed, gaps, fixtures)
    }

    let apps: HashSet<String> = ["about", "banking", "docs"]
        .iter()
        .map(|item| (*item).to_string())
        .collect();
    let mut owners = HashMap::new();
    owners.insert("about".to_string(), "platform".to_string());
    owners.insert("banking".to_string(), "business".to_string());
    owners.insert("docs".to_string(), "office".to_string());
    let mut sources: HashMap<String, String> = HashMap::new();
    for (path, text) in [
        ("suite/docs.html", "<html>docs</html>"),
        ("suite/banking.html", "<html>banking</html>"),
        ("rust/docs_user.rs", "// verified owner, user_id from the session"),
        ("rust/banking_branch.rs", "WHERE banking_accounts.branch_id = $1"),
        ("rust/banking_plain.rs", "SELECT * FROM banking_accounts"),
    ] {
        sources.insert(path.to_string(), text.to_string());
    }
    let good = [
        "| about | `metadata` · read · Product metadata | unclassified | `suite/docs.html` | Needs an owner decision. |",
        "| banking | `accounts` · read_write · Accounts | branch | `rust/banking_branch.rs` | Queries filter by branch. |",
        "| docs | `documents` · read_write · Documents | user | `rust/docs_user.rs` | Verified owner prefix. |",
    ];
    let manifest = synthetic_manifest();
    let contracts = synthetic_contracts();
    let mut failures = Vec::new();

    {
        let (errors, _parsed, gaps, _fixtures) =
            validate_synthetic(&good, &apps, &owners, &manifest, &contracts, &sources);
        if !errors.is_empty() {
            failures.push(format!("valid inventory was rejected: {}", errors.join("\n")));
        }
        if gaps.len() != 1 || !gaps[0].1.contains("about") {
            failures.push("unclassified row was not reported as a gap".to_string());
        }
    }

    let cases: [(&str, Vec<&str>, Vec<&str>); 8] = [
        (
            "invalid scope",
            vec!["| banking | `accounts` · read_write · Accounts | planet | `rust/banking_branch.rs` | x |"],
            vec!["invalid owner scope"],
        ),
        (
            "unknown app",
            vec!["| nowhere | `accounts` · read_write · Accounts | branch | `rust/banking_branch.rs` | x |"],
            vec!["unknown registry app"],
        ),
        (
            "duplicate resource",
            vec![good[1], good[1]],
            vec!["duplicate resource group"],
        ),
        (
            "missing app entry",
            vec![good[1]],
            vec!["docs has no data scope entry"],
        ),
        (
            "missing source",
            vec!["| banking | `accounts` · read_write · Accounts | branch | `rust/absent.rs` | x |"],
            vec!["invalid source file"],
        ),
        (
            "evidence mismatch",
            vec!["| banking | `accounts` · read_write · Accounts | branch | `rust/banking_plain.rs` | x |"],
            vec!["no source naming branch"],
        ),
        (
            "malformed row",
            vec!["| banking | Accounts | branch |"],
            vec!["expected five nonempty table cells"],
        ),
        (
            "missing stable id",
            vec!["| banking | Accounts | branch | `rust/banking_branch.rs` | x |"],
            vec!["stable-id"],
        ),
    ];
    for (name, rows, expected) in cases {
        let (errors, _parsed, _gaps, _fixtures) =
            validate_synthetic(&rows, &apps, &owners, &manifest, &contracts, &sources);
        let joined = errors.join("\n");
        for marker in expected {
            if !joined.contains(marker) {
                failures.push(format!("{name}: expected {marker:?} in {joined:?}"));
            }
        }
    }

    // Wording-only edits keep the stable ID and baseline identity.
    {
        let rows = [
            good[0],
            "| banking | `accounts` · read_write · Account records and statements | branch | `rust/banking_branch.rs` | Queries filter by branch. |",
            good[2],
        ];
        let (errors, _parsed, _gaps, _fixtures) =
            validate_synthetic(&rows, &apps, &owners, &manifest, &contracts, &sources);
        if !errors.is_empty() {
            failures.push(format!(
                "wording-only edit lost identity: {}",
                errors.join("\n")
            ));
        }
    }

    // A previously decided row reverting to unclassified fails.
    {
        let rows = [
            good[0],
            "| banking | `accounts` · read_write · Accounts | unclassified | `rust/banking_branch.rs` | x |",
            good[2],
        ];
        let (errors, _parsed, _gaps, _fixtures) =
            validate_synthetic(&rows, &apps, &owners, &manifest, &contracts, &sources);
        let joined = errors.join("\n");
        if !joined.contains("lost its classification") {
            failures.push(format!(
                "classification loss was not rejected: {joined:?}"
            ));
        }
    }

    // Dropping a decided row while fixing another pending row still fails.
    {
        let rows = [
            "| about | `metadata` · read · Product metadata | local | `rust/docs_user.rs` | x |",
            "| banking | `accounts` · read_write · Accounts | unclassified | `rust/banking_branch.rs` | x |",
            good[2],
        ];
        let (errors, _parsed, _gaps, _fixtures) =
            validate_synthetic(&rows, &apps, &owners, &manifest, &contracts, &sources);
        let joined = errors.join("\n");
        if !joined.contains("lost its classification")
            || !joined.contains("changed from pending to decided")
        {
            failures.push(format!(
                "simultaneous fix and drop was not rejected: {joined:?}"
            ));
        }
    }

    // An unreviewed deletion fails even if the total row count is preserved.
    {
        let rows = [
            good[0],
            good[1],
            "| docs | `other` · read · Other | unclassified | `rust/docs_user.rs` | x |",
        ];
        let (errors, _parsed, _gaps, _fixtures) =
            validate_synthetic(&rows, &apps, &owners, &manifest, &contracts, &sources);
        let joined = errors.join("\n");
        if !joined.contains("deleted without a reviewed mapping")
            || !joined.contains("not in the reviewed baseline")
        {
            failures.push(format!(
                "unreviewed deletion/add was not rejected: {joined:?}"
            ));
        }
    }

    // A reviewed rename with a mapping is accepted and keeps the mapping.
    {
        let rows = [
            good[0],
            "| banking | `accounts-v2` · read_write · Accounts | branch | `rust/banking_branch.rs` | Queries filter by branch. |",
            good[2],
        ];
        let mut renamed = manifest.clone();
        renamed.baseline.remove("banking/accounts");
        renamed
            .baseline
            .insert("banking/accounts-v2".to_string(), "decided".to_string());
        renamed.mappings.insert(
            "banking/accounts".to_string(),
            vec!["banking/accounts-v2".to_string()],
        );
        let (errors, _parsed, _gaps, _fixtures) =
            validate_synthetic(&rows, &apps, &owners, &renamed, &contracts, &sources);
        if !errors.is_empty() {
            failures.push(format!(
                "reviewed rename was rejected: {}",
                errors.join("\n")
            ));
        }
    }

    // Contract drift fails.
    {
        let mut drifted = contracts.clone();
        drifted.insert(
            "banking".to_string(),
            synthetic_contract("desktop", "decided", "pending", 4163),
        );
        let (errors, _parsed, _gaps, _fixtures) =
            validate_synthetic(&good, &apps, &owners, &manifest, &drifted, &sources);
        if !errors.join("\n").contains("qa_owner") {
            failures.push(format!("app-contract owner drift was not rejected"));
        }
    }

    // A missing fixture state fails.
    {
        let mut missing_fixture = manifest.clone();
        missing_fixture.fixture_pending.remove("docs");
        let (errors, _parsed, _gaps, _fixtures) =
            validate_synthetic(&good, &apps, &owners, &missing_fixture, &contracts, &sources);
        if !errors.join("\n").contains("docs has no fixture state entry") {
            failures.push(format!("missing fixture state was not rejected"));
        }
    }

    // An executed fixture claim without revision/fixture_ref fails.
    {
        let mut executed = manifest.clone();
        executed.fixture_pending.remove("about");
        executed.fixture_executed_pass.insert("about".to_string());
        let (errors, _parsed, _gaps, _fixtures) =
            validate_synthetic(&good, &apps, &owners, &executed, &contracts, &sources);
        if !errors.join("\n").contains("requires revision and fixture_ref") {
            failures.push(format!("unrecorded execution claim was not rejected"));
        }
    }

    let (_, parsed, _, fixtures) =
        validate_synthetic(&good, &apps, &owners, &manifest, &contracts, &sources);
    let report = build_report(&apps, contracts.len(), &owners, &parsed, &manifest, &fixtures);
    let resources = report
        .get("resources")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if resources.len() != 3
        || resources[0].get("app_id").and_then(Value::as_str) != Some("about")
        || resources[1].get("app_id").and_then(Value::as_str) != Some("banking")
        || resources[2].get("resource_id").and_then(Value::as_str) != Some("documents")
    {
        failures.push("JSON report was not sorted by app/resource id".to_string());
    }
    for field in [
        "app_id",
        "resource_id",
        "operation_category",
        "scope",
        "decision_status",
        "owning_team",
        "evidence_type",
        "evidence_ref",
    ] {
        if resources
            .first()
            .and_then(|item| item.get(field))
            .is_none()
        {
            failures.push(format!("JSON report is missing field {field}"));
        }
    }
    if report
        .get("counts")
        .and_then(|counts| counts.get("registry_apps"))
        .and_then(Value::as_u64)
        != Some(3)
    {
        failures.push("JSON report did not reconcile registry app count".to_string());
    }

    for failure in &failures {
        eprintln!("self-test: {failure}");
    }
    if failures.is_empty() { 0 } else { 1 }
}

fn inventory_table(root: &Path) -> Result<(Vec<String>, usize, usize), String> {
    let path = root.join(INVENTORY);
    let text = fs::read_to_string(&path)
        .map_err(|error| format!("{INVENTORY}: cannot read inventory table ({error})"))?;
    let lines: Vec<String> = text.lines().map(|line| line.to_string()).collect();
    let section = lines
        .iter()
        .position(|line| line == SECTION)
        .ok_or_else(|| format!("{INVENTORY}: cannot read inventory table ('{SECTION}' not found)"))?;
    let end = (section + 1..lines.len())
        .find(|number| lines[*number].starts_with("## "))
        .unwrap_or(lines.len());
    let header = (section + 1..end)
        .find(|number| lines[*number] == HEADER)
        .ok_or_else(|| format!("{INVENTORY}: cannot read inventory table (header not found)"))?;
    if header + 1 >= end || lines.get(header + 1).map(|line| line.as_str()) != Some(SEPARATOR) {
        return Err(format!(
            "{INVENTORY}: cannot read inventory table (missing inventory table separator)"
        ));
    }
    Ok((lines, header, end))
}

pub(crate) fn run(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "--self-test") {
        return run_self_test();
    }
    if run_self_test() != 0 {
        return 1;
    }
    let root = repo_root();
    let product = product_root();
    let (lines, header, end) = match inventory_table(&root) {
        Ok(values) => values,
        Err(message) => {
            eprintln!("{message}");
            return 1;
        }
    };
    let mut rows: Vec<(usize, String)> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut table_interrupted = false;
    for index in header + 2..end {
        let number = index + 1;
        let line = &lines[index];
        if line.trim().is_empty() {
            table_interrupted = true;
            continue;
        }
        if table_interrupted {
            errors.push(format!(
                "{INVENTORY}:{number}: inventory rows must form one contiguous table"
            ));
            table_interrupted = false;
        }
        rows.push((number, line.clone()));
    }
    let apps = match registry_ids(&product) {
        Ok(apps) => apps,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    // `registry_owners` resolves OWNERSHIP relative to the supplied product
    // root. Passing the ownership file itself made the checker append the
    // relative path twice and fail before it could validate any contracts.
    let owners_root = if product.join(OWNERSHIP).is_file() {
        product.as_path()
    } else {
        root.as_path()
    };
    let owners = match registry_owners(owners_root) {
        Ok(owners) => owners,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    if let Some(missing) = apps
        .iter()
        .find(|app| !owners.contains_key(*app))
        .cloned()
    {
        errors.push(format!(
            "{OWNERSHIP}: registry app {missing} has no ownership row"
        ));
    }
    let manifest_path = root.join(MANIFEST);
    let manifest = match load_manifest(&manifest_path) {
        Ok(manifest) => manifest,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    let contracts_path = if product.join(CONTRACTS).is_file() {
        product.join(CONTRACTS)
    } else {
        root.join(CONTRACTS)
    };
    let contracts = match load_contracts(&contracts_path) {
        Ok(contracts) => contracts,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    let (parsed, audited, gaps) = audit_inventory(
        &rows,
        &apps,
        &owners,
        &manifest,
        |source| source_text(&root, source),
    );
    errors.extend(audited);
    let (fixtures, fixture_errors) =
        validate_fixtures(&apps, &manifest, |source| source_text(&root, source));
    errors.extend(fixture_errors);
    errors.extend(validate_contracts(
        &contracts,
        &apps,
        &owners,
        &parsed,
        &fixtures,
        &manifest,
    ));

    let github = env::var("GITHUB_ACTIONS")
        .map(|value| value == "true")
        .unwrap_or(false);
    for (number, gap) in &gaps {
        if github {
            println!(
                "::warning file={INVENTORY},line={number}::{}",
                gap.replace('%', "%25")
            );
        } else {
            println!("{INVENTORY}:{number}: {gap}");
        }
    }
    for error in &errors {
        eprintln!("{error}");
    }
    if !errors.is_empty() {
        return 1;
    }

    let report = build_report(
        &apps,
        contracts.len(),
        &owners,
        &parsed,
        &manifest,
        &fixtures,
    );
    if args
        .iter()
        .any(|arg| arg == "--json" || arg == "--report-json")
    {
        match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("{MANIFEST}: cannot serialize report ({error})");
                return 1;
            }
        }
        return 0;
    }

    let counts = report
        .get("counts")
        .cloned()
        .unwrap_or_else(|| json!({}));
    let pending_groups = counts
        .get("pending_groups")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let decided_groups = counts
        .get("decided_groups")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let resources = counts
        .get("resource_groups")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let fixture_states = counts
        .get("fixture_states")
        .cloned()
        .unwrap_or_else(|| json!({}));
    println!(
        "Suite data scope: {} apps inventoried ({} contracts, {} resource groups, {} decided, {} pending; fixture states {}; browser evidence pending)",
        apps.len(),
        contracts.len(),
        resources,
        decided_groups,
        pending_groups,
        fixture_states.get("authored").and_then(Value::as_u64).unwrap_or(0)
    );
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_row_requires_five_trimmed_cells_and_empty_edges() {
        assert_eq!(
            split_row("| app | Resource | user | `src.rs` | behavior |"),
            Some(vec![
                "app".into(),
                "Resource".into(),
                "user".into(),
                "`src.rs`".into(),
                "behavior".into()
            ])
        );
        assert!(split_row("| app | Resource | user |").is_none());
        assert!(split_row("| app | | user | `x` | y |").is_none());
    }

    #[test]
    fn resource_cell_carries_stable_id_operation_and_description() {
        assert_eq!(
            parse_resource_cell("`accounts-statements` · read_write · Account listing"),
            Some((
                "accounts-statements".into(),
                "read_write".into(),
                "Account listing".into()
            ))
        );
        assert!(parse_resource_cell("Account listing").is_none());
        assert!(parse_resource_cell("`Bad ID` · read · Accounts").is_none());
        assert!(parse_resource_cell("`id` · read ·").is_none());
    }

    #[test]
    fn self_test_passes() {
        assert_eq!(run_self_test(), 0);
    }
}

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

#[path = "scope_inputs.rs"]
mod scope_inputs;
use scope_inputs::{registry_ids, registry_owners, split_row, parse_resource_cell, source_text};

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

#[path = "scope_manifest.rs"]
mod scope_manifest;
use scope_manifest::{load_manifest, load_contracts};

#[path = "scope_inventory.rs"]
mod scope_inventory;
use scope_inventory::{owner_for, audit_inventory};

#[path = "scope_fixtures.rs"]
mod scope_fixtures;
use scope_fixtures::{validate_fixtures, app_decision_state, validate_contracts};

#[path = "scope_report.rs"]
mod scope_report;
use scope_report::build_report;

#[path = "scope_self_test.rs"]
mod scope_self_test;
use scope_self_test::run_self_test;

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
            eprintln!(
                "::warning file={INVENTORY},line={number}::{}",
                gap.replace('%', "%25")
            );
        } else {
            eprintln!("{INVENTORY}:{number}: {gap}");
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

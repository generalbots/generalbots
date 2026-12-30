//! Synthetic regression cases for the ownership guard.
use super::*;

pub(super) fn run_self_test() -> i32 {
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

    // A reviewed split keeps both children attributable to the old decision.
    {
        let mut rows = [
            good[0], good[2],
            "| banking | `list` · read · List | branch | `rust/banking_branch.rs` | Scoped. |",
            "| banking | `edit` · read_write · Edit | branch | `rust/banking_branch.rs` | Scoped. |",
        ];
        let mut split = manifest.clone();
        split.mappings.insert("banking/accounts".into(), vec!["banking/list".into(), "banking/edit".into()]);
        let (errors, parsed, _, fixtures) =
            validate_synthetic(&rows, &apps, &owners, &split, &contracts, &sources);
        let report = build_report(&apps, contracts.len(), &owners, &parsed, &split, &fixtures);
        let linked = report["resources"].as_array().into_iter().flatten()
            .filter(|row| row["previous_ids"] == json!(["banking/accounts"])).count();
        if !errors.is_empty() || linked != 2 {
            failures.push(format!("reviewed split lost attribution: {errors:?}"));
        }
        rows[3] = "| banking | `edit` · read_write · Edit | unclassified | `rust/banking_branch.rs` | Unknown. |";
        let (errors, _, _, _) =
            validate_synthetic(&rows, &apps, &owners, &split, &contracts, &sources);
        if !errors.iter().any(|e| e.contains("lost the classification")) {
            failures.push("a split silently lost a decided scope".into());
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

    {
        let mut executed = manifest.clone();
        executed.fixture_pending.remove("about");
        executed.fixture_executed_pass.insert("about".into());
        executed.fixture_evidence.insert("about".into(), FixtureEvidence {
            tracking_issue: 4163, evidence_type: "test_source".into(),
            evidence_ref: "test.rs".into(), assertions: "Synthetic example".into(),
            browser_evidence: "pending".into(), revision: Some("a".repeat(40)),
            fixture_ref: Some("wrong_test".into()),
        });
        let source = |_: &str| Some("#[test] fn matching_test() {}".to_string());
        let (_, errors) = validate_fixtures(&apps, &executed, source);
        if !errors.iter().any(|e| e.contains("requires revision and fixture_ref")) {
            failures.push("accepted a fixture name absent from the cited test source".into());
        }
        if let Some(evidence) = executed.fixture_evidence.get_mut("about") {
            evidence.fixture_ref = Some("matching_test".into());
        }
        let (_, errors) = validate_fixtures(&apps, &executed, source);
        if !errors.is_empty() {
            failures.push(format!("matching fixture was rejected: {errors:?}"));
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

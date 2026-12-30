//! Suite ownership checks (#4163).
use super::*;

pub(super) fn validate_fixtures<F>(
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
            let complete = evidence.is_some_and(|entry| {
                let revision = entry.revision.as_deref().unwrap_or_default();
                let fixture = entry.fixture_ref.as_deref().unwrap_or_default();
                if revision.len() != 40 || !revision.bytes().all(|ch| ch.is_ascii_hexdigit())
                    || fixture.trim().is_empty()
                {
                    return false;
                }
                if entry.evidence_type == "test_source" {
                    return fixture.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                        && read_source(&entry.evidence_ref).is_some_and(|text| {
                            text.contains(&format!("fn {fixture}("))
                        });
                }
                true
            });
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

pub(super) fn app_decision_state(rows: &[InventoryRow], app: &str) -> String {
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

pub(super) fn validate_contracts(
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

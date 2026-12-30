//! Sorted, public-safe suite ownership report (#4163).
use super::*;

pub(super) fn build_report(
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
        let key = row.key();
        let previous_ids: Vec<_> = manifest.mappings.iter()
            .filter(|(_, replacements)| replacements.contains(&key))
            .map(|(old, _)| old)
            .collect();
        resources.push(json!({
            "previous_ids": previous_ids,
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
        let evidence = manifest.fixture_evidence.get(&app);
        fixture_entries.push(json!({
            "revision": evidence.and_then(|item| item.revision.as_deref()),
            "fixture_ref": evidence.and_then(|item| item.fixture_ref.as_deref()),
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
        "reviewed_mappings": manifest.mappings,
        "dynamic_tiles": resources.iter()
            .filter(|row| row["app_id"] == "store" && row["resource_id"] == "install-popularity-tiles")
            .collect::<Vec<_>>(),
        "resources": resources,
        "apps": app_entries,
        "fixtures": fixture_entries,
    })
}

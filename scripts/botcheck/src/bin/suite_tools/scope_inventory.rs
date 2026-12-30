//! Suite ownership checks (#4163).
use super::*;

pub(super) fn owner_for(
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

pub(super) fn audit_inventory<F>(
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
        if !manifest.baseline.contains_key(old_id) {
            errors.push(format!("{MANIFEST}: mapping source {old_id} is not a reviewed baseline resource"));
        }
        if current.contains_key(old_id) {
            errors.push(format!(
                "{MANIFEST}: mapping source {old_id} is still present in the inventory"
            ));
        }
        for target in targets {
            if let Some((_, actual)) = current.get(target) {
                if manifest.baseline.get(old_id).is_some_and(|state| state == "decided") && actual == "pending" {
                    errors.push(format!("{MANIFEST}: mapped resource {target} lost the classification of {old_id}"));
                }
            } else {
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

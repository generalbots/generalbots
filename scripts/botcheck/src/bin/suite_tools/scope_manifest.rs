//! Suite ownership checks (#4163).
use super::*;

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

pub(super) fn load_manifest(path: &Path) -> Result<Manifest, String> {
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

pub(super) fn load_contracts(path: &Path) -> Result<BTreeMap<String, toml::Value>, String> {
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

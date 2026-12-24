//! Combined green/failing controls for standalone Project XML cases (A04).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::super::support::sha256_hex;
use super::corpus::{get_str, resolve_pinned_input};
use super::package::Delta;
use super::project_xml;

fn load_project_control(
    root: &Path,
    case: &Value,
    key: &str,
) -> Result<(PathBuf, Vec<u8>), String> {
    let id = get_str(case, "id");
    let control = case
        .get("controls")
        .and_then(|value| value.get(key))
        .ok_or_else(|| format!("missing controls.{} for {}", key, id))?;
    let rel = control
        .get("path")
        .and_then(|value| value.as_str())
        .ok_or_else(|| format!("missing controls.{}.path for {}", key, id))?;
    let path = root.join(rel);
    let bytes = fs::read(&path)
        .map_err(|e| format!("cannot read {} control {}: {}", key, path.display(), e))?;
    let expected = get_str(control, "sha256");
    let actual = sha256_hex(&bytes);
    if !expected.is_empty() && expected != actual {
        return Err(format!(
            "{} control hash mismatch for {}: expected {}, actual {}",
            key, id, expected, actual
        ));
    }
    Ok((path, bytes))
}

fn deltas_json(deltas: &[Delta]) -> Value {
    Value::Array(deltas.iter().map(|delta| delta.to_value()).collect())
}

fn diagnostics_text(deltas: &[Delta]) -> String {
    deltas
        .iter()
        .map(|delta| format!("{} [{}]: {}", delta.category, delta.path, delta.message))
        .collect::<Vec<_>>()
        .join(" | ")
}

fn evaluate_project_mutation(patched: &[u8], edited_bytes: &[u8], spec: &Value) -> Value {
    let mutation_id = get_str(spec, "id").to_string();
    let kind = get_str(spec, "kind").to_string();
    let part = get_str(spec, "part").to_string();
    let expected = spec.get("expected_diagnostic").cloned().unwrap_or(Value::Null);
    let expected_category = get_str(&expected, "category").to_string();
    let must_include: Vec<String> = expected
        .get("must_include")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mutated = if kind == "xml_text_replace" {
        project_xml::mutate_text_replace(
            edited_bytes,
            get_str(spec, "from"),
            get_str(spec, "to"),
        )
    } else {
        Err(format!("unsupported-failing-mutation-kind:{}", kind))
    };
    let mut item = Map::new();
    item.insert("id".to_string(), Value::String(mutation_id));
    item.insert("kind".to_string(), Value::String(kind));
    item.insert("part".to_string(), Value::String(part));
    item.insert(
        "expected_category".to_string(),
        Value::String(expected_category.clone()),
    );
    match mutated {
        Ok(bytes) => match project_xml::compare_project_xml_bytes(patched, &bytes) {
            Ok(deltas) => {
                let rejected = !deltas.is_empty();
                let category_ok = deltas
                    .iter()
                    .any(|delta| delta.category == expected_category);
                let diagnostic = diagnostics_text(&deltas);
                let diagnostics_ok = must_include
                    .iter()
                    .all(|needle| diagnostic.contains(needle));
                let passed = rejected && category_ok && diagnostics_ok;
                item.insert("rejected".to_string(), Value::Bool(rejected));
                item.insert("category_ok".to_string(), Value::Bool(category_ok));
                item.insert("diagnostics_ok".to_string(), Value::Bool(diagnostics_ok));
                item.insert("passed".to_string(), Value::Bool(passed));
                item.insert("diagnostic".to_string(), Value::String(diagnostic));
                item.insert("deltas".to_string(), deltas_json(&deltas));
            }
            Err(error) => {
                item.insert("passed".to_string(), Value::Bool(false));
                item.insert(
                    "diagnostic".to_string(),
                    Value::String(format!("comparison-error:{}", error)),
                );
            }
        },
        Err(error) => {
            item.insert("passed".to_string(), Value::Bool(false));
            item.insert("diagnostic".to_string(), Value::String(error));
        }
    }
    Value::Object(item)
}

pub(super) fn run_project_case(
    root: &Path,
    case: &Value,
    cache: Option<&Path>,
) -> Result<Value, String> {
    let id = get_str(case, "id").to_string();
    let format = get_str(case, "format").to_string();
    let resolved = resolve_pinned_input(root, case, cache)?;
    let original_bytes = fs::read(&resolved.path)
        .map_err(|e| format!("cannot read pinned {}: {}", resolved.path.display(), e))?;
    let original_sha = sha256_hex(&original_bytes);
    let (no_edit_path, no_edit_bytes) = load_project_control(root, case, "no_edit")?;
    let no_edit_deltas =
        project_xml::compare_project_xml_bytes(&original_bytes, &no_edit_bytes)?;
    let no_edit_passed = no_edit_deltas.is_empty();
    let (edited_path, edited_bytes) = load_project_control(root, case, "edited")?;
    let edit = case.get("edit").cloned().unwrap_or(Value::Null);
    let patched_bytes = project_xml::apply_allowed_deltas(&original_bytes, &edit)?;
    let edited_deltas =
        project_xml::compare_project_xml_bytes(&patched_bytes, &edited_bytes)?;
    let edited_passed = edited_deltas.is_empty();
    let mutations = case
        .get("combined_controls")
        .and_then(|value| value.get("failing_mutations"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut mutation_reports: Vec<Value> = Vec::new();
    let mut mutations_ok = !mutations.is_empty();
    for spec in &mutations {
        let report = evaluate_project_mutation(&patched_bytes, &edited_bytes, spec);
        if report.get("passed").and_then(Value::as_bool) != Some(true) {
            mutations_ok = false;
        }
        mutation_reports.push(report);
    }
    let green_ok = no_edit_passed && edited_passed;
    let case_ok = green_ok && mutations_ok;
    let mut report = Map::new();
    report.insert("id".to_string(), Value::String(id.clone()));
    report.insert("format".to_string(), Value::String(format));
    report.insert(
        "original_source".to_string(),
        Value::String(resolved.source_kind),
    );
    report.insert("original_sha256".to_string(), Value::String(original_sha));
    let mut no_edit = Map::new();
    no_edit.insert(
        "path".to_string(),
        Value::String(no_edit_path.to_string_lossy().into_owned()),
    );
    no_edit.insert("sha256".to_string(), Value::String(sha256_hex(&no_edit_bytes)));
    no_edit.insert("passed".to_string(), Value::Bool(no_edit_passed));
    no_edit.insert(
        "deltas_count".to_string(),
        Value::Number(serde_json::Number::from(no_edit_deltas.len() as u64)),
    );
    no_edit.insert("deltas".to_string(), deltas_json(&no_edit_deltas));
    report.insert("no_edit_control".to_string(), Value::Object(no_edit));
    let mut edited = Map::new();
    edited.insert(
        "path".to_string(),
        Value::String(edited_path.to_string_lossy().into_owned()),
    );
    edited.insert("sha256".to_string(), Value::String(sha256_hex(&edited_bytes)));
    edited.insert("passed".to_string(), Value::Bool(edited_passed));
    edited.insert(
        "deltas_count".to_string(),
        Value::Number(serde_json::Number::from(edited_deltas.len() as u64)),
    );
    edited.insert("deltas".to_string(), deltas_json(&edited_deltas));
    report.insert("edited_control".to_string(), Value::Object(edited));
    report.insert(
        "failing_mutations".to_string(),
        Value::Array(mutation_reports),
    );
    report.insert("green_control_passed".to_string(), Value::Bool(green_ok));
    report.insert(
        "failing_mutation_passed".to_string(),
        Value::Bool(mutations_ok),
    );
    report.insert("passed".to_string(), Value::Bool(case_ok));
    let mut issue_log = Map::new();
    issue_log.insert("issue".to_string(), Value::Number(4169.into()));
    issue_log.insert("case_id".to_string(), Value::String(id));
    issue_log.insert(
        "status".to_string(),
        Value::String(if case_ok { "pass" } else { "fail" }.to_string()),
    );
    issue_log.insert(
        "green_control".to_string(),
        Value::String(if green_ok { "pass" } else { "fail" }.to_string()),
    );
    issue_log.insert(
        "failing_mutation".to_string(),
        Value::String(if mutations_ok { "pass" } else { "fail" }.to_string()),
    );
    issue_log.insert(
        "evidence".to_string(),
        Value::String("office-fidelity combined-controls project-xml".to_string()),
    );
    report.insert("issue_4169_log".to_string(), Value::Object(issue_log));
    Ok(Value::Object(report))
}

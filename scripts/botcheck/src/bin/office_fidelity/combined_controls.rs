//! Deterministic green/failing combined-case controls (#4246).
//!
//! Each combined fixture must show one green no-edit control, one green edited
//! control using only its manifest allowed delta, and one failing mutation
//! per fixture reporting the exact failing object for issue #4169 logging.

use super::corpus::{
    get_str, read_manifest, resolve_pinned_input, resolve_root, write_json_report,
};
use super::package::{
    apply_allowed_deltas, compare_packages, load_package_bytes, load_package_path,
    structural_counts, Delta,
};
use super::super::support::{sha256_hex, zip_entries, zip_read_entry, zip_stored, ZipBuildEntry};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

fn read_zip_bytes(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let infos = zip_entries(bytes).map_err(|_| "not-a-zip".to_string())?;
    let mut out = Vec::new();
    for info in infos {
        let data = zip_read_entry(bytes, &info)
            .map_err(|_| format!("bad-zip-entry:{}", info.name))?;
        out.push((info.name, data));
    }
    Ok(out)
}

fn rebuild_zip(entries: &[(String, Vec<u8>)]) -> Vec<u8> {
    let built: Vec<ZipBuildEntry> = entries
        .iter()
        .map(|(name, data)| ZipBuildEntry {
            name: name.clone(),
            data: data.clone(),
        })
        .collect();
    zip_stored(&built, 0o644u32 << 16)
}

fn mutate_xml_text_replace(
    bytes: &[u8],
    part: &str,
    from: &str,
    to: &str,
) -> Result<Vec<u8>, String> {
    if from.is_empty() {
        return Err("mutation-empty-from".to_string());
    }
    let mut entries = read_zip_bytes(bytes)?;
    let mut found = false;
    for (name, data) in entries.iter_mut() {
        if name != part {
            continue;
        }
        found = true;
        let text = std::str::from_utf8(data)
            .map_err(|_| format!("mutation-not-utf8:{}", part))?;
        if !text.contains(from) {
            return Err(format!("mutation-token-missing:{}:{}", part, from));
        }
        *data = text.replace(from, to).into_bytes();
    }
    if !found {
        return Err(format!("mutation-part-missing:{}", part));
    }
    Ok(rebuild_zip(&entries))
}

fn diagnostics_text(deltas: &[Delta]) -> String {
    deltas
        .iter()
        .map(|d| format!("{} [{}]: {}", d.category, d.path, d.message))
        .collect::<Vec<_>>()
        .join(" | ")
}

fn load_control_package(
    root: &Path,
    case: &Value,
    key: &str,
    format: &str,
) -> Result<(PathBuf, Vec<u8>, super::package::Package), String> {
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
    let pkg = load_package_bytes(&bytes, format)
        .map_err(|e| format!("unreadable {} control for {}: {}", key, id, e))?;
    Ok((path, bytes, pkg))
}

fn evaluate_failing_mutation(
    format: &str,
    patched: &super::package::Package,
    edited_bytes: &[u8],
    spec: &Value,
) -> Value {
    let mutation_id = get_str(spec, "id").to_string();
    let kind = get_str(spec, "kind").to_string();
    let part = get_str(spec, "part").to_string();
    let expected = spec.get("expected_diagnostic").cloned().unwrap_or(Value::Null);
    let expected_category = get_str(&expected, "category").to_string();
    let must_include: Vec<String> = expected
        .get("must_include")
        .and_then(|value| value.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(|text| text.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let mutated: Result<super::package::Package, String> = if kind == "xml_text_replace" {
        let from = get_str(spec, "from");
        let to = get_str(spec, "to");
        mutate_xml_text_replace(edited_bytes, &part, from, to)
            .and_then(|bytes| load_package_bytes(&bytes, format))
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
        Ok(mutated_pkg) => {
            let counts_before = structural_counts(patched, format);
            let counts_after = structural_counts(&mutated_pkg, format);
            let element_counts_equal = counts_before == counts_after;
            let require_same_counts = spec
                .get("require_same_element_counts")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let same_element_counts_ok = !require_same_counts || element_counts_equal;
            let counts_before_value =
                serde_json::to_value(&counts_before).unwrap_or(Value::Null);
            let counts_after_value =
                serde_json::to_value(&counts_after).unwrap_or(Value::Null);
            match compare_packages(patched, &mutated_pkg) {
                Ok(comparison) => {
                    let rejected = !comparison.passed();
                    let category_ok = comparison
                        .deltas
                        .iter()
                        .any(|delta| delta.category == expected_category);
                    let diagnostic = diagnostics_text(&comparison.deltas);
                    let diagnostics_ok = must_include
                        .iter()
                        .all(|needle| diagnostic.contains(needle));
                    let passed = rejected
                        && category_ok
                        && diagnostics_ok
                        && same_element_counts_ok;
                    item.insert("rejected".to_string(), Value::Bool(rejected));
                    item.insert("category_ok".to_string(), Value::Bool(category_ok));
                    item.insert("diagnostics_ok".to_string(), Value::Bool(diagnostics_ok));
                    item.insert(
                        "require_same_element_counts".to_string(),
                        Value::Bool(require_same_counts),
                    );
                    item.insert(
                        "element_counts_equal".to_string(),
                        Value::Bool(element_counts_equal),
                    );
                    item.insert(
                        "same_element_counts_ok".to_string(),
                        Value::Bool(same_element_counts_ok),
                    );
                    item.insert("element_counts_before".to_string(), counts_before_value);
                    item.insert("element_counts_after".to_string(), counts_after_value);
                    item.insert("passed".to_string(), Value::Bool(passed));
                    item.insert("diagnostic".to_string(), Value::String(diagnostic));
                    item.insert(
                        "deltas".to_string(),
                        Value::Array(
                            comparison
                                .deltas
                                .iter()
                                .map(|delta| delta.to_value())
                                .collect(),
                        ),
                    );
                }
                Err(err) => {
                    item.insert("passed".to_string(), Value::Bool(false));
                    item.insert(
                        "diagnostic".to_string(),
                        Value::String(format!("comparison-error:{}", err)),
                    );
                }
            }
        }
        Err(err) => {
            item.insert("passed".to_string(), Value::Bool(false));
            item.insert("diagnostic".to_string(), Value::String(err));
        }
    }
    Value::Object(item)
}

fn run_combined_case(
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
    let original_pkg = load_package_path(&resolved.path, &format)?;
    let (no_edit_path, no_edit_bytes, no_edit_pkg) =
        load_control_package(root, case, "no_edit", &format)?;
    let no_edit_comparison = compare_packages(&original_pkg, &no_edit_pkg)?;
    let no_edit_passed = no_edit_comparison.passed();
    let (edited_path, edited_bytes, edited_pkg) =
        load_control_package(root, case, "edited", &format)?;
    let mut edit = case.get("edit").cloned().unwrap_or(Value::Null);
    if let (Some(edit), Some(native_expected)) =
        (edit.as_object_mut(), case.get("native_expected"))
    {
        edit.insert("native_expected".to_string(), native_expected.clone());
    }
    let patched = apply_allowed_deltas(&original_pkg, &edit)?;
    let edited_comparison = compare_packages(&patched, &edited_pkg)?;
    let edited_passed = edited_comparison.passed();
    let mutations = case
        .get("combined_controls")
        .and_then(|value| value.get("failing_mutations"))
        .and_then(|value| value.as_array())
        .cloned()
        .unwrap_or_default();
    let mut mutation_reports: Vec<Value> = Vec::new();
    let mut mutations_ok = !mutations.is_empty();
    for spec in &mutations {
        let report = evaluate_failing_mutation(&format, &patched, &edited_bytes, spec);
        if report.get("passed").and_then(|v| v.as_bool()) != Some(true) {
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
    report.insert(
        "original_sha256".to_string(),
        Value::String(original_sha),
    );
    let mut no_edit = Map::new();
    no_edit.insert(
        "path".to_string(),
        Value::String(no_edit_path.to_string_lossy().into_owned()),
    );
    no_edit.insert(
        "sha256".to_string(),
        Value::String(sha256_hex(&no_edit_bytes)),
    );
    no_edit.insert("passed".to_string(), Value::Bool(no_edit_passed));
    no_edit.insert(
        "deltas_count".to_string(),
        Value::Number(serde_json::Number::from(no_edit_comparison.deltas.len() as u64)),
    );
    no_edit.insert("deltas".to_string(), no_edit_comparison.deltas_json());
    report.insert("no_edit_control".to_string(), Value::Object(no_edit));
    let mut edited = Map::new();
    edited.insert(
        "path".to_string(),
        Value::String(edited_path.to_string_lossy().into_owned()),
    );
    edited.insert(
        "sha256".to_string(),
        Value::String(sha256_hex(&edited_bytes)),
    );
    edited.insert("passed".to_string(), Value::Bool(edited_passed));
    edited.insert(
        "deltas_count".to_string(),
        Value::Number(serde_json::Number::from(edited_comparison.deltas.len() as u64)),
    );
    edited.insert("deltas".to_string(), edited_comparison.deltas_json());
    report.insert("edited_control".to_string(), Value::Object(edited));
    report.insert(
        "failing_mutations".to_string(),
        Value::Array(mutation_reports),
    );
    report.insert("green_control_passed".to_string(), Value::Bool(green_ok));
    report.insert("failing_mutation_passed".to_string(), Value::Bool(mutations_ok));
    report.insert("passed".to_string(), Value::Bool(case_ok));
    let mut issue_log = Map::new();
    issue_log.insert("issue".to_string(), Value::Number(4169.into()));
    issue_log.insert("case_id".to_string(), Value::String(id.clone()));
    issue_log.insert(
        "status".to_string(),
        Value::String(if case_ok { "pass" } else { "fail" }.to_string()),
    );
    issue_log.insert("green_control".to_string(), Value::String(if green_ok { "pass" } else { "fail" }.to_string()));
    issue_log.insert(
        "failing_mutation".to_string(),
        Value::String(if mutations_ok { "pass" } else { "fail" }.to_string()),
    );
    issue_log.insert(
        "evidence".to_string(),
        Value::String("office-fidelity combined-controls".to_string()),
    );
    report.insert("issue_4169_log".to_string(), Value::Object(issue_log));
    Ok(Value::Object(report))
}

pub fn run_combined_controls(
    manifest_arg: Option<&Path>,
    root_arg: Option<&Path>,
    cache_arg: Option<&Path>,
    case_filter: Option<&str>,
    json_path: Option<&Path>,
) -> i32 {
    let manifest_path = match manifest_arg {
        Some(path) => path,
        None => {
            eprintln!("error: --manifest is required");
            return 2;
        }
    };
    let root = resolve_root(root_arg, manifest_path);
    let manifest = match read_manifest(manifest_path) {
        Ok(manifest) => manifest,
        Err(err) => {
            eprintln!("error: {}", err);
            return 2;
        }
    };
    let cases = manifest
        .get("cases")
        .and_then(|value| value.as_array())
        .cloned()
        .unwrap_or_default();
    let mut case_reports: Vec<Value> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for case in &cases {
        let role = get_str(case, "role");
        if role != "combined-complex-case" {
            continue;
        }
        let id = get_str(case, "id");
        if let Some(filter) = case_filter {
            if filter != id {
                continue;
            }
        }
        let result = if super::project_xml::is_project_kind(&get_str(case, "format")) {
            super::project_controls::run_project_case(&root, case, cache_arg)
        } else {
            run_combined_case(&root, case, cache_arg)
        };
        match result {
            Ok(report) => case_reports.push(report),
            Err(err) => errors.push(format!("{}: {}", id, err)),
        }
    }
    if case_reports.is_empty() && errors.is_empty() {
        errors.push("no combined complex cases executed".to_string());
    }
    let all_passed = errors.is_empty()
        && !case_reports.is_empty()
        && case_reports
            .iter()
            .all(|case| case.get("passed").and_then(|v| v.as_bool()) == Some(true));
    let mut report = Map::new();
    report.insert(
        "tool".to_string(),
        Value::String("office-fidelity-combined-controls".to_string()),
    );
    report.insert("schema_version".to_string(), Value::Number(1.into()));
    report.insert(
        "revision".to_string(),
        Value::String(get_str(&manifest, "revision").to_string()),
    );
    report.insert("ok".to_string(), Value::Bool(all_passed));
    report.insert("cases".to_string(), Value::Array(case_reports));
    report.insert(
        "errors".to_string(),
        Value::Array(errors.iter().map(|e| Value::String(e.clone())).collect()),
    );
    if let Err(err) = write_json_report(&Value::Object(report), json_path) {
        eprintln!("error: cannot write report: {}", err);
        return 2;
    }
    if all_passed { 0 } else { 1 }
}

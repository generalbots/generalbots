//! Offline corpus provenance, catalog hash and #4169 log audit for #4245.

#[path = "../../../src/bin/office_support/mod.rs"]
mod support;
#[path = "office_certification_audit_support/mod.rs"]
mod audit;

use audit::{ensure, read_json, req, req_array, req_bool, req_str, req_u64};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use support::{sha256_hex, zip_entries, zip_read_entry, ZipEntry};

const COMBINED: [&str; 3] = ["DOCX-AGREEMENT-01", "XLSX-CLOSE-01", "PPTX-BOARD-01"];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn req_obj<'a>(value: &'a Value, label: &str) -> Result<&'a Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{label}: expected object"))
}

fn audit_file(root: &Path, rel: &str, expected: &str) -> Result<(), String> {
    ensure(
        expected.len() == 64 && expected.bytes().all(|b| b.is_ascii_hexdigit()),
        format!("invalid SHA-256 pin for {rel}"),
    )?;
    let path = root.join(rel);
    let bytes = fs::read(&path).map_err(|e| format!("missing pinned file {rel}: {e}"))?;
    let actual = sha256_hex(&bytes);
    ensure(
        actual == expected,
        format!("hash mismatch for {rel}: expected {expected}, actual {actual}"),
    )
}

fn audit_pins(root: &Path, value: &Value, label: &str, errors: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let (Some(Value::String(path)), Some(Value::String(sha))) =
                (map.get("path"), map.get("sha256"))
            {
                if path.starts_with("botsampledocs/")
                    || path.starts_with("bottemplates/")
                    || path.starts_with("bottest/")
                {
                    if let Err(error) = audit_file(root, path, sha) {
                        errors.push(format!("{label}: {error}"));
                    }
                }
            }
            for (key, child) in map {
                audit_pins(root, child, &format!("{label}.{key}"), errors);
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                audit_pins(root, item, &format!("{label}[{index}]"), errors);
            }
        }
        _ => {}
    }
}

fn office_kind(rel: &str) -> Option<&'static str> {
    let lower = rel.to_ascii_lowercase();
    if lower.ends_with(".docx") {
        Some("docx")
    } else if lower.ends_with(".xlsx") {
        Some("xlsx")
    } else if lower.ends_with(".pptx") {
        Some("pptx")
    } else {
        None
    }
}

fn verify_source_and_artifacts(root: &Path, manifest: &Value) -> Result<(), String> {
    let mut pin_errors = Vec::new();
    audit_pins(root, manifest, "manifest", &mut pin_errors);
    ensure(
        pin_errors.is_empty(),
        format!("pinned artifact errors: {}", pin_errors.join("; ")),
    )?;
    for case in req_array(manifest, "cases", "manifest")? {
        let id = req_str(case, "id", "case")?;
        let source = req(case, "source", id)?;
        audit_file(
            root,
            req_str(source, "local_path", id)?,
            req_str(source, "sha256", id)?,
        )
        .map_err(|error| format!("{id}: {error}"))?;
        let artifacts = req(case, "results_artifacts", id)?;
        for key in ["report", "unmodified_output"] {
            let rel = req_str(artifacts, key, id)?;
            ensure(
                root.join(rel).is_file(),
                format!("{id}: missing {key} artifact {rel}"),
            )?;
        }
        match artifacts.get("edited_output") {
            Some(Value::String(rel)) => ensure(
                root.join(rel.as_str()).is_file(),
                format!("{id}: missing edited_output artifact {rel}"),
            )?,
            Some(Value::Null) | None => {}
            Some(other) => return Err(format!("{id}: unexpected edited_output {other}")),
        }
    }
    for control in req_array(manifest, "negative_controls", "manifest")? {
        let id = req_str(control, "id", "negative control")?;
        let source = req(control, "source", id)?;
        match source.get("local_path").and_then(Value::as_str) {
            Some(rel) => {
                let sha = source
                    .get("sha256")
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("{id}: local negative control missing sha256"))?;
                audit_file(root, rel, sha).map_err(|error| format!("{id}: {error}"))?;
            }
            None => ensure(
                source.get("local_path") == Some(&Value::Null),
                format!("{id}: generated negative control must pin null local_path"),
            )?,
        }
    }
    Ok(())
}

fn verify_workday_catalog(root: &Path, manifest: &Value) -> Result<(), String> {
    let fallback = req(manifest, "fallback_language_corpus", "manifest")?;
    let fallback_rev = req_str(fallback, "revision", "fallback")?;
    let archive_rel = req_str(fallback, "local_archive_path", "fallback")?;
    let archive_sha = req_str(fallback, "archive_sha256", "fallback")?;
    let archive_bytes = fs::read(root.join(archive_rel))
        .map_err(|e| format!("cannot read workday archive {archive_rel}: {e}"))?;
    ensure(
        sha256_hex(&archive_bytes) == archive_sha,
        "workday archive SHA-256 mismatch",
    )?;
    let catalog_rel = req_str(fallback, "local_catalog_path", "fallback")?;
    let catalog_sha = req_str(fallback, "catalog_sha256", "fallback")?;
    let catalog_bytes = fs::read(root.join(catalog_rel))
        .map_err(|e| format!("cannot read workday catalog {catalog_rel}: {e}"))?;
    ensure(
        sha256_hex(&catalog_bytes) == catalog_sha,
        "workday catalog SHA-256 mismatch",
    )?;
    let catalog: Value = serde_json::from_slice(&catalog_bytes)
        .map_err(|e| format!("invalid catalog JSON: {e}"))?;
    let catalog_url = req_str(fallback, "catalog_url", "fallback")?;
    let archive_url = req_str(fallback, "archive_url", "fallback")?;
    ensure(
        catalog_url.ends_with("/catalog.json") && catalog_url.contains(fallback_rev),
        "catalog_url must pin the catalog at fallback revision",
    )?;
    ensure(
        archive_url.ends_with("/sample-workdays-10x10.zip") && archive_url.contains(fallback_rev),
        "archive_url must pin the archive at fallback revision",
    )?;

    let entries = zip_entries(&archive_bytes).map_err(|e| format!("archive zip: {e:?}"))?;
    let mut by_name: BTreeMap<String, &ZipEntry> = BTreeMap::new();
    for entry in &entries {
        by_name.insert(entry.name.clone(), entry);
    }
    let templates = req_obj(req(&catalog, "templates", "catalog")?, "catalog.templates")?;
    let mut office_paths = BTreeSet::new();
    let mut counts = [0u64; 3];
    for (group, template) in templates {
        let locales = req_obj(req(template, "locales", group)?, group)?;
        for (locale, files_value) in locales {
            let files = req_obj(files_value, &format!("{group}/{locale}"))?;
            for (role, info) in files {
                let label = format!("{group}/{locale}/{role}");
                let rel = req_str(info, "path", &label)?;
                let expected = req_str(info, "sha256", &label)?;
                let Some(kind) = office_kind(rel) else { continue };
                ensure(
                    office_paths.insert(rel.to_string()),
                    format!("duplicate catalog office path {rel}"),
                )?;
                let zip_name = format!("bottemplates/sample-workday/{rel}");
                let entry = by_name
                    .get(&zip_name)
                    .ok_or_else(|| format!("archive missing catalog member {zip_name}"))?;
                let data = zip_read_entry(&archive_bytes, *entry)
                    .map_err(|e| format!("read {zip_name}: {e:?}"))?;
                let actual = sha256_hex(&data);
                ensure(
                    actual == expected,
                    format!("catalog hash mismatch for {zip_name}: {expected} != {actual}"),
                )?;
                match kind {
                    "docx" => counts[0] += 1,
                    "xlsx" => counts[1] += 1,
                    _ => counts[2] += 1,
                }
            }
        }
    }
    ensure(
        templates.len() == 10,
        format!("expected 10 workday templates, got {}", templates.len()),
    )?;
    ensure(
        office_paths.len() as u64 == req_u64(fallback, "office_entries", "fallback")?,
        "catalog office entry count differs from manifest pin",
    )?;
    for (key, expected) in [
        ("docx_entries", counts[0]),
        ("xlsx_entries", counts[1]),
        ("pptx_entries", counts[2]),
    ] {
        let pinned = req_u64(fallback, key, "fallback")?;
        ensure(
            pinned == expected,
            format!("{key}: manifest says {pinned}, catalog has {expected}"),
        )?;
    }
    ensure(
        counts == [100, 100, 0],
        format!(
            "unexpected workday office mix docx={} xlsx={} pptx={}",
            counts[0], counts[1], counts[2]
        ),
    )?;
    for entry in &entries {
        if office_kind(&entry.name).is_none() {
            continue;
        }
        let rel = match entry.name.strip_prefix("bottemplates/sample-workday/") {
            Some(stripped) => stripped,
            None => entry.name.as_str(),
        };
        ensure(
            office_paths.contains(rel),
            format!("archive has office entry absent from catalog: {rel}"),
        )?;
    }
    Ok(())
}

fn verify_issue_log_and_provenance(root: &Path, manifest: &Value) -> Result<(), String> {
    let log = read_json(&root.join(req_str(manifest, "issue_4169_log", "manifest")?))?;
    ensure(req_u64(&log, "issue", "log")? == 4169, "log issue must be 4169")?;
    let log_cases = req_array(&log, "cases", "log")?;
    let mut seen = BTreeSet::new();
    for case in req_array(manifest, "cases", "manifest")? {
        if req_str(case, "role", "case")? != "combined-complex-case" {
            continue;
        }
        let id = req_str(case, "id", "case")?;
        let log_case = log_cases
            .iter()
            .find(|item| item.get("case_id").and_then(Value::as_str) == Some(id))
            .ok_or_else(|| format!("issue_4169_log missing {id}"))?;
        ensure(seen.insert(id.to_string()), format!("duplicate log case {id}"))?;
        ensure(
            req_str(log_case, "status", id)? == "pass",
            format!("{id}: issue_4169_log status must be pass"),
        )?;
        let controls = req(case, "controls", id)?;
        let green = req(log_case, "green_control", id)?;
        let no_edit_log = req(green, "no_edit_control", id)?;
        let no_edit_ctl = req(controls, "no_edit", id)?;
        ensure(
            req_str(no_edit_log, "path", id)? == req_str(no_edit_ctl, "path", id)?
                && req_str(no_edit_log, "sha256", id)? == req_str(no_edit_ctl, "sha256", id)?,
            format!("{id}: no-edit control log mismatch"),
        )?;
        let edited_log = req(green, "edited_control", id)?;
        let edited_ctl = req(controls, "edited", id)?;
        ensure(
            req_str(edited_log, "path", id)? == req_str(edited_ctl, "path", id)?
                && req_str(edited_log, "sha256", id)? == req_str(edited_ctl, "sha256", id)?,
            format!("{id}: edited control log mismatch"),
        )?;
        let manifest_deltas = req(req(case, "edit", id)?, "allowed_deltas", id)?;
        ensure(
            req(edited_log, "allowed_deltas", id)? == manifest_deltas,
            format!("{id}: edited control allowed_deltas mismatch"),
        )?;
        let mutation = req(log_case, "failing_mutation", id)?;
        let combined_controls = req(case, "combined_controls", id)?;
        let first = req_array(combined_controls, "failing_mutations", id)?
            .first()
            .ok_or_else(|| format!("{id}: missing combined_controls failing mutation"))?;
        ensure(
            req_str(mutation, "id", id)? == req_str(first, "id", id)?,
            format!("{id}: failing mutation id mismatch"),
        )?;
        ensure(
            req_bool(mutation, "rejected", id)? && req_str(mutation, "status", id)? == "pass",
            format!("{id}: failing mutation must be rejected/pass"),
        )?;
        let expected = req(first, "expected_diagnostic", id)?;
        ensure(
            req_str(mutation, "expected_category", id)? == req_str(expected, "category", id)?
                && req(mutation, "must_include", id)? == req(expected, "must_include", id)?,
            format!("{id}: failing mutation diagnostic expectation mismatch"),
        )?;
        let log_renders = req_obj(req(log_case, "renders", id)?, id)?;
        let renders = req_obj(req(controls, "renders", id)?, id)?;
        ensure(
            log_renders.len() == renders.len(),
            format!("{id}: render control set differs between manifest and log"),
        )?;
        for (name, pages_value) in renders {
            let pages = pages_value
                .as_array()
                .ok_or_else(|| format!("{id}: render {name} is not an array"))?;
            let log_pages = req(log_renders, name, id)?
                .as_array()
                .ok_or_else(|| format!("{id}: log render {name} is not an array"))?;
            ensure(
                pages.len() == log_pages.len(),
                format!("{id}: {name} page count mismatch"),
            )?;
            for (page, log_page) in pages.iter().zip(log_pages) {
                ensure(
                    req(page, "path", id)? == req(log_page, "path", id)?
                        && req(page, "sha256", id)? == req(log_page, "sha256", id)?,
                    format!("{id}: {name} render pin mismatch"),
                )?;
            }
        }
        ensure(
            req_str(req(case, "native_expected", id)?, "status", id)?.contains("pending"),
            format!("{id}: native_expected must stay pending"),
        )?;
        let visual = req(case, "visual", id)?;
        ensure(
            req_str(visual, "approval_scope", id)?
                .to_ascii_lowercase()
                .contains("pending"),
            format!("{id}: visual approval_scope must disclose pending native review"),
        )?;
    }
    ensure(
        log_cases.len() == 3 && seen.len() == COMBINED.len(),
        "issue_4169_log must cover all three combined cases",
    )?;
    let log_summary = req(&log, "summary", "log")?;
    ensure(
        req_str(log_summary, "status", "log summary")? == "pass"
            && req_u64(log_summary, "cases_total", "log summary")? == 3,
        "issue_4169_log summary must stay pass for three cases",
    )?;

    let provenance = req(manifest, "provenance", "manifest")?;
    ensure(
        req_bool(provenance, "personal_metadata_stripped", "provenance")?,
        "provenance.personal_metadata_stripped must be true",
    )?;
    let origin = req(provenance, "combined_fixture_origin", "provenance")?;
    ensure(
        req_str(origin, "kind", "origin")? == "deterministic-synthetic-ooxml"
            && !req_bool(origin, "native_desktop_authored", "origin")?
            && req_str(origin, "native_desktop_reopen", "origin")? == "not-run",
        "combined fixture origin must stay synthetic and native-pending",
    )?;
    ensure(
        req_str(provenance, "native_desktop_roundtrip", "provenance")?
            .starts_with("not-run-native-microsoft-office"),
        "native desktop roundtrip provenance must stay not-run",
    )
}

#[test]
fn pinned_artifacts_workday_catalog_log_and_provenance_agree() -> Result<(), String> {
    let root = repo_root();
    let manifest = read_json(&root.join("botsampledocs/manifest.json"))?;
    verify_source_and_artifacts(&root, &manifest)?;
    verify_workday_catalog(&root, &manifest)?;
    verify_issue_log_and_provenance(&root, &manifest)
}

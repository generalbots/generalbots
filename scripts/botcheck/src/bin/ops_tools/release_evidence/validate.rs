//! Structural and cross-asset validation for #4166 release evidence records.

use super::constants::{
    is_hex40, is_release_tag, version_from_tag, CHECKS, RECORD_KEYS, SCHEMA,
};
use super::packaging::Packaging;
use super::record::{
    check_unknown_keys, req_str, run_display, validate_assets, validate_expected_assets, validate_run,
    Outcome, Report, Selection,
};
use serde_json::Value;
use std::collections::BTreeSet;

pub fn validate_record(value: &Value, packaging: &Packaging) -> Report {
    let mut errors: Vec<String> = Vec::new();
    let obj = match value.as_object() {
        Some(obj) => obj,
        None => {
            return Report {
                outcome: Outcome::Invalid,
                errors: vec!["release evidence record must be a JSON object".to_string()],
                lines: Vec::new(),
                verified_claims: Vec::new(),
                asset_lines: Vec::new(),
            };
        }
    };
    check_unknown_keys(obj, &RECORD_KEYS, "record", &mut errors);
    match obj.get("schema").and_then(Value::as_str) {
        Some(value) if value == SCHEMA => {}
        Some(value) => errors.push(format!(
            "record.schema: `{value}` must be `{SCHEMA}`"
        )),
        None => errors.push(format!(
            "record.schema: missing required schema `{SCHEMA}`"
        )),
    }
    match obj.get("sample") {
        Some(Value::Bool(_)) => {}
        _ => errors.push("record.sample: must be a boolean".to_string()),
    }
    let mut channel = String::new();
    match obj.get("channel").and_then(Value::as_str) {
        Some(value) if super::constants::is_channel(value) => channel = value.to_string(),
        Some(value) => errors.push(format!(
            "record.channel: `{value}` is not one of product, mobile, other"
        )),
        None => errors.push("record.channel: missing required field".to_string()),
    }
    let mut release_tag = String::new();
    match obj.get("release_tag").and_then(Value::as_str) {
        Some(value) if is_release_tag(value) => release_tag = value.to_string(),
        Some(value) => errors.push(format!(
            "record.release_tag: `{value}` must look like vMAJOR.MINOR.PATCH[-suffix]"
        )),
        None => errors.push("record.release_tag: missing required field".to_string()),
    }
    let mut source_commit = String::new();
    match obj.get("source_commit").and_then(Value::as_str) {
        Some(value) if is_hex40(value) => source_commit = value.to_string(),
        Some(value) => errors.push(format!(
            "record.source_commit: `{value}` must be 40 lowercase hex characters"
        )),
        None => errors.push("record.source_commit: missing required field".to_string()),
    }
    let _ = req_str(obj, "repository", "record", &mut errors);
    let _ = req_str(obj, "ref", "record", &mut errors);
    let build_run = validate_run(obj.get("build_run"), "record.build_run", &mut errors);
    let verifier_run = match obj.get("verifier_run") {
        Some(Value::Null) => None,
        Some(value) => validate_run(Some(value), "record.verifier_run", &mut errors),
        None => {
            errors.push("record.verifier_run: missing required field".to_string());
            None
        }
    };
    let version = version_from_tag(&release_tag);
    let expected = validate_expected_assets(
        obj.get("expected_assets"),
        &channel,
        &version,
        packaging,
        &mut errors,
    );
    let (assets, mut failed, mut partial) = validate_assets(
        obj.get("assets"),
        &channel,
        &version,
        packaging,
        &expected,
        &mut errors,
    );
    if let Some(run) = &build_run {
        if run.conclusion == "failure" || run.conclusion == "cancelled" {
            failed = true;
        } else if run.conclusion != "success" {
            partial = true;
        }
    }
    let outcome = if !errors.is_empty() {
        Outcome::Invalid
    } else if failed {
        Outcome::Failed
    } else if partial {
        Outcome::Partial
    } else {
        Outcome::Complete
    };
    let mut verified_set: BTreeSet<String> = BTreeSet::new();
    let mut asset_lines: Vec<String> = Vec::new();
    for asset in assets.values() {
        for (check_name, check) in &asset.checks {
            if check.state == "verified" {
                verified_set.insert(check_name.clone());
            }
        }
        let state = |name: &str| {
            asset
                .checks
                .get(name)
                .map(|check| check.state.as_str())
                .unwrap_or("missing")
        };
        asset_lines.push(format!(
            "asset {} produced={} sha256={} checksum={} tested_build={} artifact_signature={} provenance={} sbom={} native_platform_signing={}",
            asset.name,
            asset.produced,
            asset.sha256.as_deref().unwrap_or("null"),
            state("checksum"),
            state("tested_build"),
            state("artifact_signature"),
            state("provenance"),
            state("sbom"),
            state("native_platform_signing")
        ));
    }
    let verified_claims: Vec<String> = CHECKS
        .iter()
        .filter(|name| verified_set.contains(**name))
        .map(|name| name.to_string())
        .collect();
    let expected_names: Vec<String> = expected.keys().cloned().collect();
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!(
        "identity: channel={} release={} commit={} build_run={} verifier_run={}",
        if channel.is_empty() { "invalid" } else { channel.as_str() },
        if release_tag.is_empty() { "invalid" } else { release_tag.as_str() },
        if source_commit.is_empty() { "invalid" } else { source_commit.as_str() },
        run_display(build_run.as_ref()),
        run_display(verifier_run.as_ref())
    ));
    lines.push(format!("expected={}", expected_names.join(",")));
    lines.push(format!(
        "verified_claims={}",
        if verified_claims.is_empty() {
            "none".to_string()
        } else {
            verified_claims.join(",")
        }
    ));
    for line in &asset_lines {
        lines.push(line.clone());
    }
    for error in &errors {
        lines.push(format!("error: {error}"));
    }
    Report {
        outcome,
        errors,
        lines,
        verified_claims,
        asset_lines,
    }
}

pub fn validate_selection(value: &Value, selection: &Selection) -> Vec<String> {
    let mut errors = Vec::new();
    let obj = match value.as_object() {
        Some(obj) => obj,
        None => return vec!["release evidence record must be a JSON object".to_string()],
    };
    let field = |key: &str| obj.get(key).and_then(Value::as_str).unwrap_or("");
    let channel = field("channel");
    if channel != selection.channel.as_str() {
        errors.push(format!(
            "evidence channel `{channel}` cannot transfer to selected channel `{}`",
            selection.channel
        ));
    }
    let release_tag = field("release_tag");
    if release_tag != selection.release_tag.as_str() {
        errors.push(format!(
            "evidence release `{release_tag}` cannot transfer to selected release `{}`",
            selection.release_tag
        ));
    }
    let source_commit = field("source_commit");
    if source_commit != selection.source_commit.as_str() {
        errors.push(format!(
            "evidence commit `{source_commit}` cannot transfer to selected commit `{}`",
            selection.source_commit
        ));
    }
    let build_run_id = obj
        .get("build_run")
        .and_then(Value::as_object)
        .and_then(|run| run.get("run_id"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if build_run_id != selection.build_run_id.as_str() {
        errors.push(format!(
            "evidence build run `{build_run_id}` cannot transfer to selected build run `{}`",
            selection.build_run_id
        ));
    }
    let assets = obj
        .get("assets")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let selected_asset = assets.iter().find(|asset| {
        asset
            .get("name")
            .and_then(Value::as_str)
            .map(|name| name == selection.asset_name.as_str())
            .unwrap_or(false)
    });
    match selected_asset {
        Some(asset) => {
            let produced = asset
                .get("produced")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            if !produced {
                errors.push(format!(
                    "selected asset `{}` was not produced; evidence cannot transfer",
                    selection.asset_name
                ));
            }
            let digest = asset
                .get("sha256")
                .and_then(Value::as_str)
                .unwrap_or("null");
            if digest != selection.asset_sha256.as_str() {
                errors.push(format!(
                    "evidence digest `{digest}` cannot transfer to selected asset digest `{}`",
                    selection.asset_sha256
                ));
            }
        }
        None => errors.push(format!(
            "selected asset `{}` has no evidence entry in this record",
            selection.asset_name
        )),
    }
    errors
}

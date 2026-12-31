//! `officestress` generator CLI, manifest, verify and offline self-test (#2531).

use crate::builders::{build_csv, build_parts, verify_feature_counts, XLSX_SHEET_NAME};
use crate::matrix::{
    resolve_config, resolve_simple, split_features, Config, Raw, DEFAULT_SEED, KINDS, MIN_SIZE_MB,
    MAX_SIZE_MB,
};
use crate::zip::{artifact_payloads, build_archive, sha256_file};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const GENERATOR: &str = "scripts/botcheck/src/bin/officestress_tools/generator.rs";
pub const ACCEPTANCE_SIZES: [i64; 5] = [5, 10, 25, 50, 100];
pub const ACCEPTANCE_KINDS: [&str; 3] = ["docx", "xlsx", "pptx"];

fn case_name(config: &Config) -> String {
    let features = config.features().join("-");
    format!(
        "{}-{}mb-seed{}-{features}.{}",
        config.kind, config.size_mb, config.seed, config.kind
    )
}

pub fn generate(config: &Config, out: &Path) -> Result<Value, String> {
    let target = out.join(case_name(config));
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    let (digest, size) = if config.kind == "csv" {
        let bytes = build_csv(config)?;
        fs::write(&target, &bytes).map_err(|error| format!("{}: {error}", target.display()))?;
        let digest = sha256_file(&target)?;
        let size = fs::metadata(&target)
            .map_err(|error| format!("{}: {error}", target.display()))?
            .len() as i64;
        (digest, size)
    } else {
        let parts = build_parts(config)?;
        let (size, digest) =
            build_archive(&target, &parts, config.target_bytes, config.seed)?;
        (digest, size)
    };
    if size != config.target_bytes {
        return Err(format!(
            "{}: size {size} != target {}",
            target.display(),
            config.target_bytes
        ));
    }
    let payloads = artifact_payloads(&target, &config.kind)?;
    let counts = verify_feature_counts(&payloads, config)?;
    let mut counts_map = Map::new();
    for (feature, count) in counts {
        counts_map.insert(feature, json!(count));
    }
    let file_name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let features: Vec<Value> = config.features().into_iter().map(Value::String).collect();
    Ok(json!({
        "file": file_name,
        "kind": config.kind,
        "size_mb": config.size_mb,
        "size_bytes": size,
        "seed": config.seed,
        "units": config.units,
        "features": features,
        "feature_counts": counts_map,
        "sha256": digest,
    }))
}

pub fn build_manifest(cases: &[Value]) -> String {
    let mut sorted: Vec<Value> = cases.to_vec();
    sorted.sort_by(|a, b| {
        let left = a.get("file").and_then(Value::as_str).unwrap_or("");
        let right = b.get("file").and_then(Value::as_str).unwrap_or("");
        left.cmp(right)
    });
    let document = json!({
        "generated_by": GENERATOR,
        "issue": crate::matrix::ISSUE,
        "synthetic_only": true,
        "compression": "ZIP_STORED",
        "min_size_mb": MIN_SIZE_MB,
        "max_size_mb": MAX_SIZE_MB,
        "acceptance_sizes_mb": ACCEPTANCE_SIZES,
        "cases": sorted,
    });
    let mut text = serde_json::to_string_pretty(&document).unwrap_or_else(|_| "{}".to_string());
    text.push('\n');
    text
}

fn raw_from_value(value: &Value) -> Raw {
    match value {
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                Raw::Int(integer)
            } else {
                Raw::Float(number.as_f64().unwrap_or(0.0))
            }
        }
        Value::String(text) => Raw::Str(text.clone()),
        Value::Bool(flag) => Raw::Bool(*flag),
        _ => Raw::Null,
    }
}

fn load_manifest(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let document: Value =
        serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    let is_object = document.is_object();
    let has_cases = document.get("cases").map(Value::is_array).unwrap_or(false);
    if !is_object || !has_cases {
        return Err(format!(
            "{}: expected an object with a 'cases' list",
            path.display()
        ));
    }
    Ok(document)
}

fn temp_dir(prefix: &str) -> Result<PathBuf, String> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let path = std::env::temp_dir().join(format!("{prefix}{}-{nanos}", std::process::id()));
    fs::create_dir_all(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(path)
}

pub fn verify_manifest(out: &Path) -> Result<i32, String> {
    let manifest = load_manifest(&out.join("manifest.json"))?;
    let cases = manifest
        .get("cases")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let temp = temp_dir("officestress-verify-")?;
    let mut failures: Vec<String> = Vec::new();
    let mut checked: i64 = 0;
    for case in &cases {
        let file_label = case
            .get("file")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string();
        let attempt = (|| -> Result<Value, String> {
            let kind = case
                .get("kind")
                .and_then(Value::as_str)
                .ok_or_else(|| "'kind'".to_string())?;
            let size_mb = case
                .get("size_mb")
                .ok_or_else(|| "'size_mb'".to_string())
                .map(raw_from_value)?;
            let seed = case
                .get("seed")
                .ok_or_else(|| "'seed'".to_string())
                .map(raw_from_value)?;
            let units = case
                .get("units")
                .ok_or_else(|| "'units'".to_string())
                .map(raw_from_value)?;
            let features_value = case
                .get("features")
                .ok_or_else(|| "'features'".to_string())?;
            let features: Vec<String> = features_value
                .as_array()
                .ok_or_else(|| "features must be a list".to_string())?
                .iter()
                .map(|value| {
                    value
                        .as_str()
                        .map(|text| text.to_string())
                        .ok_or_else(|| "feature name must be a string".to_string())
                })
                .collect::<Result<Vec<String>, String>>()?;
            let config = resolve_config(kind, &size_mb, &seed, Some(features.as_slice()), Some(&units))?;
            generate(&config, &temp)
        })();
        match attempt {
            Ok(rebuilt) => {
                checked += 1;
                let digest_matches =
                    rebuilt.get("sha256").and_then(Value::as_str)
                        == case.get("sha256").and_then(Value::as_str);
                if !digest_matches {
                    failures.push(format!("{file_label}: SHA-256 mismatch"));
                }
                let size_matches = rebuilt.get("size_bytes").and_then(Value::as_i64)
                    == case.get("size_bytes").and_then(Value::as_i64);
                if !size_matches {
                    failures.push(format!("{file_label}: size mismatch"));
                }
                if rebuilt.get("feature_counts") != case.get("feature_counts") {
                    failures.push(format!("{file_label}: feature-count mismatch"));
                }
            }
            Err(error) => failures.push(format!("{file_label}: {error}")),
        }
    }
    let _ = fs::remove_dir_all(&temp);
    println!("verify: {checked} case(s) regenerated");
    for failure in &failures {
        eprintln!("  FAIL {failure}");
    }
    Ok(if !failures.is_empty() || checked == 0 { 1 } else { 0 })
}

pub fn self_test() -> i32 {
    let mut checks: i64 = 0;
    let mut failures: Vec<String> = Vec::new();
    let check = |condition: bool, label: String, checks: &mut i64, failures: &mut Vec<String>| {
        *checks += 1;
        if !condition {
            failures.push(label);
        }
    };
    let mut body = || -> Result<(), String> {
        let root = temp_dir("officestress-selftest-")?;
        for kind in KINDS {
            let config = resolve_simple(kind, MIN_SIZE_MB, DEFAULT_SEED, None, Some(64))?;
            let first = generate(&config, &root.join("a"))?;
            let second = generate(&config, &root.join("b"))?;
            let first_sha = first.get("sha256").and_then(Value::as_str).unwrap_or("");
            let second_sha = second.get("sha256").and_then(Value::as_str).unwrap_or("");
            check(
                first_sha == second_sha,
                format!("{kind}: same seed -> identical SHA-256"),
                &mut checks,
                &mut failures,
            );
            let first_file = first.get("file").and_then(Value::as_str).unwrap_or("");
            let second_file = second.get("file").and_then(Value::as_str).unwrap_or("");
            let first_bytes = fs::read(root.join("a").join(first_file))
                .map_err(|error| format!("{kind}: {error}"))?;
            let second_bytes = fs::read(root.join("b").join(second_file))
                .map_err(|error| format!("{kind}: {error}"))?;
            check(
                first_bytes == second_bytes,
                format!("{kind}: same seed -> identical bytes"),
                &mut checks,
                &mut failures,
            );
            check(
                first.get("size_bytes").and_then(Value::as_i64) == Some(config.target_bytes),
                format!("{kind}: target size exact"),
                &mut checks,
                &mut failures,
            );
            if kind == "xlsx" {
                let (names, parts) = crate::zip::zip_names_and_payloads(
                    &root.join("a").join(first_file),
                    true,
                )?;
                let part_text = |name: &str| -> String {
                    parts
                        .iter()
                        .find(|(part, _)| part == name)
                        .map(|(_, payload)| String::from_utf8_lossy(payload).into_owned())
                        .unwrap_or_default()
                };
                let workbook = part_text("xl/workbook.xml");
                let sheet_name = workbook
                    .split("name=\"")
                    .nth(1)
                    .and_then(|rest| rest.split('"').next())
                    .unwrap_or("");
                let valid_sheet_name = !sheet_name.is_empty()
                    && sheet_name == XLSX_SHEET_NAME
                    && sheet_name.chars().count() <= 31
                    && !sheet_name
                        .chars()
                        .any(|ch| matches!(ch, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
                    && !sheet_name.starts_with('\'')
                    && !sheet_name.ends_with('\'');
                check(
                    valid_sheet_name,
                    "xlsx: sheet name follows Excel 31-char rules".to_string(),
                    &mut checks,
                    &mut failures,
                );
                let rels = part_text("xl/_rels/workbook.xml.rels");
                let rel_pairs = [
                    ("/relationships/worksheet", "worksheets/sheet1.xml"),
                    ("/relationships/sharedStrings", "sharedStrings.xml"),
                    ("/relationships/table", "tables/table0.xml"),
                    ("/relationships/comments", "comments1.xml"),
                    ("/relationships/drawing", "drawings/drawing0.xml"),
                    ("/relationships/chart", "charts/chart0.xml"),
                ];
                let rels_ok = rel_pairs.iter().all(|&(kind, target)| {
                    rels.contains(kind) && rels.contains(&format!("Target=\"{target}\""))
                }) && !rels.contains("/relationships/officeDocument");
                check(
                    rels_ok,
                    "xlsx: workbook relationships bind every generated part".to_string(),
                    &mut checks,
                    &mut failures,
                );
                let mut rel_targets_resolve = true;
                for chunk in rels.split("Target=\"").skip(1) {
                    let target = chunk.split('"').next().unwrap_or("");
                    if target.is_empty() || target.contains("://") {
                        continue;
                    }
                    let path = match target.strip_prefix('/') {
                        Some(rest) => rest.to_string(),
                        None => format!("xl/{target}"),
                    };
                    if !names.iter().any(|name| name.as_str() == path.as_str()) {
                        rel_targets_resolve = false;
                    }
                }
                check(
                    rel_targets_resolve,
                    "xlsx: workbook relationship targets exist in package".to_string(),
                    &mut checks,
                    &mut failures,
                );
                let content_types = part_text("[Content_Types].xml");
                let content_types_ok = [
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml",
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml",
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.table+xml",
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.comments+xml",
                    "application/vnd.openxmlformats-officedocument.drawing+xml",
                    "application/vnd.openxmlformats-officedocument.drawingml.chart+xml",
                ]
                .iter()
                .all(|needle| content_types.contains(needle))
                    && content_types.contains("PartName=\"/xl/workbook.xml\"")
                    && content_types
                        .contains("<Default Extension=\"bin\" ContentType=\"application/octet-stream\"/>");
                check(
                    content_types_ok,
                    "xlsx: content types declare generated parts and filler".to_string(),
                    &mut checks,
                    &mut failures,
                );
                check(
                    names.iter().any(|name| name.as_str() == crate::zip::FILLER_MEMBER),
                    "xlsx: filler member retained for exact target size".to_string(),
                    &mut checks,
                    &mut failures,
                );
            }
            let all_positive = first
                .get("feature_counts")
                .and_then(Value::as_object)
                .map(|map| {
                    !map.is_empty()
                        && map
                            .values()
                            .all(|value| value.as_i64().unwrap_or(0) > 0)
                })
                .unwrap_or(false);
            check(
                all_positive,
                format!("{kind}: every selected feature counted"),
                &mut checks,
                &mut failures,
            );
            let other = generate(
                &resolve_simple(kind, MIN_SIZE_MB, DEFAULT_SEED + 1, None, Some(64))?,
                &root.join("c"),
            )?;
            let other_sha = other.get("sha256").and_then(Value::as_str).unwrap_or("");
            check(
                other_sha != first_sha,
                format!("{kind}: different seed -> different SHA-256"),
                &mut checks,
                &mut failures,
            );
        }
        let subset_features = split_features("cells,formulas,shared_strings");
        let subset = resolve_simple("xlsx", 5, DEFAULT_SEED, Some(subset_features.as_slice()), Some(64))?;
        check(
            subset.features() == subset_features,
            "xlsx: feature subset honoured".to_string(),
            &mut checks,
            &mut failures,
        );
        check(
            subset.count("charts") == 0,
            "xlsx: unselected feature count is zero".to_string(),
            &mut checks,
            &mut failures,
        );
        let entry = generate(&subset, &root.join("subset"))?;
        let keys: Vec<String> = entry
            .get("feature_counts")
            .and_then(Value::as_object)
            .map(|map| map.keys().cloned().collect())
            .unwrap_or_default();
        let expected: Vec<String> = ["cells", "formulas", "shared_strings"]
            .iter()
            .map(|name| name.to_string())
            .collect();
        check(
            keys == expected,
            "xlsx: subset manifest counts".to_string(),
            &mut checks,
            &mut failures,
        );
        let bad_values = [
            Raw::Int(MIN_SIZE_MB - 1),
            Raw::Int(MAX_SIZE_MB + 1),
            Raw::Int(0),
            Raw::Int(-1),
            Raw::Float(f64::NAN),
            Raw::Float(f64::INFINITY),
            Raw::Str("25.5".to_string()),
        ];
        for bad in &bad_values {
            let label = format!("policy rejects size {}", bad.repr());
            let rejected =
                resolve_config("docx", bad, &Raw::Int(DEFAULT_SEED as i64), None, None).is_err();
            check(rejected, label, &mut checks, &mut failures);
        }
        for good in [MIN_SIZE_MB, MAX_SIZE_MB, 25] {
            let config = resolve_simple("docx", good, DEFAULT_SEED, None, None)?;
            check(
                config.size_mb == good,
                format!("policy accepts {good} MB"),
                &mut checks,
                &mut failures,
            );
        }
        let unknown = vec!["not_a_feature".to_string()];
        let rejected = resolve_simple("xlsx", 5, DEFAULT_SEED, Some(unknown.as_slice()), None).is_err();
        check(
            rejected,
            "unknown feature rejected".to_string(),
            &mut checks,
            &mut failures,
        );
        let dummy = vec![json!({"file": "z.xlsx", "kind": "xlsx"})];
        let manifest_a = build_manifest(&dummy);
        let manifest_b = build_manifest(&dummy);
        check(
            manifest_a == manifest_b,
            "manifest is deterministic".to_string(),
            &mut checks,
            &mut failures,
        );
        let _ = fs::remove_dir_all(&root);
        Ok(())
    };
    if let Err(error) = body() {
        eprintln!("self-test: unexpected error: {error}");
        return 1;
    }
    println!("self-test: {checks}/{checks} checks passed");
    if !failures.is_empty() {
        for failure in &failures {
            eprintln!("  FAIL {failure}");
        }
        return 1;
    }
    0
}

fn take_arg(
    argv: &[String],
    index: &mut usize,
    inline: Option<&str>,
    error: &str,
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value.to_string());
    }
    *index += 1;
    argv.get(*index)
        .cloned()
        .ok_or_else(|| error.to_string())
}

fn parse_generator_args(argv: &[String]) -> Result<(String, String, Raw, Raw, Option<String>, Option<i64>, bool, bool, bool, bool), String> {
    let mut out = "/tmp/opencode/officestress".to_string();
    let mut kind = "xlsx".to_string();
    let mut size_mb = Raw::Int(25);
    let mut seed = Raw::Int(DEFAULT_SEED as i64);
    let mut features: Option<String> = None;
    let mut units: Option<i64> = None;
    let mut all = false;
    let mut manifest = false;
    let mut verify = false;
    let mut self_test = false;
    let mut index = 0usize;
    while index < argv.len() {
        let arg = &argv[index];
        let (name, inline) = match arg.split_once('=') {
            Some((left, right)) if left.starts_with("--") => (left.to_string(), Some(right.to_string())),
            _ => (arg.clone(), None),
        };
        let inline_ref = inline.as_deref();
        match name.as_str() {
            "--out" => out = take_arg(argv, &mut index, inline_ref, "argument --out: expected one argument")?,
            "--kind" => {
                let value = take_arg(argv, &mut index, inline_ref, "argument --kind: expected one argument")?;
                if !KINDS.contains(&value.as_str()) {
                    return Err(format!(
                        "argument --kind: invalid choice: '{value}' (choose from 'docx', 'xlsx', 'pptx', 'csv', 'ods')"
                    ));
                }
                kind = value;
            }
            "--size-mb" => {
                size_mb = Raw::Str(take_arg(
                    argv,
                    &mut index,
                    inline_ref,
                    "argument --size-mb: expected one argument",
                )?)
            }
            "--seed" => {
                seed = Raw::Str(take_arg(
                    argv,
                    &mut index,
                    inline_ref,
                    "argument --seed: expected one argument",
                )?)
            }
            "--features" => {
                features = Some(take_arg(
                    argv,
                    &mut index,
                    inline_ref,
                    "argument --features: expected one argument",
                )?)
            }
            "--units" => {
                let value =
                    take_arg(argv, &mut index, inline_ref, "argument --units: expected one argument")?;
                let parsed = value
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| format!("argument --units: invalid int value: '{value}'"))?;
                units = Some(parsed);
            }
            "--all" => all = true,
            "--manifest" => manifest = true,
            "--verify" => verify = true,
            "--self-test" => self_test = true,
            other => return Err(format!("unrecognized arguments: {other}")),
        }
        index += 1;
    }
    Ok((out, kind, size_mb, seed, features, units, all, manifest, verify, self_test))
}

pub fn run_cli(argv: &[String]) -> i32 {
    let parsed = match parse_generator_args(argv) {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("usage: officestress-tools officestress [options]");
            eprintln!("error: {error}");
            return 2;
        }
    };
    let (out, kind, size_mb, seed, features, units, all, manifest, verify, do_self_test) = parsed;
    if do_self_test {
        return self::self_test();
    }
    let out_path = PathBuf::from(&out);
    if verify {
        return match verify_manifest(&out_path) {
            Ok(code) => code,
            Err(error) => {
                eprintln!("error: {error}");
                2
            }
        };
    }
    let result = (|| -> Result<(), String> {
        let mut configs: Vec<Config> = Vec::new();
        if all {
            for each_kind in ACCEPTANCE_KINDS {
                for size in ACCEPTANCE_SIZES {
                    configs.push(resolve_config(
                        each_kind,
                        &Raw::Int(size),
                        &seed,
                        None,
                        None,
                    )?);
                }
            }
        } else {
            let feature_list = features.as_deref().map(split_features);
            let units_raw = units.map(Raw::Int);
            configs.push(resolve_config(
                &kind,
                &size_mb,
                &seed,
                feature_list.as_deref(),
                units_raw.as_ref(),
            )?);
        }
        let mut results: Vec<Value> = Vec::new();
        for config in &configs {
            let entry = generate(config, &out_path)?;
            let file = entry.get("file").and_then(Value::as_str).unwrap_or("");
            let size_bytes = entry.get("size_bytes").and_then(Value::as_i64).unwrap_or(0);
            let digest = entry.get("sha256").and_then(Value::as_str).unwrap_or("");
            let short: String = digest.chars().take(12).collect();
            println!("generated {file} ({size_bytes} bytes, sha256={short}...)");
            results.push(entry);
        }
        if manifest {
            let target = out_path.join("manifest.json");
            fs::write(&target, build_manifest(&results))
                .map_err(|error| format!("{}: {error}", target.display()))?;
            println!("wrote {}", target.display());
        }
        Ok(())
    })();
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("error: {error}");
            2
        }
    }
}

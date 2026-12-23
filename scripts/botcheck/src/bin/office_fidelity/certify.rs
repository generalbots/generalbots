//! Manifest verification and executable Office fidelity case harness (#4246).

use super::package::{
    apply_allowed_deltas, compare_packages, load_package_bytes, load_package_path,
    structural_counts, validate_expected_structure, Delta,
};
use super::super::support::{json_pretty, sha256_hex, zip_entries, zip_read_entry, zip_stored, ZipBuildEntry};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
struct ControlOutcome {
    id: String,
    source: String,
    format: String,
    mutation: String,
    expected_category: String,
    rejected: bool,
    category_ok: bool,
    diagnostics_ok: bool,
    deltas: Vec<Delta>,
    diagnostic: String,
}

impl ControlOutcome {
    fn passed(&self) -> bool {
        self.rejected && self.category_ok && self.diagnostics_ok
    }

    fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("id".to_string(), Value::String(self.id.clone()));
        map.insert("source".to_string(), Value::String(self.source.clone()));
        map.insert("format".to_string(), Value::String(self.format.clone()));
        map.insert("mutation".to_string(), Value::String(self.mutation.clone()));
        map.insert(
            "expected_category".to_string(),
            Value::String(self.expected_category.clone()),
        );
        map.insert("rejected".to_string(), Value::Bool(self.rejected));
        map.insert("category_ok".to_string(), Value::Bool(self.category_ok));
        map.insert(
            "diagnostics_ok".to_string(),
            Value::Bool(self.diagnostics_ok),
        );
        map.insert("passed".to_string(), Value::Bool(self.passed()));
        map.insert(
            "diagnostic".to_string(),
            Value::String(self.diagnostic.clone()),
        );
        map.insert(
            "deltas".to_string(),
            Value::Array(self.deltas.iter().map(|d| d.to_value()).collect()),
        );
        Value::Object(map)
    }
}

struct CliOpts {
    manifest: Option<PathBuf>,
    root: Option<PathBuf>,
    original: Option<PathBuf>,
    roundtrip: Option<PathBuf>,
    json_path: Option<PathBuf>,
    md_path: Option<PathBuf>,
    case_filter: Option<String>,
    cache: Option<PathBuf>,
    threshold: f64,
}

impl CliOpts {
    fn new() -> Self {
        Self {
            manifest: None,
            root: None,
            original: None,
            roundtrip: None,
            json_path: None,
            md_path: None,
            case_filter: None,
            cache: None,
            threshold: 1.0,
        }
    }
}

fn usage(command: &str) -> String {
    match command {
        "verify-manifest" => {
            "usage: office-fidelity verify-manifest --manifest PATH [--root DIR] [--json PATH]"
                .to_string()
        }
        "certify" | "check-corpus" => {
            "usage: office-fidelity certify --manifest PATH --original DIR --roundtrip DIR [--threshold F] [--case ID] [--json PATH] [--md PATH]"
                .to_string()
        }
        "negative-controls" => {
            "usage: office-fidelity negative-controls --manifest PATH [--root DIR] [--case ID] [--json PATH]"
                .to_string()
        }
        "prepare-cache" => {
            "usage: office-fidelity prepare-cache --manifest PATH --root DIR --cache DIR [--json PATH]"
                .to_string()
        }
        "combined-controls" => {
            "usage: office-fidelity combined-controls --manifest PATH [--root DIR] [--cache DIR] [--case ID] [--json PATH]"
                .to_string()
        }
        _ => "usage: office-fidelity <compare|self-test|verify-manifest|certify|negative-controls|prepare-cache|combined-controls> [options]"
            .to_string(),
    }
}

fn parse_cli(command: &str, args: &[String]) -> Result<CliOpts, i32> {
    let mut opts = CliOpts::new();
    let mut i = 0usize;
    while i < args.len() {
        let arg = &args[i];
        if arg == "-h" || arg == "--help" {
            println!("{}", usage(command));
            return Err(-1);
        }
        let (flag, inline) = match arg.split_once('=') {
            Some((f, v)) => (f, Some(v.to_string())),
            None => (arg.as_str(), None),
        };
        let takes_value = matches!(
            flag,
            "--manifest"
                | "--root"
                | "--original"
                | "--roundtrip"
                | "--json"
                | "--md"
                | "--case"
                | "--cache"
                | "--threshold"
        );
        if !takes_value {
            eprintln!("error: unrecognized argument: {}", arg);
            eprintln!("{}", usage(command));
            return Err(2);
        }
        let value = match inline {
            Some(v) => {
                i += 1;
                v
            }
            None => {
                if i + 1 >= args.len() {
                    eprintln!("error: argument {}: expected one value", flag);
                    return Err(2);
                }
                let v = args[i + 1].clone();
                i += 2;
                v
            }
        };
        match flag {
            "--manifest" => opts.manifest = Some(PathBuf::from(value)),
            "--root" => opts.root = Some(PathBuf::from(value)),
            "--original" => opts.original = Some(PathBuf::from(value)),
            "--roundtrip" => opts.roundtrip = Some(PathBuf::from(value)),
            "--json" => opts.json_path = Some(PathBuf::from(value)),
            "--md" => opts.md_path = Some(PathBuf::from(value)),
            "--case" => opts.case_filter = Some(value),
            "--cache" => opts.cache = Some(PathBuf::from(value)),
            "--threshold" => match value.parse::<f64>() {
                Ok(v) if (0.0..=1.0).contains(&v) => opts.threshold = v,
                _ => {
                    eprintln!("error: --threshold must be in [0,1]");
                    return Err(2);
                }
            },
            _ => {}
        }
    }
    Ok(opts)
}

pub fn run_cli(command: &str, args: &[String]) -> i32 {
    let opts = match parse_cli(command, args) {
        Ok(o) => o,
        Err(-1) => return 0,
        Err(code) => return code,
    };
    match command {
        "verify-manifest" => run_verify_manifest(&opts),
        "certify" | "check-corpus" => run_certify(&opts),
        "negative-controls" => run_negative_controls(&opts),
        "prepare-cache" => super::corpus::run_prepare_cache(
            opts.manifest.as_deref(),
            opts.root.as_deref(),
            opts.cache.as_deref(),
            opts.json_path.as_deref(),
        ),
        "combined-controls" => super::combined_controls::run_combined_controls(
            opts.manifest.as_deref(),
            opts.root.as_deref(),
            opts.cache.as_deref(),
            opts.case_filter.as_deref(),
            opts.json_path.as_deref(),
        ),
        _ => {
            eprintln!("error: unknown command {}", command);
            2
        }
    }
}

fn write_text(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    fs::write(path, text).map_err(|e| e.to_string())
}

fn emit_report(
    report: &Value,
    json_path: Option<&Path>,
    md_path: Option<&Path>,
    markdown: &str,
) -> Result<(), String> {
    let json_text = format!("{}\n", json_pretty(report));
    if let Some(path) = json_path {
        write_text(path, &json_text)?;
    }
    if let Some(path) = md_path {
        write_text(path, markdown)?;
    }
    if json_path.is_none() && md_path.is_none() {
        print!("{}", json_text);
    } else if json_path.is_some() && md_path.is_some() {
        // Both paths requested; nothing else to stdout.
    } else if json_path.is_none() {
        println!("{}", markdown);
    }
    Ok(())
}

fn read_manifest(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("cannot read manifest {}: {}", path.display(), e))?;
    serde_json::from_str(&text).map_err(|e| format!("invalid manifest JSON {}: {}", path.display(), e))
}

fn default_root(manifest_path: &Path) -> PathBuf {
    let parent = manifest_path.parent().unwrap_or_else(|| Path::new("."));
    if parent.file_name().and_then(|n| n.to_str()) == Some("botsampledocs") {
        parent.parent().unwrap_or_else(|| Path::new(".")).to_path_buf()
    } else {
        PathBuf::from(".")
    }
}

fn resolve_root(opts: &CliOpts, manifest_path: &Path) -> PathBuf {
    match &opts.root {
        Some(root) => root.clone(),
        None => default_root(manifest_path),
    }
}

fn get_str<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

fn verify_one_package(
    root: &Path,
    case: &Value,
    label: &str,
    require_structure: bool,
    cache: Option<&Path>,
) -> Result<(Map<String, Value>, Vec<String>), String> {
    let mut info = Map::new();
    let mut errors: Vec<String> = Vec::new();
    let id = get_str(case, "id").to_string();
    let format = get_str(case, "format").to_string();
    info.insert("id".to_string(), Value::String(id.clone()));
    info.insert("format".to_string(), Value::String(format.clone()));
    if id.is_empty() {
        errors.push(format!("{}: missing case id", label));
    }
    if !matches!(format.as_str(), "docx" | "xlsx" | "pptx")
        && !super::project_xml::is_project_kind(&format)
    {
        errors.push(format!("{}: unsupported format {:?}", label, format));
    }
    let source = case.get("source").cloned().unwrap_or(Value::Null);
    let expected_sha = get_str(&source, "sha256").to_string();
    let resolved = match super::corpus::resolve_pinned_input(root, case, cache) {
        Ok(input) => input,
        Err(err) => {
            errors.push(format!("{}: {}", label, err));
            let status = if err.contains("missing pinned fixture") {
                "missing"
            } else if err.contains("missing source.local_path") {
                "missing-pin"
            } else if err.contains("missing pinned SHA-256") {
                "missing-pin"
            } else {
                "failed"
            };
            info.insert("status".to_string(), Value::String(status.to_string()));
            return Ok((info, errors));
        }
    };
    let path = resolved.path;
    info.insert(
        "path".to_string(),
        Value::String(path.to_string_lossy().into_owned()),
    );
    info.insert(
        "source_kind".to_string(),
        Value::String(resolved.source_kind),
    );
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            errors.push(format!(
                "{}: cannot read {}: {}",
                label,
                path.display(),
                e
            ));
            info.insert("status".to_string(), Value::String("unreadable".to_string()));
            return Ok((info, errors));
        }
    };
    let actual_sha = sha256_hex(&bytes);
    info.insert(
        "sha256".to_string(),
        Value::String(actual_sha.clone()),
    );
    info.insert(
        "expected_sha256".to_string(),
        Value::String(expected_sha.clone()),
    );
    if expected_sha.is_empty() {
        errors.push(format!("{}: missing pinned SHA-256 for {}", label, id));
    } else if expected_sha != actual_sha {
        errors.push(format!(
            "{}: hash mismatch for {}: expected {}, actual {}",
            label, id, expected_sha, actual_sha
        ));
    }
    if let Some(expected_bytes) = source.get("bytes").and_then(|v| v.as_u64()) {
        if expected_bytes as usize != bytes.len() {
            errors.push(format!(
                "{}: byte-length mismatch for {}: expected {}, actual {}",
                label,
                id,
                expected_bytes,
                bytes.len()
            ));
        }
    }
    if super::project_xml::is_project_kind(&format) {
        let snapshot = match super::project_xml::snapshot_from_bytes(&bytes) {
            Ok(snapshot) => snapshot,
            Err(error) => {
                errors.push(format!(
                    "{}: unreadable project XML {}: {}",
                    label, id, error
                ));
                info.insert("status".to_string(), Value::String("unreadable".to_string()));
                return Ok((info, errors));
            }
        };
        info.insert("parts".to_string(), Value::from(1_u64));
        info.insert("relationships".to_string(), Value::from(0_u64));
        info.insert("external_relationships".to_string(), Value::from(0_u64));
        if require_structure {
            if let Some(expected) = case.get("expected_structure") {
                let structure_errors =
                    super::project_xml::validate_expected_structure(&bytes, expected);
                if !structure_errors.is_empty() {
                    for err in &structure_errors {
                        errors.push(format!("{}: {}: {}", label, id, err));
                    }
                    info.insert(
                        "structure_errors".to_string(),
                        Value::Array(
                            structure_errors
                                .iter()
                                .map(|e| Value::String(e.clone()))
                                .collect(),
                        ),
                    );
                }
            } else {
                errors.push(format!("{}: {}: missing expected_structure", label, id));
            }
            let mut count_map = Map::new();
            for (key, value) in &snapshot {
                if let Some(tag) = key.strip_prefix("count.") {
                    if let Ok(count) = value.parse::<i64>() {
                        count_map.insert(tag.to_string(), Value::Number(count.into()));
                    }
                }
            }
            info.insert("counts".to_string(), Value::Object(count_map));
        }
        if errors.is_empty() {
            info.insert("status".to_string(), Value::String("pinned-ok".to_string()));
        } else {
            info.insert("status".to_string(), Value::String("failed".to_string()));
        }
        return Ok((info, errors));
    }
    let pkg = match load_package_bytes(&bytes, &format) {
        Ok(p) => p,
        Err(e) => {
            errors.push(format!("{}: unreadable package {}: {}", label, id, e));
            info.insert("status".to_string(), Value::String("unreadable".to_string()));
            return Ok((info, errors));
        }
    };
    info.insert(
        "parts".to_string(),
        Value::Number(serde_json::Number::from(pkg.entries.len() as u64)),
    );
    info.insert(
        "relationships".to_string(),
        Value::Number(serde_json::Number::from(pkg.relationship_count() as u64)),
    );
    let external_count: usize = pkg
        .rels
        .values()
        .map(|map| map.values().filter(|rel| rel.external).count())
        .sum();
    info.insert(
        "external_relationships".to_string(),
        Value::Number(serde_json::Number::from(external_count as u64)),
    );
    if source
        .get("no_external_relationships")
        .and_then(|v| v.as_bool())
        == Some(true)
        && external_count > 0
    {
        errors.push(format!(
            "{}: {}: source.no_external_relationships=true contradicts {} external relationship(s) in package",
            label, id, external_count
        ));
    }
    if require_structure {
        if let Some(expected) = case.get("expected_structure") {
            let structure_errors = validate_expected_structure(&pkg, &format, expected);
            if !structure_errors.is_empty() {
                for err in &structure_errors {
                    errors.push(format!("{}: {}: {}", label, id, err));
                }
                info.insert(
                    "structure_errors".to_string(),
                    Value::Array(
                        structure_errors
                            .iter()
                            .map(|e| Value::String(e.clone()))
                            .collect(),
                    ),
                );
            }
        } else {
            errors.push(format!("{}: {}: missing expected_structure", label, id));
        }
        let counts = structural_counts(&pkg, &format);
        let mut count_map = Map::new();
        for (key, value) in counts {
            count_map.insert(key, Value::Number(serde_json::Number::from(value)));
        }
        info.insert("counts".to_string(), Value::Object(count_map));
    }
    if errors.is_empty() {
        info.insert("status".to_string(), Value::String("pinned-ok".to_string()));
    } else {
        info.insert("status".to_string(), Value::String("failed".to_string()));
    }
    Ok((info, errors))
}

fn build_verify_report(
    manifest_path: &Path,
    root: &Path,
    cache: Option<&Path>,
    require_corpus_completeness: bool,
) -> Result<Value, String> {
    let manifest = read_manifest(manifest_path)?;
    let mut errors: Vec<String> = Vec::new();
    let mut case_reports: Vec<Value> = Vec::new();
    let schema_version = manifest
        .get("schema_version")
        .and_then(|v| v.as_i64())
        .unwrap_or(-1);
    if schema_version != 1 {
        errors.push(format!(
            "manifest schema_version must be 1, found {}",
            schema_version
        ));
    }
    if get_str(&manifest, "corpus").is_empty() {
        errors.push("manifest corpus name is required".to_string());
    }
    if get_str(&manifest, "revision").is_empty() {
        errors.push("manifest revision is required".to_string());
    }
    let cases = manifest
        .get("cases")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if cases.is_empty() {
        errors.push("manifest cases must contain at least one pinned complex case".to_string());
    }
    let mut case_ids: Vec<String> = Vec::new();
    for case in &cases {
        let id = get_str(case, "id").to_string();
        if !id.is_empty() {
            case_ids.push(id);
        }
    }
    if require_corpus_completeness {
        for required in ["DOCX-AGREEMENT-01", "XLSX-CLOSE-01", "PPTX-BOARD-01"] {
            if !case_ids.iter().any(|id| id == required) {
                errors.push(format!(
                    "cases missing required combined complex case {}",
                    required
                ));
            }
        }
    }
    for (index, case) in cases.iter().enumerate() {
        let label = format!("cases[{}]", index);
        let id = get_str(case, "id").to_string();
        let issues = case
            .get("issues")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        if require_corpus_completeness && issues.is_empty() {
            errors.push(format!("{}: case {} missing issue mapping", label, id));
        }
        let required_checks = case
            .get("required_checks")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        if require_corpus_completeness && required_checks.is_empty() {
            errors.push(format!(
                "{}: case {} missing required_checks mapping",
                label, id
            ));
        }
        for (check_index, check) in required_checks.iter().enumerate() {
            if check.get("issue").and_then(|v| v.as_i64()).is_none() {
                errors.push(format!(
                    "{}: case {} required_checks[{}] missing numeric issue",
                    label, id, check_index
                ));
            }
            if get_str(check, "check").is_empty() {
                errors.push(format!(
                    "{}: case {} required_checks[{}] missing check text",
                    label, id, check_index
                ));
            }
        }
        let target = get_str(case, "target_combined_case");
        if !target.is_empty() && !case_ids.iter().any(|known| known == target) {
            errors.push(format!(
                "{}: target_combined_case {} is not declared in cases",
                id, target
            ));
        }
        if let Some(artifacts) = case.get("results_artifacts") {
            for key in ["report", "matrix"] {
                if let Some(rel) = artifacts.get(key).and_then(|v| v.as_str()) {
                    if !root.join(rel).is_file() {
                        errors.push(format!(
                            "{}: missing results artifact {} for {}",
                            label, rel, id
                        ));
                    }
                } else {
                    errors.push(format!(
                        "{}: results_artifacts.{} missing for {}",
                        label, key, id
                    ));
                }
            }
            if let Some(rel) = artifacts.get("unmodified_output").and_then(|v| v.as_str()) {
                if !root.join(rel).is_file() {
                    errors.push(format!(
                        "{}: missing unmodified output {} for {}",
                        label, rel, id
                    ));
                }
            }
            if let Some(rel) = artifacts.get("edited_output").and_then(|v| v.as_str()) {
                if !root.join(rel).is_file() {
                    errors.push(format!(
                        "{}: missing edited output {} for {}",
                        label, rel, id
                    ));
                }
            }
        }
        match verify_one_package(root, case, &label, true, cache) {
            Ok((mut info, case_errors)) => {
                for err in &case_errors {
                    errors.push(err.clone());
                }
                info.insert(
                    "errors".to_string(),
                    Value::Array(
                        case_errors
                            .iter()
                            .map(|e| Value::String(e.clone()))
                            .collect(),
                    ),
                );
                case_reports.push(Value::Object(info));
            }
            Err(e) => errors.push(e),
        }
    }

    let negative = manifest
        .get("negative_controls")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut negative_reports: Vec<Value> = Vec::new();
    let mut negative_ids: Vec<String> = Vec::new();
    for control in &negative {
        let id = get_str(control, "id").to_string();
        if !id.is_empty() {
            negative_ids.push(id.clone());
        }
        let source = control.get("source").cloned().unwrap_or(Value::Null);
        let local = source.get("local_path").and_then(|v| v.as_str());
        let mut report = Map::new();
        report.insert("id".to_string(), Value::String(id.clone()));
        report.insert(
            "format".to_string(),
            Value::String(get_str(control, "format").to_string()),
        );
        report.insert(
            "has_local_fixture".to_string(),
            Value::Bool(local.is_some()),
        );
        if let Some(local) = local {
            let mut pseudo_map = Map::new();
            pseudo_map.insert("id".to_string(), Value::String(id.clone()));
            pseudo_map.insert("source".to_string(), source.clone());
            let pseudo = Value::Object(pseudo_map);
            match super::corpus::resolve_pinned_input(root, &pseudo, cache) {
                Ok(resolved) => {
                    let bytes = fs::read(&resolved.path).unwrap_or_default();
                    let actual = sha256_hex(&bytes);
                    report.insert(
                        "status".to_string(),
                        Value::String("pinned-ok".to_string()),
                    );
                    report.insert("sha256".to_string(), Value::String(actual));
                    report.insert(
                        "path".to_string(),
                        Value::String(resolved.path.to_string_lossy().into_owned()),
                    );
                    report.insert(
                        "source_kind".to_string(),
                        Value::String(resolved.source_kind),
                    );
                }
                Err(err) => {
                    errors.push(format!(
                        "negative control {}: {} (local_path {})",
                        id, err, local
                    ));
                    report.insert(
                        "status".to_string(),
                        Value::String("missing-or-mismatched".to_string()),
                    );
                }
            }
        } else {
            report.insert(
                "status".to_string(),
                Value::String("external-fallback-pin-recorded".to_string()),
            );
        }
        negative_reports.push(Value::Object(report));
    }
    if require_corpus_completeness {
        for required in [
            "NEG-DOCX-CHANGED-HEADER",
            "NEG-XLSX-WRONG-FORMULA",
            "NEG-XLSX-FOLLOWER-ONLY",
            "NEG-PPTX-SWAPPED-PICTURES",
            "NEG-PPTX-WRONG-OWNER-NOTES",
            "NEG-PPTX-WRONG-OWNER-COMMENTS",
            "NEG-PPTX-LAYOUT-REDIRECT",
            "NEG-XLSX-MISSING-CACHE-RELATION",
            "NEG-XLSX-CHARTSHEET-MISCLASSIFIED",
            "NEG-DOCX-SWAPPED-FOOTER",
            "NEG-DOCX-EXTERNAL-HYPERLINK-TARGET",
        ] {
            if !negative_ids.iter().any(|id| id == required) {
                errors.push(format!(
                    "negative_controls missing required control {}",
                    required
                ));
            }
        }
    }

    let ok = errors.is_empty();
    let mut report = Map::new();
    report.insert(
        "tool".to_string(),
        Value::String("office-fidelity-manifest".to_string()),
    );
    report.insert("schema_version".to_string(), Value::Number(1.into()));
    report.insert(
        "manifest".to_string(),
        Value::String(manifest_path.to_string_lossy().into_owned()),
    );
    report.insert("root".to_string(), Value::String(root.to_string_lossy().into_owned()));
    report.insert("ok".to_string(), Value::Bool(ok));
    report.insert(
        "revision".to_string(),
        Value::String(get_str(&manifest, "revision").to_string()),
    );
    report.insert("cases".to_string(), Value::Array(case_reports));
    report.insert(
        "negative_controls".to_string(),
        Value::Array(negative_reports),
    );
    report.insert(
        "errors".to_string(),
        Value::Array(errors.iter().map(|e| Value::String(e.clone())).collect()),
    );
    Ok(Value::Object(report))
}

fn run_verify_manifest(opts: &CliOpts) -> i32 {
    let manifest_path = match &opts.manifest {
        Some(path) => path,
        None => {
            eprintln!("error: --manifest is required");
            eprintln!("{}", usage("verify-manifest"));
            return 2;
        }
    };
    let root = resolve_root(opts, manifest_path);
    let require_corpus_completeness = read_manifest(manifest_path)
        .ok()
        .and_then(|manifest| {
            manifest
                .get("require_corpus_completeness")
                .and_then(Value::as_bool)
        })
        .unwrap_or(true);
    let report = match build_verify_report(
        manifest_path,
        &root,
        opts.cache.as_deref(),
        require_corpus_completeness,
    ) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {}", e);
            return 2;
        }
    };
    let ok = report.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    let mut md = String::new();
    md.push_str("# Office fidelity corpus manifest verification\n\n");
    md.push_str(&format!("- Result: **{}**\n", if ok { "PASS" } else { "FAIL" }));
    md.push_str(&format!("- Revision: `{}`\n\n", get_str(&report, "revision")));
    let errors = report
        .get("errors")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if !errors.is_empty() {
        md.push_str("## Errors\n\n");
        for error in &errors {
            md.push_str(&format!("- {}\n", error.as_str().unwrap_or("")));
        }
    }
    if let Err(e) = emit_report(&report, opts.json_path.as_deref(), None, &md) {
        eprintln!("error: cannot write report: {}", e);
        return 2;
    }
    if ok {
        0
    } else {
        1
    }
}

fn find_input_path(root: &Path, case: &Value) -> Option<PathBuf> {
    let local = case
        .get("source")
        .and_then(|s| s.get("local_path"))
        .and_then(|v| v.as_str())?;
    let candidate = root.join(local);
    if candidate.is_file() {
        return Some(candidate);
    }
    let base = Path::new(local).file_name()?;
    let flat = root.join(base);
    if flat.is_file() {
        return Some(flat);
    }
    None
}

fn run_certify(opts: &CliOpts) -> i32 {
    let manifest_path = match &opts.manifest {
        Some(path) => path,
        None => {
            eprintln!("error: --manifest is required");
            eprintln!("{}", usage("certify"));
            return 2;
        }
    };
    let original_dir = match &opts.original {
        Some(path) => path,
        None => {
            eprintln!("error: --original is required");
            eprintln!("{}", usage("certify"));
            return 2;
        }
    };
    let roundtrip_dir = match &opts.roundtrip {
        Some(path) => path,
        None => {
            eprintln!("error: --roundtrip is required");
            eprintln!("{}", usage("certify"));
            return 2;
        }
    };
    if !original_dir.is_dir() {
        eprintln!("error: original is not a directory: {}", original_dir.display());
        return 2;
    }
    if !roundtrip_dir.is_dir() {
        eprintln!("error: roundtrip is not a directory: {}", roundtrip_dir.display());
        return 2;
    }
    let manifest = match read_manifest(manifest_path) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("error: {}", e);
            return 2;
        }
    };
    let root = resolve_root(opts, manifest_path);
    let verification = build_verify_report(manifest_path, &root, opts.cache.as_deref(), false);
    let mut errors: Vec<String> = Vec::new();
    if let Ok(v) = &verification {
        if let Some(list) = v.get("errors").and_then(|x| x.as_array()) {
            for err in list {
                errors.push(err.as_str().unwrap_or("").to_string());
            }
        }
    }
    let cases = manifest
        .get("cases")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut case_reports: Vec<Value> = Vec::new();
    let mut executed = 0u64;
    let mut passed_cases = 0u64;
    let mut failed_cases = 0u64;
    let mut missing_cases = 0u64;
    for case in &cases {
        let id = get_str(case, "id");
        if let Some(filter) = &opts.case_filter {
            if filter.as_str() != id {
                continue;
            }
        }
        let format = get_str(case, "format");
        let mut report = Map::new();
        report.insert("id".to_string(), Value::String(id.to_string()));
        report.insert("format".to_string(), Value::String(format.to_string()));
        let original_path = find_input_path(original_dir, case);
        let roundtrip_path = find_input_path(roundtrip_dir, case);
        let (original_path, roundtrip_path) = match (original_path, roundtrip_path) {
            (Some(o), Some(r)) => (o, r),
            (o, r) => {
                missing_cases += 1;
                failed_cases += 1;
                let mut why: Vec<String> = Vec::new();
                if o.is_none() {
                    why.push("original missing".to_string());
                }
                if r.is_none() {
                    why.push("roundtrip/expected output missing".to_string());
                }
                report.insert("status".to_string(), Value::String("missing".to_string()));
                report.insert("passed".to_string(), Value::Bool(false));
                report.insert("error".to_string(), Value::String(why.join("; ")));
                case_reports.push(Value::Object(report));
                continue;
            }
        };
        // Follow the manifest pin on the original input even when a different
        // directory is supplied.
        let expected_sha = case
            .get("source")
            .and_then(|s| s.get("sha256"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let actual_sha = fs::read(&original_path)
            .map(|b| sha256_hex(&b))
            .unwrap_or_default();
        let before = match load_package_path(&original_path, format) {
            Ok(p) => p,
            Err(e) => {
                failed_cases += 1;
                report.insert(
                    "status".to_string(),
                    Value::String("unreadable-original".to_string()),
                );
                report.insert("passed".to_string(), Value::Bool(false));
                report.insert("error".to_string(), Value::String(e));
                case_reports.push(Value::Object(report));
                continue;
            }
        };
        let after = match load_package_path(&roundtrip_path, format) {
            Ok(p) => p,
            Err(e) => {
                failed_cases += 1;
                report.insert(
                    "status".to_string(),
                    Value::String("unreadable-roundtrip".to_string()),
                );
                report.insert("passed".to_string(), Value::Bool(false));
                report.insert("error".to_string(), Value::String(e));
                case_reports.push(Value::Object(report));
                continue;
            }
        };
        executed += 1;
        report.insert(
            "original_sha256".to_string(),
            Value::String(actual_sha.clone()),
        );
        report.insert(
            "roundtrip_sha256".to_string(),
            Value::String(
                fs::read(&roundtrip_path)
                    .map(|b| sha256_hex(&b))
                    .unwrap_or_default(),
            ),
        );
        let mut edit = case.get("edit").cloned().unwrap_or(Value::Null);
        if let (Some(edit), Some(native_expected)) =
            (edit.as_object_mut(), case.get("native_expected"))
        {
            edit.insert("native_expected".to_string(), native_expected.clone());
        }
        let applied = edit
            .get("applied")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let comparison = if applied {
            match apply_allowed_deltas(&before, &edit) {
                Ok(patched) => compare_packages(&patched, &after),
                Err(e) => Err(e),
            }
        } else {
            compare_packages(&before, &after)
        };
        match comparison {
            Ok(cmp) => {
                let semantic_ok = cmp.passed();
                let pin_ok = expected_sha.is_empty() || expected_sha == actual_sha;
                let score = if semantic_ok { 1.0 } else { 0.0 };
                let passed = semantic_ok && pin_ok && score >= opts.threshold;
                if passed {
                    passed_cases += 1;
                } else {
                    failed_cases += 1;
                }
                report.insert(
                    "status".to_string(),
                    Value::String(if passed {
                        "round-trip verified".to_string()
                    } else {
                        "failed".to_string()
                    }),
                );
                report.insert("passed".to_string(), Value::Bool(passed));
                report.insert("semantic_ok".to_string(), Value::Bool(semantic_ok));
                report.insert(
                    "score".to_string(),
                    Value::Number(serde_json::Number::from_f64(score).unwrap()),
                );
                report.insert("deltas".to_string(), cmp.deltas_json());
                report.insert(
                    "deltas_count".to_string(),
                    Value::Number(serde_json::Number::from(cmp.deltas.len() as u64)),
                );
                report.insert(
                    "owner_relationship_target_diff".to_string(),
                    cmp.relationship_diff_json(),
                );
                report.insert(
                    "relationship_edges".to_string(),
                    cmp.relationship_edges_json(),
                );
                report.insert(
                    "object_digests".to_string(),
                    cmp.object_digests_json(),
                );
                if !pin_ok {
                    report.insert(
                        "error".to_string(),
                        Value::String(format!(
                            "original hash mismatch: expected {}, actual {}",
                            expected_sha, actual_sha
                        )),
                    );
                } else if !semantic_ok {
                    report.insert(
                        "error".to_string(),
                        Value::String(format!(
                            "{} semantic delta(s); similarity cannot override data loss",
                            cmp.deltas.len()
                        )),
                    );
                }
            }
            Err(e) => {
                failed_cases += 1;
                report.insert("status".to_string(), Value::String("failed".to_string()));
                report.insert("passed".to_string(), Value::Bool(false));
                report.insert("semantic_ok".to_string(), Value::Bool(false));
                report.insert("error".to_string(), Value::String(e));
            }
        }
        case_reports.push(Value::Object(report));
    }
    let total = case_reports.len() as u64;
    if executed == 0 {
        errors.push("zero cases executed".to_string());
    }
    let ok = errors.is_empty() && total > 0 && failed_cases == 0 && passed_cases == total;
    let mut report = Map::new();
    report.insert(
        "tool".to_string(),
        Value::String("office-fidelity-certification".to_string()),
    );
    report.insert("schema_version".to_string(), Value::Number(1.into()));
    report.insert("manifest_ok".to_string(), Value::Bool(errors.is_empty()));
    report.insert("ok".to_string(), Value::Bool(ok));
    let mut summary = Map::new();
    summary.insert(
        "cases_total".to_string(),
        Value::Number(serde_json::Number::from(total)),
    );
    summary.insert(
        "cases_executed".to_string(),
        Value::Number(serde_json::Number::from(executed)),
    );
    summary.insert(
        "cases_passed".to_string(),
        Value::Number(serde_json::Number::from(passed_cases)),
    );
    summary.insert(
        "cases_failed".to_string(),
        Value::Number(serde_json::Number::from(failed_cases)),
    );
    summary.insert(
        "cases_missing".to_string(),
        Value::Number(serde_json::Number::from(missing_cases)),
    );
    summary.insert("passed".to_string(), Value::Bool(ok));
    report.insert("summary".to_string(), Value::Object(summary));
    report.insert("cases".to_string(), Value::Array(case_reports));
    report.insert(
        "errors".to_string(),
        Value::Array(errors.iter().map(|e| Value::String(e.clone())).collect()),
    );
    let report_value = Value::Object(report);
    let mut md = String::new();
    md.push_str("# Office fidelity certification\n\n");
    md.push_str(&format!("- Result: **{}**\n", if ok { "PASS" } else { "FAIL" }));
    md.push_str(&format!(
        "- Executed: {} / {}\n\n",
        executed, total
    ));
    md.push_str("| Case | Format | Status | Deltas | Error |\n| --- | --- | --- | ---: | --- |\n");
    if let Some(arr) = report_value.get("cases").and_then(|v| v.as_array()) {
        for item in arr {
            md.push_str(&format!(
                "| {} | {} | {} | {} | {} |\n",
                get_str(item, "id"),
                get_str(item, "format"),
                get_str(item, "status"),
                item.get("deltas_count").and_then(|v| v.as_u64()).unwrap_or(0),
                get_str(item, "error")
            ));
        }
    }
    for case in report_value.get("cases").and_then(|v| v.as_array()).cloned().unwrap_or_default() {
        if let Some(deltas) = case.get("deltas").and_then(|v| v.as_array()) {
            for delta in deltas {
                md.push_str(&format!(
                    "\n- `{}`: {}: {}\n",
                    get_str(&case, "id"),
                    get_str(delta, "category"),
                    get_str(delta, "message")
                ));
            }
        }
    }
    if let Err(e) = emit_report(
        &report_value,
        opts.json_path.as_deref(),
        opts.md_path.as_deref(),
        &md,
    ) {
        eprintln!("error: cannot write report: {}", e);
        return 2;
    }
    if ok {
        0
    } else {
        1
    }
}

// ---------------------------------------------------------------------------
// Negative controls and harmless packaging controls
// ---------------------------------------------------------------------------

fn bytes_entries(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let built: Vec<ZipBuildEntry> = entries
        .iter()
        .map(|(name, data)| ZipBuildEntry {
            name: (*name).to_string(),
            data: data.clone(),
        })
        .collect();
    zip_stored(&built, 0o644u32 << 16)
}

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
const S_NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const P_NS: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";

fn content_types() -> String {
    format!("<Types xmlns=\"{}\"/>", CT_NS)
}

fn rels_xml(rels: &[(&str, &str, &str)]) -> String {
    let mut body = String::new();
    for (id, rel_type, target) in rels {
        body.push_str(&format!(
            "<Relationship Id=\"{}\" Type=\"{}\" Target=\"{}\"/>",
            id, rel_type, target
        ));
    }
    format!("<Relationships xmlns=\"{}\">{}</Relationships>", PKG_REL_NS, body)
}

fn docx_parts(header_text: &str, prefix: &str, rel_id: &str) -> Vec<(String, Vec<u8>)> {
    let header_rel_type = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/header"
    );
    let office_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
    );
    let rel_prefix = "r";
    let document = format!(
        "<{p}:document xmlns:{p}=\"{w}\" xmlns:{r}=\"{rns}\"><{p}:body><{p}:p><{p}:r><{p}:t>Body stays intact</{p}:t></{p}:r></{p}:p><{p}:sectPr><{p}:headerReference {p}:type=\"default\" {r}:id=\"{rid}\"/></{p}:sectPr></{p}:body></{p}:document>",
        p = prefix,
        r = rel_prefix,
        w = W_NS,
        rns = R_NS,
        rid = rel_id
    );
    let header = format!(
        "<{p}:hdr xmlns:{p}=\"{w}\"><{p}:p><{p}:r><{p}:t>{text}</{p}:t></{p}:r></{p}:p></{p}:hdr>",
        p = prefix,
        w = W_NS,
        text = header_text
    );
    vec![
        ("[Content_Types].xml".to_string(), content_types().into_bytes()),
        (
            "_rels/.rels".to_string(),
            rels_xml(&[("rId1", office_rel.as_str(), "word/document.xml")]).into_bytes(),
        ),
        ("word/document.xml".to_string(), document.into_bytes()),
        (
            "word/_rels/document.xml.rels".to_string(),
            rels_xml(&[(rel_id, header_rel_type.as_str(), "header1.xml")]).into_bytes(),
        ),
        ("word/header1.xml".to_string(), header.into_bytes()),
    ]
}

fn docx_bytes(header_text: &str, prefix: &str, rel_id: &str) -> Vec<u8> {
    let entries = docx_parts(header_text, prefix, rel_id);
    let borrowed: Vec<(&str, Vec<u8>)> = entries
        .iter()
        .map(|(name, data)| (name.as_str(), data.clone()))
        .collect();
    bytes_entries(&borrowed)
}

fn xlsx_bytes(formula: &str, cached: &str) -> Vec<u8> {
    let office_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
    );
    let worksheet_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet"
    );
    let workbook = format!(
        "<workbook xmlns=\"{s}\" xmlns:r=\"{r}\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
        s = S_NS,
        r = R_NS
    );
    let sheet = format!(
        "<worksheet xmlns=\"{s}\"><sheetData><row r=\"7\"><c r=\"D7\"><v>24</v></c><c r=\"E7\"><v>24</v></c><c r=\"F7\"><f>{f}</f><v>{v}</v></c></row></sheetData></worksheet>",
        s = S_NS,
        f = formula,
        v = cached
    );
    let entries = vec![
        ("[Content_Types].xml".to_string(), content_types().into_bytes()),
        (
            "_rels/.rels".to_string(),
            rels_xml(&[("rId1", office_rel.as_str(), "xl/workbook.xml")]).into_bytes(),
        ),
        ("xl/workbook.xml".to_string(), workbook.into_bytes()),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            rels_xml(&[("rId1", worksheet_rel.as_str(), "worksheets/sheet1.xml")]).into_bytes(),
        ),
        ("xl/worksheets/sheet1.xml".to_string(), sheet.into_bytes()),
    ];
    let borrowed: Vec<(&str, Vec<u8>)> = entries
        .iter()
        .map(|(name, data)| (name.as_str(), data.clone()))
        .collect();
    bytes_entries(&borrowed)
}

/// Synthetic shared-formula master+follower workbook for #4253's invalid
/// follower-only control: `master_present=false` removes D5's `<f>` while
/// leaving the expressionless E5 follower (`t="shared" si="0"`).
fn xlsx_shared_bytes(master_present: bool) -> Vec<u8> {
    let office_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
    );
    let worksheet_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet"
    );
    let workbook = format!(
        "<workbook xmlns=\"{s}\" xmlns:r=\"{r}\"><sheets><sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
        s = S_NS,
        r = R_NS
    );
    let d5 = if master_present {
        r#"<c r="D5"><f t="shared" si="0" ref="D5:E5">SUM(D2:D4)</f><v>15</v></c>"#
    } else {
        r#"<c r="D5"><v>15</v></c>"#
    };
    let sheet = format!(
        concat!(
            "<worksheet xmlns=\"{s}\"><sheetData>",
            "<row r=\"2\"><c r=\"D2\"><v>2</v></c></row>",
            "<row r=\"3\"><c r=\"D3\"><v>5</v></c></row>",
            "<row r=\"4\"><c r=\"D4\"><v>8</v></c></row>",
            "<row r=\"5\">{d5}<c r=\"E5\"><f t=\"shared\" si=\"0\"/><v>18</v></c></row>",
            "</sheetData></worksheet>"
        ),
        s = S_NS,
        d5 = d5
    );
    let entries = vec![
        ("[Content_Types].xml".to_string(), content_types().into_bytes()),
        (
            "_rels/.rels".to_string(),
            rels_xml(&[("rId1", office_rel.as_str(), "xl/workbook.xml")]).into_bytes(),
        ),
        ("xl/workbook.xml".to_string(), workbook.into_bytes()),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            rels_xml(&[("rId1", worksheet_rel.as_str(), "worksheets/sheet1.xml")]).into_bytes(),
        ),
        ("xl/worksheets/sheet1.xml".to_string(), sheet.into_bytes()),
    ];
    let borrowed: Vec<(&str, Vec<u8>)> = entries
        .iter()
        .map(|(name, data)| (name.as_str(), data.clone()))
        .collect();
    bytes_entries(&borrowed)
}

fn pivot_chart_xlsx_bytes(missing_cache: bool, misclassify_chart: bool) -> Vec<u8> {
    let office_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
    );
    let worksheet_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet"
    );
    let chart_rel_type = if misclassify_chart {
        worksheet_rel.clone()
    } else {
        format!("http://schemas.openxmlformats.org/officeDocument/2006/relationships/chartsheet")
    };
    let pivot_cache_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotCacheDefinition"
    );
    let pivot_table_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotTable"
    );
    let pivot_records_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotCacheRecords"
    );
    let drawing_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing"
    );
    let chart_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart"
    );
    let pivot_caches = if missing_cache {
        String::new()
    } else {
        r#"<pivotCaches><pivotCache cacheId="0" r:id="rId3"/></pivotCaches>"#.to_string()
    };
    let workbook = format!(
        concat!(
            "<workbook xmlns=\"{s}\" xmlns:r=\"{r}\"><sheets>",
            "<sheet name=\"Sheet1\" sheetId=\"1\" r:id=\"rId1\"/>",
            "<sheet name=\"Chart2\" sheetId=\"2\" r:id=\"rId2\"/>",
            "</sheets>{caches}</workbook>"
        ),
        s = S_NS,
        r = R_NS,
        caches = pivot_caches
    );
    let mut workbook_rels = vec![
        ("rId1".to_string(), worksheet_rel.clone(), "worksheets/sheet1.xml".to_string()),
        ("rId2".to_string(), chart_rel_type, "chartsheets/sheet1.xml".to_string()),
    ];
    if !missing_cache {
        workbook_rels.push((
            "rId3".to_string(),
            pivot_cache_rel,
            "pivotCache/pivotCacheDefinition1.xml".to_string(),
        ));
    }
    let workbook_rels_refs: Vec<(&str, &str, &str)> = workbook_rels
        .iter()
        .map(|(id, kind, target)| (id.as_str(), kind.as_str(), target.as_str()))
        .collect();
    let chart_sheet_rel = rels_xml(&[("rId1", drawing_rel.as_str(), "../drawings/drawing1.xml")]);
    let drawing = concat!(
        "<xdr:wsDr xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\" ",
        "xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:r=\"",
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships\">",
        "<xdr:absoluteAnchor><xdr:pos x=\"0\" y=\"0\"/><xdr:ext cx=\"0\" cy=\"0\"/>",
        "<c:chart r:id=\"rId1\"/><xdr:clientData/></xdr:absoluteAnchor></xdr:wsDr>"
    );
    let entries = vec![
        ("[Content_Types].xml".to_string(), content_types().into_bytes()),
        (
            "_rels/.rels".to_string(),
            rels_xml(&[("rId1", office_rel.as_str(), "xl/workbook.xml")]).into_bytes(),
        ),
        ("xl/workbook.xml".to_string(), workbook.into_bytes()),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            rels_xml(&workbook_rels_refs).into_bytes(),
        ),
        (
            "xl/worksheets/sheet1.xml".to_string(),
            format!("<worksheet xmlns=\"{}\"><sheetData/></worksheet>", S_NS).into_bytes(),
        ),
        (
            "xl/worksheets/_rels/sheet1.xml.rels".to_string(),
            rels_xml(&[("rId1", pivot_table_rel.as_str(), "../pivotTables/pivotTable1.xml")])
                .into_bytes(),
        ),
        (
            "xl/pivotTables/pivotTable1.xml".to_string(),
            format!(
                "<pivotTableDefinition xmlns=\"{}\" name=\"PivotTable1\" cacheId=\"0\"><location ref=\"A3:B5\"/></pivotTableDefinition>",
                S_NS
            )
            .into_bytes(),
        ),
        (
            "xl/pivotCache/pivotCacheDefinition1.xml".to_string(),
            format!(
                concat!(
                    "<pivotCacheDefinition xmlns=\"{}\">",
                    "<cacheSource type=\"worksheet\"><worksheetSource ref=\"A1:D13\" sheet=\"Sheet1\"/></cacheSource>",
                    "<cacheFields count=\"1\"><cacheField name=\"Category\"/></cacheFields>",
                    "</pivotCacheDefinition>"
                ),
                S_NS
            )
            .into_bytes(),
        ),
        (
            "xl/pivotCache/_rels/pivotCacheDefinition1.xml.rels".to_string(),
            rels_xml(&[("rId1", pivot_records_rel.as_str(), "pivotCacheRecords1.xml")])
                .into_bytes(),
        ),
        (
            "xl/pivotCache/pivotCacheRecords1.xml".to_string(),
            format!("<pivotCacheRecords xmlns=\"{}\" count=\"0\"/>", S_NS).into_bytes(),
        ),
        (
            "xl/chartsheets/sheet1.xml".to_string(),
            format!(
                "<chartsheet xmlns=\"{}\" xmlns:r=\"{}\"><drawing r:id=\"rId1\"/></chartsheet>",
                S_NS, R_NS
            )
            .into_bytes(),
        ),
        (
            "xl/chartsheets/_rels/sheet1.xml.rels".to_string(),
            chart_sheet_rel.into_bytes(),
        ),
        ("xl/drawings/drawing1.xml".to_string(), drawing.as_bytes().to_vec()),
        (
            "xl/drawings/_rels/drawing1.xml.rels".to_string(),
            rels_xml(&[("rId1", chart_rel.as_str(), "../charts/chart1.xml")]).into_bytes(),
        ),
        (
            "xl/charts/chart1.xml".to_string(),
            "<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\"/>"
                .as_bytes()
                .to_vec(),
        ),
    ];
    let borrowed: Vec<(&str, Vec<u8>)> = entries
        .iter()
        .map(|(name, data)| (name.as_str(), data.clone()))
        .collect();
    bytes_entries(&borrowed)
}

fn pptx_bytes(swap: bool) -> Vec<u8> {
    let office_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument"
    );
    let slide_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide"
    );
    let layout_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout"
    );
    let image_rel = format!(
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image"
    );
    let presentation = format!(
        "<p:presentation xmlns:p=\"{p}\" xmlns:r=\"{r}\"><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>",
        p = P_NS,
        r = R_NS
    );
    let slide = format!(
        concat!(
            "<p:sld xmlns:p=\"{p}\" xmlns:a=\"{a}\" xmlns:r=\"{r}\"><p:cSld><p:spTree>",
            "<p:pic><p:nvPicPr><p:cNvPr id=\"6\" name=\"Picture 5\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId2\"/></p:blipFill><p:spPr/></p:pic>",
            "<p:pic><p:nvPicPr><p:cNvPr id=\"10\" name=\"Picture 9\"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"rId3\"/></p:blipFill><p:spPr/></p:pic>",
            "</p:spTree></p:cSld></p:sld>"
        ),
        p = P_NS,
        a = A_NS,
        r = R_NS
    );
    let (target_a, target_b) = if swap {
        ("../media/image2.jpg", "../media/image5.jpg")
    } else {
        ("../media/image5.jpg", "../media/image2.jpg")
    };
    let entries = vec![
        ("[Content_Types].xml".to_string(), content_types().into_bytes()),
        (
            "_rels/.rels".to_string(),
            rels_xml(&[("rId1", office_rel.as_str(), "ppt/presentation.xml")]).into_bytes(),
        ),
        ("ppt/presentation.xml".to_string(), presentation.into_bytes()),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            rels_xml(&[("rId1", slide_rel.as_str(), "slides/slide6.xml")]).into_bytes(),
        ),
        ("ppt/slides/slide6.xml".to_string(), slide.into_bytes()),
        (
            "ppt/slides/_rels/slide6.xml.rels".to_string(),
            rels_xml(&[
                ("rId1", layout_rel.as_str(), "../slideLayouts/slideLayout7.xml"),
                ("rId2", image_rel.as_str(), target_a),
                ("rId3", image_rel.as_str(), target_b),
            ])
            .into_bytes(),
        ),
        (
            "ppt/slideLayouts/slideLayout7.xml".to_string(),
            format!("<p:sldLayout xmlns:p=\"{}\"/>", P_NS).into_bytes(),
        ),
        (
            "ppt/media/image5.jpg".to_string(),
            b"image-five-bytes-synthetic".to_vec(),
        ),
        (
            "ppt/media/image2.jpg".to_string(),
            b"image-two-bytes-synthetic".to_vec(),
        ),
    ];
    let borrowed: Vec<(&str, Vec<u8>)> = entries
        .iter()
        .map(|(name, data)| (name.as_str(), data.clone()))
        .collect();
    bytes_entries(&borrowed)
}

fn pptx_owner_bytes(swap_notes: bool, swap_comments: bool) -> Vec<u8> {
    let office_rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
    let slide_rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
    let layout_rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout";
    let image_rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
    let notes_rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide";
    let comments_rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";
    let authors_rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/commentAuthors";
    let presentation = format!(
        "<p:presentation xmlns:p=\"{p}\" xmlns:r=\"{r}\"><p:sldIdLst>\
         <p:sldId id=\"256\" r:id=\"rId1\"/><p:sldId id=\"257\" r:id=\"rId2\"/></p:sldIdLst></p:presentation>",
        p = P_NS,
        r = R_NS
    );
    let slide = format!(
        "<p:sld xmlns:p=\"{p}\" xmlns:a=\"{a}\" xmlns:r=\"{r}\"><p:cSld><p:spTree>\
         <p:sp><p:txBody><a:p><a:r><a:t>Review</a:t></a:r></a:p></p:txBody></p:sp>\
         </p:spTree></p:cSld></p:sld>",
        p = P_NS,
        a = A_NS,
        r = R_NS
    );
    let notes = |text: &str| {
        format!(
            "<p:notes xmlns:p=\"{p}\" xmlns:a=\"{a}\"><p:cSld><p:spTree>\
             <p:sp><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>\
             </p:spTree></p:cSld></p:notes>",
            p = P_NS,
            a = A_NS
        )
    };
    let comment = |author_id: &str, text: &str| {
        format!(
            "<p:cmLst xmlns:p=\"{p}\"><p:cm authorId=\"{author_id}\" dt=\"2026-01-01T00:00:00.000\" idx=\"1\">\
             <p:pos x=\"10\" y=\"10\"/><p:text>{text}</p:text></p:cm></p:cmLst>",
            p = P_NS
        )
    };
    let authors = format!(
        "<p:cmAuthorLst xmlns:p=\"{p}\">\
         <p:cmAuthor id=\"0\" name=\"Alice\" initials=\"A\"/>\
         <p:cmAuthor id=\"1\" name=\"Bob\" initials=\"B\"/></p:cmAuthorLst>",
        p = P_NS
    );
    let (notes1, notes2) = if swap_notes {
        ("../notesSlides/notesSlide2.xml", "../notesSlides/notesSlide1.xml")
    } else {
        ("../notesSlides/notesSlide1.xml", "../notesSlides/notesSlide2.xml")
    };
    let (comments1, comments2) = if swap_comments {
        ("../comments/comment2.xml", "../comments/comment1.xml")
    } else {
        ("../comments/comment1.xml", "../comments/comment2.xml")
    };
    let slide1_rels = rels_xml(&[
        ("rId1", layout_rel, "../slideLayouts/slideLayout1.xml"),
        ("rId2", notes_rel, notes1),
        ("rId3", image_rel, "../media/imageA.png"),
        ("rId4", comments_rel, comments1),
    ]);
    let slide2_rels = rels_xml(&[
        ("rId1", layout_rel, "../slideLayouts/slideLayout1.xml"),
        ("rId2", notes_rel, notes2),
        ("rId3", image_rel, "../media/imageB.png"),
        ("rId4", comments_rel, comments2),
    ]);
    let entries = vec![
        ("[Content_Types].xml".to_string(), content_types().into_bytes()),
        (
            "_rels/.rels".to_string(),
            rels_xml(&[("rId1", office_rel, "ppt/presentation.xml")]).into_bytes(),
        ),
        ("ppt/presentation.xml".to_string(), presentation.into_bytes()),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            rels_xml(&[
                ("rId1", slide_rel, "slides/slide1.xml"),
                ("rId2", slide_rel, "slides/slide2.xml"),
                ("rId3", authors_rel, "commentAuthors.xml"),
            ])
            .into_bytes(),
        ),
        ("ppt/slides/slide1.xml".to_string(), slide.clone().into_bytes()),
        ("ppt/slides/slide2.xml".to_string(), slide.into_bytes()),
        (
            "ppt/slides/_rels/slide1.xml.rels".to_string(),
            slide1_rels.into_bytes(),
        ),
        (
            "ppt/slides/_rels/slide2.xml.rels".to_string(),
            slide2_rels.into_bytes(),
        ),
        (
            "ppt/notesSlides/notesSlide1.xml".to_string(),
            notes("A-only").into_bytes(),
        ),
        (
            "ppt/notesSlides/notesSlide2.xml".to_string(),
            notes("B-only").into_bytes(),
        ),
        (
            "ppt/comments/comment1.xml".to_string(),
            comment("0", "A comment").into_bytes(),
        ),
        (
            "ppt/comments/comment2.xml".to_string(),
            comment("1", "B comment").into_bytes(),
        ),
        ("ppt/commentAuthors.xml".to_string(), authors.into_bytes()),
        (
            "ppt/slideLayouts/slideLayout1.xml".to_string(),
            format!("<p:sldLayout xmlns:p=\"{P_NS}\"/>").into_bytes(),
        ),
        (
            "ppt/media/imageA.png".to_string(),
            b"image-a-bytes-synthetic".to_vec(),
        ),
        (
            "ppt/media/imageB.png".to_string(),
            b"image-b-bytes-synthetic".to_vec(),
        ),
    ];
    let borrowed: Vec<(&str, Vec<u8>)> = entries
        .iter()
        .map(|(name, data)| (name.as_str(), data.clone()))
        .collect();
    bytes_entries(&borrowed)
}

/// Synthetic two-master deck whose two layouts share the display name
/// "Title Only". Redirecting slide1 to the layout on the other master keeps
/// the slide XML, text and object counts identical; only the relationship
/// chain changes (#4247/#4263).
fn pptx_layout_redirect_bytes(redirect: bool) -> Vec<u8> {
    let office_rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";
    let slide_rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
    let master_rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster";
    let layout_rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout";
    let theme_rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
    let presentation = format!(
        "<p:presentation xmlns:p=\"{p}\" xmlns:r=\"{r}\"><p:sldMasterIdLst>\
         <p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/>\
         <p:sldMasterId id=\"2147483649\" r:id=\"rId2\"/></p:sldMasterIdLst>\
         <p:sldIdLst><p:sldId id=\"256\" r:id=\"rId3\"/></p:sldIdLst></p:presentation>",
        p = P_NS,
        r = R_NS
    );
    let slide = format!(
        "<p:sld xmlns:p=\"{p}\" xmlns:a=\"{a}\" xmlns:r=\"{r}\"><p:cSld><p:spTree>\
         <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Title 1\"/><p:cNvSpPr/>\
         <p:nvPr><p:ph type=\"title\"/></p:nvPr></p:nvSpPr>\
         <p:spPr><a:xfrm><a:off x=\"635000\" y=\"381000\"/><a:ext cx=\"10160000\" cy=\"1270000\"/></a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:t>Same title</a:t></a:r></a:p></p:txBody></p:sp>\
         </p:spTree></p:cSld></p:sld>",
        p = P_NS,
        a = A_NS,
        r = R_NS
    );
    let layout = |name: &str| {
        format!(
            "<p:sldLayout xmlns:p=\"{p}\" xmlns:a=\"{a}\" showMasterSp=\"1\"><p:cSld name=\"{name}\"><p:spTree/></p:cSld></p:sldLayout>",
            p = P_NS,
            a = A_NS,
            name = name
        )
    };
    let master = |name: &str| {
        format!(
            "<p:sldMaster xmlns:p=\"{p}\" xmlns:a=\"{a}\"><p:cSld name=\"{name}\"><p:spTree/></p:cSld></p:sldMaster>",
            p = P_NS,
            a = A_NS,
            name = name
        )
    };
    let theme = |name: &str| {
        format!(
            "<a:theme xmlns:a=\"{a}\" name=\"{name}\"><a:themeElements/></a:theme>",
            a = A_NS,
            name = name
        )
    };
    let slide_layout = if redirect {
        "../slideLayouts/slideLayout4.xml"
    } else {
        "../slideLayouts/slideLayout1.xml"
    };
    let entries: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".to_string(), content_types().into_bytes()),
        (
            "_rels/.rels".to_string(),
            rels_xml(&[("rId1", office_rel, "ppt/presentation.xml")]).into_bytes(),
        ),
        ("ppt/presentation.xml".to_string(), presentation.into_bytes()),
        (
            "ppt/_rels/presentation.xml.rels".to_string(),
            rels_xml(&[
                ("rId1", master_rel, "slideMasters/slideMaster1.xml"),
                ("rId2", master_rel, "slideMasters/slideMaster2.xml"),
                ("rId3", slide_rel, "slides/slide1.xml"),
            ])
            .into_bytes(),
        ),
        ("ppt/slides/slide1.xml".to_string(), slide.into_bytes()),
        (
            "ppt/slides/_rels/slide1.xml.rels".to_string(),
            rels_xml(&[("rId1", layout_rel, slide_layout)]).into_bytes(),
        ),
        (
            "ppt/slideLayouts/slideLayout1.xml".to_string(),
            layout("Title Only").into_bytes(),
        ),
        (
            "ppt/slideLayouts/slideLayout4.xml".to_string(),
            layout("Title Only").into_bytes(),
        ),
        (
            "ppt/slideLayouts/_rels/slideLayout1.xml.rels".to_string(),
            rels_xml(&[("rId1", master_rel, "../slideMasters/slideMaster1.xml")]).into_bytes(),
        ),
        (
            "ppt/slideLayouts/_rels/slideLayout4.xml.rels".to_string(),
            rels_xml(&[("rId1", master_rel, "../slideMasters/slideMaster2.xml")]).into_bytes(),
        ),
        (
            "ppt/slideMasters/slideMaster1.xml".to_string(),
            master("A Master").into_bytes(),
        ),
        (
            "ppt/slideMasters/slideMaster2.xml".to_string(),
            master("B Master").into_bytes(),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster1.xml.rels".to_string(),
            rels_xml(&[
                ("rId1", layout_rel, "../slideLayouts/slideLayout1.xml"),
                ("rId2", theme_rel, "../theme/theme1.xml"),
            ])
            .into_bytes(),
        ),
        (
            "ppt/slideMasters/_rels/slideMaster2.xml.rels".to_string(),
            rels_xml(&[
                ("rId1", layout_rel, "../slideLayouts/slideLayout4.xml"),
                ("rId2", theme_rel, "../theme/theme2.xml"),
            ])
            .into_bytes(),
        ),
        (
            "ppt/theme/theme1.xml".to_string(),
            theme("Aurora").into_bytes(),
        ),
        (
            "ppt/theme/theme2.xml".to_string(),
            theme("Ember").into_bytes(),
        ),
    ];
    let borrowed: Vec<(&str, Vec<u8>)> = entries
        .iter()
        .map(|(name, data)| (name.as_str(), data.clone()))
        .collect();
    bytes_entries(&borrowed)
}

fn diagnostics_text(deltas: &[Delta]) -> String {
    deltas
        .iter()
        .map(|d| format!("{} [{}]: {}", d.category, d.path, d.message))
        .collect::<Vec<_>>()
        .join(" | ")
}

fn evaluate_control(
    id: &str,
    source: &str,
    format: &str,
    mutation: &str,
    expected_category: &str,
    must_include: &[String],
    before_bytes: &[u8],
    after_bytes: &[u8],
) -> ControlOutcome {
    let before = load_package_bytes(before_bytes, format);
    let after = load_package_bytes(after_bytes, format);
    match (before, after) {
        (Ok(b), Ok(a)) => match compare_packages(&b, &a) {
            Ok(cmp) => {
                let rejected = !cmp.passed();
                let category_ok = cmp
                    .deltas
                    .iter()
                    .any(|d| d.category == expected_category);
                let diagnostic = diagnostics_text(&cmp.deltas);
                let diagnostics_ok = must_include
                    .iter()
                    .all(|needle| diagnostic.contains(needle));
                ControlOutcome {
                    id: id.to_string(),
                    source: source.to_string(),
                    format: format.to_string(),
                    mutation: mutation.to_string(),
                    expected_category: expected_category.to_string(),
                    rejected,
                    category_ok,
                    diagnostics_ok,
                    deltas: cmp.deltas,
                    diagnostic,
                }
            }
            Err(e) => ControlOutcome {
                id: id.to_string(),
                source: source.to_string(),
                format: format.to_string(),
                mutation: mutation.to_string(),
                expected_category: expected_category.to_string(),
                rejected: false,
                category_ok: false,
                diagnostics_ok: false,
                deltas: Vec::new(),
                diagnostic: format!("comparison-error:{}", e),
            },
        },
        (Err(e), _) => ControlOutcome {
            id: id.to_string(),
            source: source.to_string(),
            format: format.to_string(),
            mutation: mutation.to_string(),
            expected_category: expected_category.to_string(),
            rejected: false,
            category_ok: false,
            diagnostics_ok: false,
            deltas: Vec::new(),
            diagnostic: format!("original-load-error:{}", e),
        },
        (_, Err(e)) => ControlOutcome {
            id: id.to_string(),
            source: source.to_string(),
            format: format.to_string(),
            mutation: mutation.to_string(),
            expected_category: expected_category.to_string(),
            rejected: false,
            category_ok: false,
            diagnostics_ok: false,
            deltas: Vec::new(),
            diagnostic: format!("roundtrip-load-error:{}", e),
        },
    }
}

fn read_zip_bytes(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let infos = zip_entries(bytes).map_err(|_| "not-a-zip".to_string())?;
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for info in infos {
        if !seen.insert(info.name.clone()) {
            return Err(format!("duplicate-entry:{}", info.name));
        }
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

fn mutate_swap_rels(bytes: &[u8], part: &str, a: &str, b: &str) -> Result<Vec<u8>, String> {
    let mut entries = read_zip_bytes(bytes)?;
    let mut found = false;
    for (name, data) in entries.iter_mut() {
        if name != part {
            continue;
        }
        found = true;
        let text = String::from_utf8_lossy(data).into_owned();
        let placeholder = "__SWAP__PLACEHOLDER__";
        let swapped = text.replace(a, placeholder).replace(b, a).replace(placeholder, b);
        *data = swapped.into_bytes();
    }
    if !found {
        return Err(format!("mutation-part-missing:{}", part));
    }
    Ok(rebuild_zip(&entries))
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

fn find_child_element_range(
    content: &str,
    wanted_local: &str,
) -> Result<Option<(usize, usize, usize)>, String> {
    let mut cursor = 0usize;
    while let Some(rel) = content[cursor..].find('<') {
        let lt = cursor + rel;
        let rest = &content[lt..];
        if rest.starts_with("</") || rest.starts_with("<?") || rest.starts_with("<!--") {
            cursor = lt + 1;
            continue;
        }
        let gt_rel = match rest.find('>') {
            Some(v) => v,
            None => return Err("mutation-bad-xml".to_string()),
        };
        let gt = lt + gt_rel;
        let tag = &content[lt..=gt];
        let name_end = tag
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .unwrap_or(tag.len());
        let qname = &tag[1..name_end];
        let local = qname.rsplit(':').next().unwrap_or(qname);
        if local == wanted_local {
            if tag.ends_with("/>") {
                return Ok(Some((lt, gt + 1, gt + 1)));
            }
            let close = format!("</{}>", qname);
            let close_rel = content[gt + 1..]
                .find(&close)
                .ok_or_else(|| format!("mutation-unclosed-element:{}", qname))?;
            let close_at = gt + 1 + close_rel;
            return Ok(Some((lt, gt + 1, close_at)));
        }
        cursor = gt + 1;
    }
    Ok(None)
}

fn replace_cell_formula(
    xml: &str,
    cell: &str,
    from: &str,
    to: &str,
    keep_cached: Option<&str>,
) -> Result<String, String> {
    if from.is_empty() {
        return Err("mutation-empty-from".to_string());
    }
    let marker = format!("r=\"{}\"", cell);
    let mut search_from = 0usize;
    while let Some(rel) = xml[search_from..].find(&marker) {
        let pos = search_from + rel;
        let boundary_ok = xml[..pos]
            .chars()
            .next_back()
            .map(|c| c.is_whitespace() || c == '<')
            .unwrap_or(true);
        if !boundary_ok {
            search_from = pos + marker.len();
            continue;
        }
        let open_pos = match xml[..pos].rfind('<') {
            Some(v) => v,
            None => return Err("mutation-bad-xml".to_string()),
        };
        let open_end_rel = match xml[pos..].find('>') {
            Some(v) => v,
            None => return Err("mutation-bad-xml".to_string()),
        };
        let open_end = pos + open_end_rel;
        let open_tag = &xml[open_pos..=open_end];
        let name_end = open_tag
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .unwrap_or(open_tag.len());
        let qname = &open_tag[1..name_end];
        let local = qname.rsplit(':').next().unwrap_or(qname);
        if local != "c" || pos > open_end {
            search_from = open_end + 1;
            continue;
        }
        if open_tag.ends_with("/>") {
            return Err(format!("mutation-cell-empty:{}", cell));
        }
        let content_start = open_end + 1;
        let close = format!("</{}>", qname);
        let close_rel = xml[content_start..]
            .find(&close)
            .ok_or_else(|| format!("mutation-cell-unclosed:{}", cell))?;
        let content_end = content_start + close_rel;
        let content = &xml[content_start..content_end];
        let f_range = find_child_element_range(content, "f")?
            .ok_or_else(|| format!("mutation-cell-no-formula:{}", cell))?;
        let formula = &content[f_range.1..f_range.2];
        if !formula.contains(from) {
            return Err(format!(
                "mutation-formula-token-missing:{}:{}",
                cell, from
            ));
        }
        if let Some(expected) = keep_cached {
            let v_range = find_child_element_range(content, "v")?
                .ok_or_else(|| format!("mutation-cell-cache-missing:{}", cell))?;
            let cached = &content[v_range.1..v_range.2];
            if cached != expected {
                return Err(format!(
                    "mutation-cache-mismatch:{}:expected={}:actual={}",
                    cell, expected, cached
                ));
            }
        }
        let new_formula = formula.replacen(from, to, 1);
        let mut new_content = String::with_capacity(content.len() + 8);
        new_content.push_str(&content[..f_range.1]);
        new_content.push_str(&new_formula);
        new_content.push_str(&content[f_range.2..]);
        let mut out = String::with_capacity(xml.len() + 8);
        out.push_str(&xml[..content_start]);
        out.push_str(&new_content);
        out.push_str(&xml[content_end..]);
        return Ok(out);
    }
    Err(format!("mutation-cell-missing:{}", cell))
}

fn mutate_xlsx_formula_replace(
    bytes: &[u8],
    part: &str,
    cell: &str,
    from: &str,
    to: &str,
    keep_cached: Option<&str>,
) -> Result<Vec<u8>, String> {
    let mut entries = read_zip_bytes(bytes)?;
    let mut found = false;
    for (name, data) in entries.iter_mut() {
        if name != part {
            continue;
        }
        found = true;
        let text = std::str::from_utf8(data)
            .map_err(|_| format!("mutation-not-utf8:{}", part))?;
        let updated = replace_cell_formula(text, cell, from, to, keep_cached)?;
        *data = updated.into_bytes();
    }
    if !found {
        return Err(format!("mutation-part-missing:{}", part));
    }
    Ok(rebuild_zip(&entries))
}

fn builtin_negative_controls() -> Vec<ControlOutcome> {
    let header_expected: Vec<String> = vec![
        "word/header1.xml".to_string(),
        "FIN-204".to_string(),
        "FIN-999".to_string(),
        "section".to_string(),
    ];
    let docx_before = docx_bytes("FIN-204 Fee review", "w", "rId1");
    let docx_after = docx_bytes("FIN-999 Fee review", "w", "rId1");
    let header_control = evaluate_control(
        "NEG-DOCX-CHANGED-HEADER",
        "synthetic-equivalent",
        "docx",
        "word/header1.xml FIN-204 -> FIN-999",
        "header",
        &header_expected,
        &docx_before,
        &docx_after,
    );

    let formula_expected: Vec<String> = vec![
        "F7".to_string(),
        "D7-E7".to_string(),
        "D7+E7".to_string(),
        "stale cache".to_string(),
    ];
    let xlsx_before = xlsx_bytes("D7-E7", "0");
    let xlsx_after = xlsx_bytes("D7+E7", "0");
    let formula_control = evaluate_control(
        "NEG-XLSX-WRONG-FORMULA",
        "synthetic-equivalent",
        "xlsx",
        "sheet1.xml F7 D7-E7 -> D7+E7, cached 0 unchanged",
        "formula",
        &formula_expected,
        &xlsx_before,
        &xlsx_after,
    );

    let follower_expected: Vec<String> = vec![
        "E5".to_string(),
        "follower-only".to_string(),
        "missing master".to_string(),
        "si=0".to_string(),
    ];
    let follower_before = xlsx_shared_bytes(true);
    let follower_after = xlsx_shared_bytes(false);
    let follower_control = evaluate_control(
        "NEG-XLSX-FOLLOWER-ONLY",
        "synthetic-equivalent",
        "xlsx",
        "sheet1.xml D5 shared master removed; E5 becomes follower-only (si=0)",
        "formula",
        &follower_expected,
        &follower_before,
        &follower_after,
    );

    let picture_expected: Vec<String> = vec![
        "ppt/slides/slide6.xml".to_string(),
        "shape".to_string(),
        "relationship".to_string(),
        "sha256".to_string(),
    ];
    let pptx_before = pptx_bytes(false);
    let pptx_after = pptx_bytes(true);
    let picture_control = evaluate_control(
        "NEG-PPTX-SWAPPED-PICTURES",
        "synthetic-equivalent",
        "pptx",
        "slide6.xml.rels swap image5.jpg and image2.jpg",
        "picture",
        &picture_expected,
        &pptx_before,
        &pptx_after,
    );

    let notes_expected: Vec<String> = vec![
        "ppt/slides/slide1.xml".to_string(),
        "notesSlide1.xml".to_string(),
        "notesSlide2.xml".to_string(),
        "A-only".to_string(),
        "B-only".to_string(),
        "Review".to_string(),
    ];
    let notes_control = evaluate_control(
        "NEG-PPTX-WRONG-OWNER-NOTES",
        "synthetic-equivalent",
        "pptx",
        "swap notesSlide owners between two identical Review slides",
        "ownership",
        &notes_expected,
        &pptx_owner_bytes(false, false),
        &pptx_owner_bytes(true, false),
    );

    let comments_expected: Vec<String> = vec![
        "ppt/slides/slide1.xml".to_string(),
        "comment1.xml".to_string(),
        "comment2.xml".to_string(),
        "author=Alice".to_string(),
        "author=Bob".to_string(),
        "A comment".to_string(),
        "B comment".to_string(),
        "Review".to_string(),
    ];
    let comments_control = evaluate_control(
        "NEG-PPTX-WRONG-OWNER-COMMENTS",
        "synthetic-equivalent",
        "pptx",
        "swap comment owners and authors between two identical Review slides",
        "ownership",
        &comments_expected,
        &pptx_owner_bytes(false, false),
        &pptx_owner_bytes(false, true),
    );

    let layout_expected: Vec<String> = vec![
        "ppt/slides/slide1.xml".to_string(),
        "relationship".to_string(),
        "slideLayout1.xml".to_string(),
        "slideLayout4.xml".to_string(),
    ];
    let layout_control = evaluate_control(
        "NEG-PPTX-LAYOUT-REDIRECT",
        "synthetic-equivalent",
        "pptx",
        "slide1.xml.rels redirect Title Only from slideLayout1 (master A) to slideLayout4 (master B)",
        "relationship",
        &layout_expected,
        &pptx_layout_redirect_bytes(false),
        &pptx_layout_redirect_bytes(true),
    );

    let pivot_before = pivot_chart_xlsx_bytes(false, false);
    let missing_cache_control = evaluate_control(
        "NEG-XLSX-MISSING-CACHE-RELATION",
        "synthetic-equivalent",
        "xlsx",
        "remove workbook pivotCache relationship for cacheId 0",
        "pivot_cache",
        &[
            "missing cache relationship".to_string(),
            "pivotTable1.xml".to_string(),
            "cacheId=0".to_string(),
        ],
        &pivot_before,
        &pivot_chart_xlsx_bytes(true, false),
    );
    let chartsheet_control = evaluate_control(
        "NEG-XLSX-CHARTSHEET-MISCLASSIFIED",
        "synthetic-equivalent",
        "xlsx",
        "workbook relationship rId2 /chartsheet -> /worksheet for Chart2",
        "chartsheet",
        &[
            "chart-sheet misclassification".to_string(),
            "Chart2".to_string(),
            "xl/chartsheets/sheet1.xml".to_string(),
            "worksheet".to_string(),
        ],
        &pivot_before,
        &pivot_chart_xlsx_bytes(false, true),
    );

    vec![
        header_control,
        formula_control,
        follower_control,
        picture_control,
        notes_control,
        comments_control,
        layout_control,
        missing_cache_control,
        chartsheet_control,
    ]
}

fn harmless_controls() -> Vec<(String, bool, String)> {
    let mut out: Vec<(String, bool, String)> = Vec::new();
    let base = docx_bytes("FIN-204 Fee review", "w", "rId1");
    let prefixed = docx_bytes("FIN-204 Fee review", "w0", "rId99");
    let outcome = evaluate_control(
        "HARMLESS-DOCX-PREFIX-RELID",
        "synthetic-equivalent",
        "docx",
        "namespace prefix w->w0 and rel id rId1->rId99",
        "none",
        &[],
        &base,
        &prefixed,
    );
    out.push((
        "harmless namespace prefix and relationship id renumbering".to_string(),
        outcome.rejected == false && outcome.deltas.is_empty(),
        outcome.diagnostic,
    ));

    let entries = read_zip_bytes(&base).unwrap_or_default();
    let mut reversed = entries.clone();
    reversed.reverse();
    let repacked = rebuild_zip(&reversed);
    let outcome = evaluate_control(
        "HARMLESS-ZIP-ORDER",
        "synthetic-equivalent",
        "docx",
        "reverse ZIP entry order and store uncompressed",
        "none",
        &[],
        &base,
        &repacked,
    );
    out.push((
        "harmless ZIP entry order and compression change".to_string(),
        outcome.rejected == false && outcome.deltas.is_empty(),
        outcome.diagnostic,
    ));
    out
}

fn load_manifest_controls(
    manifest_path: &Path,
    root: &Path,
    case_filter: Option<&str>,
) -> Result<Vec<ControlOutcome>, String> {
    let manifest = read_manifest(manifest_path)?;
    let controls = manifest
        .get("negative_controls")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if controls.is_empty() {
        return Err("zero negative controls declared in manifest".to_string());
    }
    let selected: Vec<&Value> = match case_filter {
        Some(filter) => {
            let found = controls
                .iter()
                .find(|control| get_str(control, "id") == filter)
                .ok_or_else(|| format!("unknown negative control: {}", filter))?;
            vec![found]
        }
        None => controls.iter().collect(),
    };
    let mut out: Vec<ControlOutcome> = Vec::new();
    for control in selected {
        let id = get_str(control, "id").to_string();
        let format = get_str(control, "format").to_string();
        let source = control.get("source").cloned().unwrap_or(Value::Null);
        let mutation = control.get("mutation").cloned().unwrap_or(Value::Null);
        let expected = control
            .get("expected_diagnostic")
            .cloned()
            .unwrap_or(Value::Null);
        let expected_category = get_str(&expected, "category").to_string();
        let must_include: Vec<String> = expected
            .get("must_include")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let mutation_desc = if get_str(&mutation, "kind") == "xml_text_replace" {
            format!(
                "{} {} -> {}",
                get_str(&mutation, "part"),
                get_str(&mutation, "from"),
                get_str(&mutation, "to")
            )
        } else if get_str(&mutation, "kind") == "xlsx_formula_replace" {
            format!(
                "{} cell {} {} -> {}",
                get_str(&mutation, "part"),
                get_str(&mutation, "cell"),
                get_str(&mutation, "from"),
                get_str(&mutation, "to")
            )
        } else if get_str(&mutation, "kind") == "swap_relationship_targets" {
            format!("{} swap targets", get_str(&mutation, "part"))
        } else if get_str(&mutation, "kind") == "swap_slide_owner_targets" {
            format!(
                "swap {} ownership between slide1.xml and slide2.xml",
                get_str(&mutation, "relation")
            )
        } else if get_str(&mutation, "kind") == "xlsx_shared_follower_only" {
            format!(
                "{} cell {} follower-only without master si={}",
                get_str(&mutation, "part"),
                get_str(&mutation, "cell"),
                get_str(&mutation, "si")
            )
        } else {
            get_str(&mutation, "kind").to_string()
        };

        let local_path = source.get("local_path").and_then(|v| v.as_str());
        if let Some(local) = local_path {
            let path = root.join(local);
            if !path.is_file() {
                out.push(ControlOutcome {
                    id,
                    source: "missing-local-fixture".to_string(),
                    format,
                    mutation: mutation_desc,
                    expected_category,
                    rejected: false,
                    category_ok: false,
                    diagnostics_ok: false,
                    deltas: Vec::new(),
                    diagnostic: format!("missing fixture: {}", path.display()),
                });
                continue;
            }
            let bytes = fs::read(&path)
                .map_err(|e| format!("cannot read control fixture {}: {}", path.display(), e))?;
            let expected_sha = get_str(&source, "sha256");
            let actual_sha = sha256_hex(&bytes);
            if !expected_sha.is_empty() && expected_sha != actual_sha {
                out.push(ControlOutcome {
                    id,
                    source: format!("pinned-fixture:{}", local),
                    format,
                    mutation: mutation_desc,
                    expected_category,
                    rejected: false,
                    category_ok: false,
                    diagnostics_ok: false,
                    deltas: Vec::new(),
                    diagnostic: format!(
                        "fixture hash mismatch: expected {}, actual {}",
                        expected_sha, actual_sha
                    ),
                });
                continue;
            }
            let source_label = format!("pinned-fixture:{}", local);
            let mutation_kind = get_str(&mutation, "kind");
            let mutated_result: Result<Vec<u8>, String> = match mutation_kind {
                "swap_relationship_targets" => {
                    let swap = mutation
                        .get("swap")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default();
                    let a = swap.first().and_then(|v| v.as_str()).unwrap_or("");
                    let b = swap.get(1).and_then(|v| v.as_str()).unwrap_or("");
                    mutate_swap_rels(&bytes, get_str(&mutation, "part"), a, b)
                }
                "xml_text_replace" => mutate_xml_text_replace(
                    &bytes,
                    get_str(&mutation, "part"),
                    get_str(&mutation, "from"),
                    get_str(&mutation, "to"),
                ),
                "xlsx_formula_replace" => mutate_xlsx_formula_replace(
                    &bytes,
                    get_str(&mutation, "part"),
                    get_str(&mutation, "cell"),
                    get_str(&mutation, "from"),
                    get_str(&mutation, "to"),
                    mutation
                        .get("keep_cached_value")
                        .and_then(|v| v.as_str()),
                ),
                other => Err(format!("unsupported-mutation-kind:{}", other)),
            };
            match mutated_result {
                Ok(mutated) => out.push(evaluate_control(
                    &id,
                    &source_label,
                    &format,
                    &mutation_desc,
                    &expected_category,
                    &must_include,
                    &bytes,
                    &mutated,
                )),
                Err(e) => out.push(ControlOutcome {
                    id,
                    source: source_label,
                    format,
                    mutation: mutation_desc,
                    expected_category,
                    rejected: false,
                    category_ok: false,
                    diagnostics_ok: false,
                    deltas: Vec::new(),
                    diagnostic: e,
                }),
            }
        } else {
            // Fallback controls are pinned to the #4244 archive. When the
            // archive is not cached locally, run the equivalent synthetic
            // mutation so the semantic gate is still executable offline and
            // report that source explicitly.
            let id_match = id.as_str();
            let synthetic = match id_match {
                "NEG-DOCX-CHANGED-HEADER" => Some((docx_bytes("FIN-204 Fee review", "w", "rId1"), docx_bytes("FIN-999 Fee review", "w", "rId1"))),
                "NEG-XLSX-WRONG-FORMULA" => Some((xlsx_bytes("D7-E7", "0"), xlsx_bytes("D7+E7", "0"))),
                "NEG-XLSX-FOLLOWER-ONLY" => Some((xlsx_shared_bytes(true), xlsx_shared_bytes(false))),
                "NEG-PPTX-WRONG-OWNER-NOTES" => Some((pptx_owner_bytes(false, false), pptx_owner_bytes(true, false))),
                "NEG-PPTX-WRONG-OWNER-COMMENTS" => Some((pptx_owner_bytes(false, false), pptx_owner_bytes(false, true))),
                "NEG-PPTX-LAYOUT-REDIRECT" => Some((pptx_layout_redirect_bytes(false), pptx_layout_redirect_bytes(true))),
                "NEG-XLSX-MISSING-CACHE-RELATION" => Some((
                    pivot_chart_xlsx_bytes(false, false),
                    pivot_chart_xlsx_bytes(true, false),
                )),
                "NEG-XLSX-CHARTSHEET-MISCLASSIFIED" => Some((
                    pivot_chart_xlsx_bytes(false, false),
                    pivot_chart_xlsx_bytes(false, true),
                )),
                _ => None,
            };
            match synthetic {
                Some((before, after)) => out.push(evaluate_control(
                    &id,
                    "synthetic-equivalent (workday fallback not cached locally)",
                    &format,
                    &mutation_desc,
                    &expected_category,
                    &must_include,
                    &before,
                    &after,
                )),
                None => out.push(ControlOutcome {
                    id,
                    source: "missing-local-fixture".to_string(),
                    format,
                    mutation: mutation_desc,
                    expected_category,
                    rejected: false,
                    category_ok: false,
                    diagnostics_ok: false,
                    deltas: Vec::new(),
                    diagnostic: "no local fixture and no synthetic equivalent".to_string(),
                }),
            }
        }
    }
    Ok(out)
}

fn run_negative_controls(opts: &CliOpts) -> i32 {
    let manifest_path = match &opts.manifest {
        Some(path) => path,
        None => {
            eprintln!("error: --manifest is required");
            eprintln!("{}", usage("negative-controls"));
            return 2;
        }
    };
    let root = resolve_root(opts, manifest_path);
    let controls = match load_manifest_controls(manifest_path, &root, opts.case_filter.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {}", e);
            return 2;
        }
    };
    let harmless = harmless_controls();
    let required_controls = if opts.case_filter.is_some() { 1 } else { 7 };
    let controls_ok = controls.len() >= required_controls && controls.iter().all(|c| c.passed());
    let harmless_ok = harmless.iter().all(|(_, ok, _)| *ok);
    let ok = controls_ok && harmless_ok;
    let mut report = Map::new();
    report.insert(
        "tool".to_string(),
        Value::String("office-fidelity-negative-controls".to_string()),
    );
    report.insert("schema_version".to_string(), Value::Number(1.into()));
    report.insert("ok".to_string(), Value::Bool(ok));
    report.insert(
        "selected_case".to_string(),
        match &opts.case_filter {
            Some(id) => Value::String(id.clone()),
            None => Value::Null,
        },
    );
    report.insert(
        "controls".to_string(),
        Value::Array(controls.iter().map(|c| c.to_value()).collect()),
    );
    report.insert(
        "harmless_controls".to_string(),
        Value::Array(
            harmless
                .iter()
                .map(|(name, passed, detail)| {
                    let mut item = Map::new();
                    item.insert("name".to_string(), Value::String(name.clone()));
                    item.insert("passed".to_string(), Value::Bool(*passed));
                    item.insert("detail".to_string(), Value::String(detail.clone()));
                    Value::Object(item)
                })
                .collect(),
        ),
    );
    let report_value = Value::Object(report);
    let mut md = String::new();
    md.push_str("# Office fidelity negative controls\n\n");
    md.push_str(&format!("- Result: **{}**\n\n", if ok { "PASS" } else { "FAIL" }));
    md.push_str("| Control | Rejected | Category | Diagnostics | Diagnostic |\n| --- | --- | --- | --- | --- |\n");
    for control in &controls {
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            control.id,
            control.rejected,
            control.category_ok,
            control.diagnostics_ok,
            control.diagnostic.replace('|', "\\|")
        ));
    }
    if let Err(e) = emit_report(&report_value, opts.json_path.as_deref(), None, &md) {
        eprintln!("error: cannot write report: {}", e);
        return 2;
    }
    if ok {
        0
    } else {
        1
    }
}

pub fn self_test() -> bool {
    let controls = builtin_negative_controls();
    let harmless = harmless_controls();
    let project_ok = super::project_xml_self_test::self_test();
    let mut ok = project_ok;
    for control in &controls {
        let passed = control.passed();
        println!(
            "[{}] {} - {}",
            if passed { "PASS" } else { "FAIL" },
            control.id,
            control.diagnostic
        );
        if !passed {
            ok = false;
        }
    }
    for (name, passed, detail) in &harmless {
        println!(
            "[{}] {} - {}",
            if *passed { "PASS" } else { "FAIL" },
            name,
            detail
        );
        if !passed {
            ok = false;
        }
    }
    ok
}

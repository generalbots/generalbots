//! Offline #4166 release evidence fixture validator and self-test.
//!
//! Validates versioned per-asset release evidence records, fixture coverage
//! and the packaging declarations they must match. It neither performs link
//! availability checks nor invokes cosign: signature verification stays a
//! separate operator step, as documented in the signed releases guide.

mod checks;
mod constants;
mod packaging;
mod record;
mod selftest;
mod selftest_remaining;
mod validate;

use constants::{EXAMPLE_PATH, FIXTURES_DIR};
use packaging::load_and_validate;
use record::{load_json, Outcome};
use std::fs;
use std::path::{Path, PathBuf};
use validate::validate_record;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn usage() -> String {
    [
        "usage: ops-tools release_evidence [--self-test] [--record PATH]",
        "                                   [--fixtures-dir DIR] [--root ROOT]",
        "",
        "Offline #4166 release evidence fixture validator.",
        "Validates per-asset signing/provenance evidence states, non-transfer by",
        "channel/release/commit/run/digest and packaging declaration consistency.",
        "Does not perform link-availability checks or invoke cosign.",
    ]
    .join("\n")
}

fn print_report(label: &str, report: &record::Report) {
    println!(
        "record {label}: outcome={} errors={}",
        report.outcome.as_str(),
        report.errors.len()
    );
    for line in &report.lines {
        println!("  {line}");
    }
}

fn relative_label(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn fixture_paths(root: &Path, fixtures_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths: Vec<PathBuf> = Vec::new();
    let example = root.join(EXAMPLE_PATH);
    if example.is_file() {
        paths.push(example);
    } else {
        return Err(format!("{EXAMPLE_PATH}: committed example is missing"));
    }
    let entries = fs::read_dir(fixtures_dir)
        .map_err(|error| format!("{}: {error}", fixtures_dir.display()))?;
    let mut fixture_files: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", fixtures_dir.display()))?;
        let path = entry.path();
        if path.extension().and_then(|value| value.to_str()) == Some("json") {
            fixture_files.push(path);
        }
    }
    fixture_files.sort();
    if fixture_files.is_empty() {
        return Err(format!("{}: no JSON fixtures found", fixtures_dir.display()));
    }
    paths.extend(fixture_files);
    Ok(paths)
}

fn run_fixtures(root: &Path, fixtures_dir: &Path) -> i32 {
    let (packaging_result, packaging_errors) = load_and_validate(root);
    let mut failures: Vec<String> = packaging_errors.clone();
    let paths = match fixture_paths(root, fixtures_dir) {
        Ok(paths) => paths,
        Err(error) => {
            failures.push(error);
            Vec::new()
        }
    };
    match &packaging_result {
        Ok(packaging) => {
            for path in paths {
                let value = match load_json(&path) {
                    Ok(value) => value,
                    Err(error) => {
                        failures.push(error);
                        continue;
                    }
                };
                let report = validate_record(&value, packaging);
                print_report(&relative_label(root, &path), &report);
                for error in &report.errors {
                    failures.push(format!("{}: {error}", relative_label(root, &path)));
                }
            }
        }
        Err(error) => failures.push(error.clone()),
    }
    if failures.is_empty() {
        println!("packaging-declarations: PASS");
        0
    } else {
        println!("packaging-declarations: FAIL ({} problem(s))", failures.len());
        for failure in failures {
            println!("  - {failure}");
        }
        1
    }
}

fn run_record(root: &Path, record_path: &Path) -> i32 {
    let (packaging_result, packaging_errors) = load_and_validate(root);
    let packaging = match packaging_result {
        Ok(packaging) => packaging,
        Err(error) => {
            eprintln!("release_evidence: {error}");
            return 2;
        }
    };
    let value = match load_json(record_path) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("release_evidence: {error}");
            return 2;
        }
    };
    let report = validate_record(&value, &packaging);
    print_report(&relative_label(root, record_path), &report);
    if !packaging_errors.is_empty() || !report.errors.is_empty() || report.outcome != Outcome::Complete
    {
        for error in packaging_errors {
            eprintln!("release_evidence: packaging: {error}");
        }
        return 1;
    }
    0
}

pub fn release_evidence_main(args: Vec<String>) -> i32 {
    let mut root = repo_root();
    let mut self_test = false;
    let mut record_path: Option<String> = None;
    let mut fixtures_dir: Option<String> = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "-h" | "--help" => {
                println!("{}", usage());
                return 0;
            }
            "--self-test" => self_test = true,
            "--root" => {
                index += 1;
                match args.get(index) {
                    Some(value) => root = PathBuf::from(value),
                    None => {
                        eprintln!("release_evidence: --root needs a value");
                        return 2;
                    }
                }
            }
            "--record" => {
                index += 1;
                match args.get(index) {
                    Some(value) => record_path = Some(value.clone()),
                    None => {
                        eprintln!("release_evidence: --record needs a value");
                        return 2;
                    }
                }
            }
            "--fixtures-dir" => {
                index += 1;
                match args.get(index) {
                    Some(value) => fixtures_dir = Some(value.clone()),
                    None => {
                        eprintln!("release_evidence: --fixtures-dir needs a value");
                        return 2;
                    }
                }
            }
            other => {
                if let Some(value) = other.strip_prefix("--root=") {
                    root = PathBuf::from(value);
                } else if let Some(value) = other.strip_prefix("--record=") {
                    record_path = Some(value.to_string());
                } else if let Some(value) = other.strip_prefix("--fixtures-dir=") {
                    fixtures_dir = Some(value.to_string());
                } else {
                    eprintln!("release_evidence: unrecognized argument `{other}`");
                    eprintln!("{}", usage());
                    return 2;
                }
            }
        }
        index += 1;
    }
    if self_test {
        return selftest::self_test();
    }
    if record_path.is_some() && fixtures_dir.is_some() {
        eprintln!("release_evidence: use --record or --fixtures-dir, not both");
        return 2;
    }
    if let Some(path) = record_path {
        let candidate = PathBuf::from(path);
        let resolved = if candidate.is_absolute() {
            candidate
        } else {
            root.join(candidate)
        };
        return run_record(&root, &resolved);
    }
    let resolved_fixtures = match fixtures_dir {
        Some(value) => {
            let candidate = PathBuf::from(value);
            if candidate.is_absolute() {
                candidate
            } else {
                root.join(candidate)
            }
        }
        None => root.join(FIXTURES_DIR),
    };
    run_fixtures(&root, &resolved_fixtures)
}

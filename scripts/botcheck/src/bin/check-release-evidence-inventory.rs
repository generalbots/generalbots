//! Offline candidate release evidence inventory gate (#4172).
//!
//! Derives the expected inventory from the candidate revision (workspace
//! Cargo members and the app registry ownership/entry tables), then checks a
//! versioned inventory record that binds package, app, availability, recovery
//! and deployment evidence to that exact candidate build. Missing, failed,
//! skipped or stale observations fail closed; a written procedure never
//! satisfies collected release evidence.

#[path = "check_release_evidence_inventory/constants.rs"]
mod constants;
#[path = "check_release_evidence_inventory/date.rs"]
mod date;
#[path = "check_release_evidence_inventory/derive.rs"]
mod derive;
#[path = "check_release_evidence_inventory/emit.rs"]
mod emit;
#[path = "check_release_evidence_inventory/entries.rs"]
mod entries;
#[path = "check_release_evidence_inventory/selftest.rs"]
mod selftest;
#[path = "check_release_evidence_inventory/selftest_fixture.rs"]
mod selftest_fixture;
#[path = "check_release_evidence_inventory/validate.rs"]
mod validate;

use constants::DEFAULT_INVENTORY;
use date::{current_date, parse_date, Date};
use derive::{derive_inventory, load_json, resolve_revision};
use emit::emit_candidate_inventory;
use entries::validate_inventory;
use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

struct Cli {
    root: PathBuf,
    inventory: PathBuf,
    revision: Option<String>,
    today: Date,
    self_test: bool,
    emit_candidate: bool,
}

fn take_argument(args: &[String], index: &mut usize, name: &str) -> Result<String, String> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("argument {name}: expected one argument"))
}

fn parse_args(args: &[String]) -> Result<Cli, String> {
    let mut root = repo_root();
    let mut inventory: Option<String> = None;
    let mut revision: Option<String> = None;
    let mut today: Option<Date> = None;
    let mut self_test = false;
    let mut emit_candidate = false;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--self-test" => self_test = true,
            "--emit-candidate" => emit_candidate = true,
            "--root" => root = PathBuf::from(take_argument(args, &mut index, "--root")?),
            "--inventory" => {
                inventory = Some(take_argument(args, &mut index, "--inventory")?)
            }
            "--revision" => revision = Some(take_argument(args, &mut index, "--revision")?),
            "--today" => {
                let raw = take_argument(args, &mut index, "--today")?;
                today = Some(
                    parse_date(&raw)
                        .ok_or_else(|| format!("--today `{raw}` must be an ISO date"))?,
                );
            }
            other => {
                if let Some(value) = other.strip_prefix("--root=") {
                    root = PathBuf::from(value);
                } else if let Some(value) = other.strip_prefix("--inventory=") {
                    inventory = Some(value.to_string());
                } else if let Some(value) = other.strip_prefix("--revision=") {
                    revision = Some(value.to_string());
                } else if let Some(value) = other.strip_prefix("--today=") {
                    today = Some(
                        parse_date(value)
                            .ok_or_else(|| format!("--today `{value}` must be an ISO date"))?,
                    );
                } else {
                    return Err(format!("unrecognized arguments: {other}"));
                }
            }
        }
        index += 1;
    }
    let inventory_path = match inventory {
        Some(raw) => PathBuf::from(raw),
        None => root.join(DEFAULT_INVENTORY),
    };
    Ok(Cli {
        root,
        inventory: inventory_path,
        revision,
        today: today.unwrap_or_else(current_date),
        self_test,
        emit_candidate,
    })
}

fn print_help() {
    println!(
        "usage: check-release-evidence-inventory [-h] [--root ROOT]\n\
         \x20                             [--inventory INVENTORY] [--revision SHA]\n\
         \x20                             [--today YYYY-MM-DD] [--self-test]\n\n\
         Offline #4172 candidate release evidence inventory gate.\n\n\
         options:\n\
         \x20 -h, --help            show this help message and exit\n\
         \x20 --root ROOT           candidate checkout root (default: repository)\n\
         \x20 --inventory PATH      inventory record (default: security/assurance/release-evidence-inventory.example.json)\n\
         \x20 --revision SHA        candidate commit; defaults to GITHUB_SHA or git HEAD\n\
         \x20 --today YYYY-MM-DD    date used to detect stale evidence\n\
         \x20 --emit-candidate      print a complete fail-closed inventory scaffold for the candidate revision\n\
         \x20 --self-test           prove the gate fails closed with synthetic fixtures"
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        print_help();
        return ExitCode::SUCCESS;
    }
    let cli = match parse_args(&args) {
        Ok(cli) => cli,
        Err(error) => {
            eprintln!("check_release_evidence_inventory: error: {error}");
            return ExitCode::from(2);
        }
    };
    if cli.self_test {
        let code = selftest::self_test();
        return if code == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(1)
        };
    }
    if cli.emit_candidate {
        let revision = match resolve_revision(&cli.root, cli.revision.as_deref()) {
            Ok(revision) => revision,
            Err(error) => {
                eprintln!("check_release_evidence_inventory: error: {error}");
                return ExitCode::from(2);
            }
        };
        let derived = match derive_inventory(&cli.root) {
            Ok(derived) => derived,
            Err(error) => {
                eprintln!(
                    "check_release_evidence_inventory: cannot derive candidate inventory: {error}"
                );
                return ExitCode::from(2);
            }
        };
        let value = emit_candidate_inventory(&derived, &revision, &cli.today);
        match serde_json::to_string_pretty(&value) {
            Ok(text) => {
                println!("{text}");
                return ExitCode::SUCCESS;
            }
            Err(error) => {
                eprintln!(
                    "check_release_evidence_inventory: cannot serialize candidate scaffold: {error}"
                );
                return ExitCode::from(2);
            }
        }
    }
    let revision = match resolve_revision(&cli.root, cli.revision.as_deref()) {
        Ok(revision) => revision,
        Err(error) => {
            eprintln!("check_release_evidence_inventory: error: {error}");
            return ExitCode::from(2);
        }
    };
    let derived = match derive_inventory(&cli.root) {
        Ok(derived) => derived,
        Err(error) => {
            eprintln!(
                "check_release_evidence_inventory: cannot derive candidate inventory: {error}"
            );
            return ExitCode::from(2);
        }
    };
    let value = match load_json(&cli.inventory) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("check_release_evidence_inventory: {error}");
            return ExitCode::from(2);
        }
    };
    let errors = validate_inventory(&value, &derived, &revision, cli.today);
    if errors.is_empty() {
        println!(
            "check_release_evidence_inventory: PASS - {} package(s), {} app(s), availability/recovery/deployment evidence collected for {}",
            derived.packages.len(),
            derived.apps.len(),
            revision
        );
        ExitCode::SUCCESS
    } else {
        println!(
            "check_release_evidence_inventory: FAIL ({} problem(s)) - candidate {} derives {} package(s) and {} app(s)",
            errors.len(),
            revision,
            derived.packages.len(),
            derived.apps.len()
        );
        for error in errors {
            println!("  - {error}");
        }
        ExitCode::from(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use constants::SCHEMA;
    use std::fs;

    #[test]
    fn self_test_fixture_is_fail_closed() {
        assert_eq!(selftest::self_test(), 0);
    }

    #[test]
    fn committed_schema_and_example_are_versioned_and_synthetic() {
        let root = repo_root();
        let schema_text = match fs::read_to_string(
            root.join("security/assurance/release-evidence-inventory.schema.json"),
        ) {
            Ok(text) => text,
            Err(error) => {
                assert!(false, "cannot read schema: {error}");
                return;
            }
        };
        let schema: serde_json::Value = match serde_json::from_str(&schema_text) {
            Ok(value) => value,
            Err(error) => {
                assert!(false, "schema is not valid JSON: {error}");
                return;
            }
        };
        assert_eq!(
            schema
                .get("properties")
                .and_then(|value| value.get("schema"))
                .and_then(|value| value.get("const"))
                .and_then(serde_json::Value::as_str),
            Some(SCHEMA)
        );
        let example = match load_json(
            &root.join("security/assurance/release-evidence-inventory.example.json"),
        ) {
            Ok(value) => value,
            Err(error) => {
                assert!(false, "cannot read example: {error}");
                return;
            }
        };
        assert_eq!(
            example.get("schema").and_then(serde_json::Value::as_str),
            Some(SCHEMA)
        );
        assert_eq!(
            example.get("sample").and_then(serde_json::Value::as_bool),
            Some(true)
        );
        let entries = example
            .get("entries")
            .and_then(serde_json::Value::as_array)
            .map(|items| items.len())
            .unwrap_or(0);
        assert!(entries >= 5);
    }

    #[test]
    fn date_parser_rejects_impossible_dates() {
        assert!(parse_date("2026-02-29").is_none());
        assert!(parse_date("2028-02-29").is_some());
        assert!(parse_date("2026-13-01").is_none());
        assert!(parse_date("2026-01-32").is_none());
        assert!(parse_date("not-a-date").is_none());
    }

    #[test]
    fn reference_prefixes_are_sanitized() {
        assert!(constants::valid_reference(
            "restricted://assurance/evidence"
        ));
        assert!(constants::valid_reference("ci://run/123"));
        assert!(constants::valid_reference("synthetic://alpha/package"));
        assert!(constants::valid_reference(
            "https://ci.example.test/run/123"
        ));
        assert!(!constants::valid_reference(
            "https://user@example.test/run"
        ));
        assert!(!constants::valid_reference("https://example.test/with space"));
        assert!(!constants::valid_reference("https://"));
        assert!(!constants::valid_reference("http://example.test/run"));
        assert!(!constants::valid_reference("file:///tmp/log"));
    }

    #[test]
    fn committed_candidate_inventory_derives_packages_and_apps() {
        let root = repo_root();
        let derived = match derive_inventory(&root) {
            Ok(derived) => derived,
            Err(error) => {
                assert!(false, "cannot derive committed inventory: {error}");
                return;
            }
        };
        assert!(derived.packages.contains("botlib"));
        assert!(derived.packages.contains("botserver"));
        match derived.apps.get("chat") {
            Some(ownership) => {
                assert_eq!(ownership.owner, "chat-ai");
                assert_eq!(ownership.status, "supported");
            }
            None => assert!(false, "committed inventory must include the chat app"),
        }
    }

    #[test]
    fn schema_requires_full_sha256_artifact_digest() {
        let root = repo_root();
        let schema_text = match fs::read_to_string(
            root.join("security/assurance/release-evidence-inventory.schema.json"),
        ) {
            Ok(text) => text,
            Err(error) => {
                assert!(false, "cannot read schema: {error}");
                return;
            }
        };
        let schema: serde_json::Value = match serde_json::from_str(&schema_text) {
            Ok(value) => value,
            Err(error) => {
                assert!(false, "schema is not valid JSON: {error}");
                return;
            }
        };
        assert_eq!(
            schema
                .get("$defs")
                .and_then(|value| value.get("build_run"))
                .and_then(|value| value.get("properties"))
                .and_then(|value| value.get("artifact_digest"))
                .and_then(|value| value.get("pattern"))
                .and_then(serde_json::Value::as_str),
            Some("^sha256:[0-9a-f]{64}$")
        );
    }
}

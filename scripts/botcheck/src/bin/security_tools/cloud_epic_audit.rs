//! Offline #4223 Cloud and Suite epic audit.
//!
//! Static only: reads repository source and the assurance checklist, never
//! starts a server, calls a database or executes browser code.

use std::env;
use std::path::{Path, PathBuf};

#[path = "cloud_epic_audit/checks.rs"]
mod checks;
#[path = "cloud_epic_audit/contract_checks.rs"]
mod contract_checks;
#[path = "cloud_epic_audit/self_test.rs"]
mod self_test;
#[path = "cloud_epic_audit/snapshot.rs"]
mod snapshot;
#[path = "cloud_epic_audit/wiring_checks.rs"]
mod wiring_checks;

use checks::{Check, Kind, Status};
use snapshot::Snapshot;

fn json_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn print_checks(checks: &[Check], json_output: bool) {
    if json_output {
        println!("[");
        for (index, check) in checks.iter().enumerate() {
            let kind = match check.kind {
                Kind::Contract => "contract",
                Kind::Wiring => "wiring",
            };
            println!(
                "  {{\"issue\":\"{}\",\"id\":\"{}\",\"kind\":\"{}\",\"title\":\"{}\",\"status\":\"{}\",\"detail\":\"{}\"}}{}",
                json_escape(check.issue),
                json_escape(check.id),
                kind,
                json_escape(check.title),
                check.status.as_str(),
                json_escape(&check.detail),
                if index + 1 == checks.len() { "" } else { "," }
            );
        }
        println!("]");
        return;
    }
    let passed = checks.iter().filter(|c| c.status == Status::Pass).count();
    let failed = checks.iter().filter(|c| c.status == Status::Fail).count();
    let warned = checks.iter().filter(|c| c.status == Status::Warn).count();
    println!("cloud_epic_audit (#4223) - offline source audit");
    println!("{} passed, {} failed, {} open wiring gaps", passed, failed, warned);
    for check in checks {
        println!(
            "{} {:<6} {:<28} {}",
            check.status.as_str(),
            check.issue,
            check.id,
            check.title
        );
    }
    let open: Vec<&Check> = checks.iter().filter(|c| c.status != Status::Pass).collect();
    if !open.is_empty() {
        println!();
        println!("Open findings:");
        for check in open {
            println!(
                "- {} [{}] {}: {}",
                check.issue,
                check.status.as_str(),
                check.title,
                check.detail
            );
        }
    }
}

fn usage() {
    println!("usage: security-tools cloud-epic-audit [--root DIR] [--json] [--strict] [--self-test]");
    println!();
    println!("Offline #4223 Cloud/Suite epic contract and wiring audit.");
    println!("  --root DIR    checkout root to inspect (default: repository root)");
    println!("  --json        emit machine-readable JSON");
    println!("  --strict      fail when any open wiring gap remains");
    println!("  --self-test   test the checker against synthetic snapshots");
}

pub(super) fn run(args: &[String]) -> i32 {
    let mut root: Option<PathBuf> = None;
    let mut json_output = false;
    let mut strict = false;
    let mut self_test_flag = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--help" | "-h" => {
                usage();
                return 0;
            }
            "--json" => json_output = true,
            "--strict" => strict = true,
            "--self-test" => self_test_flag = true,
            "--root" => {
                index += 1;
                if index >= args.len() {
                    eprintln!("cloud-epic-audit: --root expects a directory");
                    return 2;
                }
                root = Some(PathBuf::from(&args[index]));
            }
            other => {
                eprintln!("cloud-epic-audit: unrecognized argument: {other}");
                usage();
                return 2;
            }
        }
        index += 1;
    }
    if self_test_flag {
        return self_test::run();
    }
    let root = root.unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
    });
    if !root.is_dir() {
        eprintln!(
            "cloud-epic-audit: root is not a directory: {}",
            root.display()
        );
        return 2;
    }
    let snap = Snapshot::from_root(&root);
    let checks = checks::evaluate(&snap);
    let failed = checks.iter().filter(|c| c.status == Status::Fail).count();
    let warned = checks.iter().filter(|c| c.status == Status::Warn).count();
    print_checks(&checks, json_output);
    if failed > 0 || (strict && warned > 0) {
        1
    } else {
        0
    }
}

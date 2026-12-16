#[path = "gate_selftest_core.rs"]
mod selftest_core;
#[path = "gate_selftest_cases_a.rs"]
mod cases_a;
#[path = "gate_selftest_cases_b.rs"]
mod cases_b;

use super::util::make_temp_dir;
use self::selftest_core::Case;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

type CaseFn = fn(&Path) -> Result<Case, String>;

const SELFTESTS: [(&str, CaseFn); 11] = [
    ("adequacy", cases_a::adequacy),
    ("app-budget", cases_b::app_budget),
    ("component-checksums", cases_a::component_checksums),
    ("gb7-desktop-features", cases_b::gb7_desktop),
    ("i18n-lint", cases_a::i18n_lint),
    ("jwt-secret", cases_b::jwt_secret),
    ("osv-allowlist", cases_a::osv_allowlist),
    ("product-profile", cases_b::product_profile),
    ("rust-syntax", cases_b::rust_syntax),
    ("workflow-downloads", cases_a::workflow_downloads),
    ("workflow-pinning", cases_a::workflow_pinning),
];

fn run_self_test(name: &str) -> i32 {
    let mut selected: Option<CaseFn> = None;
    for (key, test) in SELFTESTS {
        if key == name {
            selected = Some(test);
        }
    }
    let Some(test) = selected else {
        let known: Vec<&str> = SELFTESTS.iter().map(|(key, _)| *key).collect();
        eprintln!(
            "self-test: unknown gate `{name}` (known: {})",
            known.join(", ")
        );
        return 2;
    };
    let prefix = format!("gate-selftest-{name}-");
    let directory = match make_temp_dir(&prefix) {
        Ok(path) => path,
        Err(error) => {
            eprintln!("self-test: cannot create temp dir: {error}");
            return 1;
        }
    };
    let result = match test(&directory) {
        Ok(case) => case.finish(),
        Err(error) => {
            eprintln!("self-test {name}: {error}");
            1
        }
    };
    let _ = fs::remove_dir_all(&directory);
    result
}

fn usage_line() -> &'static str {
    "usage: gate_selftests.py [-h] [--gate GATE] [--all] [--list]"
}

pub fn main(args: &[String]) -> ExitCode {
    let mut gate_name: Option<String> = None;
    let mut run_all = false;
    let mut list = false;
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--gate" {
            index += 1;
            match args.get(index) {
                Some(value) => gate_name = Some(value.clone()),
                None => {
                    eprintln!("{}", usage_line());
                    eprintln!("gate_selftests.py: error: argument --gate: expected one argument");
                    return ExitCode::from(2);
                }
            }
        } else if let Some(value) = arg.strip_prefix("--gate=") {
            gate_name = Some(value.to_string());
        } else if arg == "--all" {
            run_all = true;
        } else if arg == "--list" {
            list = true;
        } else if arg == "-h" || arg == "--help" {
            println!("{}", usage_line());
            return ExitCode::SUCCESS;
        } else {
            eprintln!("{}", usage_line());
            eprintln!("gate_selftests.py: error: unrecognized arguments: {arg}");
            return ExitCode::from(2);
        }
        index += 1;
    }
    if list {
        let mut names: Vec<&str> = SELFTESTS.iter().map(|(key, _)| *key).collect();
        names.sort_unstable();
        for name in names {
            println!("{name}");
        }
        return ExitCode::SUCCESS;
    }
    if run_all {
        let mut names: Vec<&str> = SELFTESTS.iter().map(|(key, _)| *key).collect();
        names.sort_unstable();
        let mut failures = Vec::new();
        for name in names {
            if run_self_test(name) != 0 {
                failures.push(name);
            }
        }
        if !failures.is_empty() {
            eprintln!(
                "gate self-tests: {} failed: {}",
                failures.len(),
                failures.join(", ")
            );
            return ExitCode::FAILURE;
        }
        println!(
            "gate self-tests: {} gates fail closed",
            SELFTESTS.len()
        );
        return ExitCode::SUCCESS;
    }
    if let Some(name) = gate_name {
        let code = run_self_test(&name);
        return ExitCode::from(code as u8);
    }
    eprintln!("{}", usage_line());
    ExitCode::from(2)
}
